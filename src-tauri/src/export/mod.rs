//! Ekspor MP4 (RANCANGAN_06): klip rekaman + narasi + teks jadi satu video.
//!
//! Alur: periksa masukan → baca durasi tiap berkas → render segmen per
//! langkah (fase A, memakai cache) → gabung (fase B) → tulis `.srt`.

pub mod cache;
pub mod commands;
pub mod input;
pub mod plan;
pub mod runner;
pub mod text;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::error::{AppError, AppResult, ErrorCode};

use input::{ExportInput, ExportStep};
use plan::{Media, Segment};
use runner::{Ffmpeg, RunError};
use text::{Cue, Overlay};

const FONT: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.otf");
const FONT_FILE: &str = "Inter-SemiBold.otf";
const LIST_FILE: &str = "daftar.txt";
/// Berkas log di folder cache. Berisi pesan FFmpeg saat ekspor gagal.
pub const LOG_FILE: &str = "ekspor.log";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Prepare,
    Render,
    Join,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Progress {
    pub phase: Phase,
    /// Langkah yang sedang dikerjakan, dihitung dari 1.
    pub step: usize,
    pub total: usize,
    /// 0–100 untuk seluruh ekspor.
    pub percent: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutcome {
    pub output_path: PathBuf,
    pub srt_path: Option<PathBuf>,
    pub duration_ms: u64,
    /// Jumlah langkah yang diambil dari cache (tidak dirender ulang).
    pub reused_segments: usize,
}

/// Satu langkah setelah berkasnya dibaca.
struct Prepared<'a> {
    step: &'a ExportStep,
    clip: Option<Media>,
    duration_ms: u64,
    overlay: Overlay,
    cues: Vec<Cue>,
    key: String,
}

fn cancelled() -> AppError {
    AppError::new(ErrorCode::Cancelled)
}

fn check(cancel: &AtomicBool) -> AppResult<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(cancelled())
    } else {
        Ok(())
    }
}

/// Nama yang belum dipakai: `video.mp4`, lalu `video (2).mp4`, dan seterusnya.
/// Berkas lama tidak pernah ditimpa diam-diam.
pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    (2u32..)
        .map(|n| path.with_file_name(format!("{stem} ({n}).{extension}")))
        .find(|candidate| !candidate.exists())
        .expect("selalu ada nama kosong")
}

fn write_log(work_dir: &Path, context: &str, detail: &str) {
    let _ = fs::write(work_dir.join(LOG_FILE), format!("{context}\n{detail}\n"));
}

fn prepare<'a>(
    ffmpeg: &Ffmpeg,
    input: &'a ExportInput,
    cancel: &AtomicBool,
) -> AppResult<Vec<Prepared<'a>>> {
    let mut prepared = Vec::with_capacity(input.steps.len());
    for (index, step) in input.steps.iter().enumerate() {
        check(cancel)?;
        let unreadable =
            || AppError::with_detail(ErrorCode::ExportMediaInvalid, (index + 1).to_string());
        let clip = match step.clip() {
            Some(path) => Some(
                ffmpeg
                    .probe(path)?
                    .filter(|media| media.has_video)
                    .ok_or_else(unreadable)?,
            ),
            None => None,
        };
        let narration = match step.narration() {
            Some(path) => Some(
                ffmpeg
                    .probe(path)?
                    .filter(|media| media.has_audio)
                    .ok_or_else(unreadable)?,
            ),
            None => None,
        };
        let narration_ms = narration.map(|media| media.duration_ms);
        let duration_ms = plan::segment_duration(clip.map(|m| m.duration_ms), narration_ms);
        // Caption tampil selama narasi; tanpa narasi, selama segmen.
        let cues = text::cues(&step.caption, narration_ms.unwrap_or(duration_ms));
        let mut overlay = Overlay {
            cues: cues.clone(),
            ..Default::default()
        };
        if clip.is_some() {
            overlay.title = step.on_screen_text.clone();
        } else if step.on_screen_text.trim().is_empty() {
            overlay.card = step.title.clone();
        } else {
            overlay.card = step.on_screen_text.clone();
        }
        prepared.push(Prepared {
            step,
            clip,
            duration_ms,
            overlay,
            cues,
            key: cache::segment_key(step, input.quality),
        });
    }
    Ok(prepared)
}

/// Menghapus segmen lama yang tidak dipakai ekspor ini, supaya cache tidak
/// terus membesar.
fn prune(work_dir: &Path, keep: &[String]) {
    let Ok(entries) = fs::read_dir(work_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let stale_segment =
            name.starts_with("seg_") && !keep.iter().any(|k| name.starts_with(k.as_str()));
        if stale_segment {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Menjalankan ekspor. `work_dir` adalah folder cache proyek ini; FFmpeg
/// dijalankan dari sana. Bisa dibatalkan lewat `cancel`.
pub fn run(
    ffmpeg: &Ffmpeg,
    input: &ExportInput,
    work_dir: &Path,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(Progress),
) -> AppResult<ExportOutcome> {
    if !input::validate(input).is_empty() {
        return Err(AppError::new(ErrorCode::ExportInvalid));
    }
    if !ffmpeg.available() {
        return Err(AppError::new(ErrorCode::FfmpegMissing));
    }
    let total = input.steps.len();
    on_progress(Progress {
        phase: Phase::Prepare,
        step: 0,
        total,
        percent: 0.0,
    });

    fs::create_dir_all(work_dir.join(plan::FONTS_DIR))?;
    fs::write(work_dir.join(plan::FONTS_DIR).join(FONT_FILE), FONT)?;
    if let Some(parent) = input.output_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let prepared = prepare(ffmpeg, input, cancel)?;
    let total_ms: u64 = prepared.iter().map(|p| p.duration_ms).sum::<u64>().max(1);
    let names: Vec<String> = prepared.iter().map(|p| format!("seg_{}", p.key)).collect();
    prune(work_dir, &names);

    // Fase A: 0–95%. Fase B (gabung) hanya menyalin, jadi cepat.
    let mut done_ms = 0u64;
    let mut reused = 0usize;
    for (index, (item, name)) in prepared.iter().zip(&names).enumerate() {
        check(cancel)?;
        let step = index + 1;
        let mut report = |inside_ms: u64| {
            let position = done_ms + inside_ms.min(item.duration_ms);
            on_progress(Progress {
                phase: Phase::Render,
                step,
                total,
                percent: position as f32 / total_ms as f32 * 95.0,
            });
        };
        report(0);

        let segment_file = format!("{name}.mp4");
        if work_dir.join(&segment_file).is_file() {
            reused += 1;
        } else {
            let ass_file = format!("{name}.ass");
            let has_text = !item.overlay.is_empty();
            if has_text {
                let ass = text::ass(input.quality, item.duration_ms, &item.overlay);
                fs::write(work_dir.join(&ass_file), ass)?;
            }
            // Render ke nama sementara, supaya segmen setengah jadi tidak
            // pernah dianggap cache yang sah.
            let partial = format!("{name}.part");
            let args = plan::segment_args(&Segment {
                step: item.step,
                quality: input.quality,
                clip: item.clip,
                duration_ms: item.duration_ms,
                ass_name: has_text.then_some(ass_file.as_str()),
                out_name: &partial,
            });
            let result = ffmpeg.run(work_dir, &args, cancel, &mut report);
            let _ = fs::remove_file(work_dir.join(&ass_file));
            if let Err(error) = result {
                let _ = fs::remove_file(work_dir.join(&partial));
                return Err(match error {
                    RunError::Cancelled => cancelled(),
                    RunError::Missing => AppError::new(ErrorCode::FfmpegMissing),
                    RunError::Failed(stderr) => {
                        write_log(work_dir, &format!("langkah {step}"), &stderr);
                        AppError::with_detail(ErrorCode::ExportStepFailed, step.to_string())
                    }
                });
            }
            fs::rename(work_dir.join(&partial), work_dir.join(&segment_file))?;
        }
        done_ms += item.duration_ms;
    }

    // Fase B.
    check(cancel)?;
    on_progress(Progress {
        phase: Phase::Join,
        step: total,
        total,
        percent: 95.0,
    });
    let files: Vec<String> = names.iter().map(|name| format!("{name}.mp4")).collect();
    fs::write(work_dir.join(LIST_FILE), plan::concat_list(&files))?;
    let output_path = unique_path(&input.output_path);
    let partial_output = output_path.with_extension("mp4.part");
    let join = ffmpeg.run(
        work_dir,
        &plan::concat_args(LIST_FILE, &partial_output),
        cancel,
        &mut |_| {},
    );
    let _ = fs::remove_file(work_dir.join(LIST_FILE));
    if let Err(error) = join {
        let _ = fs::remove_file(&partial_output);
        return Err(match error {
            RunError::Cancelled => cancelled(),
            RunError::Missing => AppError::new(ErrorCode::FfmpegMissing),
            RunError::Failed(stderr) => {
                write_log(work_dir, "gabung", &stderr);
                AppError::new(ErrorCode::ExportJoinFailed)
            }
        });
    }
    fs::rename(&partial_output, &output_path)?;

    let mut srt_path = None;
    if input.write_srt {
        let mut offset = 0u64;
        let mut all = Vec::new();
        for item in &prepared {
            all.extend(text::shift(&item.cues, offset));
            offset += item.duration_ms;
        }
        if !all.is_empty() {
            let path = output_path.with_extension("srt");
            fs::write(&path, text::srt(&all))?;
            srt_path = Some(path);
        }
    }

    on_progress(Progress {
        phase: Phase::Join,
        step: total,
        total,
        percent: 100.0,
    });
    Ok(ExportOutcome {
        output_path,
        srt_path,
        duration_ms: prepared.iter().map(|p| p.duration_ms).sum(),
        reused_segments: reused,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_keluaran_tidak_menimpa_berkas_lama() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video.mp4");
        assert_eq!(unique_path(&path), path);
        fs::write(&path, b"x").unwrap();
        assert_eq!(unique_path(&path), dir.path().join("video (2).mp4"));
        fs::write(dir.path().join("video (2).mp4"), b"x").unwrap();
        assert_eq!(unique_path(&path), dir.path().join("video (3).mp4"));
    }
}
