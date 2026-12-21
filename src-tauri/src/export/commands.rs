//! Perintah ekspor yang dipanggil tampilan lewat `invoke`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, AppResult, ErrorCode};

use super::input::{self, ExportInput, Issue};
use super::runner::Ffmpeg;
use super::{ExportOutcome, Progress};

/// Nama event kemajuan yang dikirim ke tampilan.
pub const PROGRESS_EVENT: &str = "ekspor://kemajuan";
const OUTPUT_FOLDER: &str = "amrigolek Video Tutorial Maker";

/// Ekspor yang sedang berjalan. Hanya satu dalam satu waktu.
#[derive(Default)]
pub struct ExportState {
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preflight {
    pub issues: Vec<Issue>,
    pub ffmpeg_found: bool,
}

/// Nama folder cache hanya boleh huruf, angka, `-`, dan `_`.
fn safe_name(project_id: &str) -> String {
    let name: String = project_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if name.is_empty() {
        "proyek".into()
    } else {
        name
    }
}

fn work_dir(app: &AppHandle, project_id: &str) -> AppResult<PathBuf> {
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| AppError::new(ErrorCode::Io))?;
    Ok(cache.join("ekspor").join(safe_name(project_id)))
}

/// Folder bawaan hasil ekspor (Q5a): `Videos\amrigolek Video Tutorial Maker`.
#[tauri::command]
pub fn ekspor_folder_bawaan(app: AppHandle) -> AppResult<PathBuf> {
    let videos = app
        .path()
        .video_dir()
        .map_err(|_| AppError::new(ErrorCode::Io))?;
    Ok(videos.join(OUTPUT_FOLDER))
}

/// Memeriksa masukan sebelum ekspor, tanpa merender apa pun.
#[tauri::command]
pub async fn ekspor_periksa(masukan: ExportInput) -> AppResult<Preflight> {
    tauri::async_runtime::spawn_blocking(move || Preflight {
        issues: input::validate(&masukan),
        ffmpeg_found: Ffmpeg::locate().available(),
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::Io))
}

#[tauri::command]
pub async fn ekspor_mulai(
    app: AppHandle,
    state: State<'_, ExportState>,
    masukan: ExportInput,
) -> AppResult<ExportOutcome> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut running = state.cancel.lock().expect("kunci ekspor");
        if running.is_some() {
            return Err(AppError::new(ErrorCode::ExportBusy));
        }
        *running = Some(cancel.clone());
    }
    let dir = work_dir(&app, &masukan.project_id);
    let emitter = app.clone();
    let result = match dir {
        Ok(dir) => tauri::async_runtime::spawn_blocking(move || {
            let mut last = -1.0f32;
            super::run(
                &Ffmpeg::locate(),
                &masukan,
                &dir,
                &cancel,
                &mut |progress: Progress| {
                    // Cukup kirim tiap naik setengah persen.
                    if (progress.percent - last).abs() >= 0.5 || progress.percent >= 100.0 {
                        last = progress.percent;
                        let _ = emitter.emit(PROGRESS_EVENT, progress);
                    }
                },
            )
        })
        .await
        .unwrap_or_else(|_| Err(AppError::new(ErrorCode::Io))),
        Err(error) => Err(error),
    };
    *state.cancel.lock().expect("kunci ekspor") = None;
    result
}

/// Meminta ekspor berhenti. FFmpeg ditutup rapi, berkas setengah jadi dihapus.
#[tauri::command]
pub fn ekspor_batal(state: State<'_, ExportState>) {
    if let Some(cancel) = state.cancel.lock().expect("kunci ekspor").as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
}

fn open_with_system(path: &Path, reveal: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let mut command = Command::new("explorer.exe");
        if reveal {
            let mut select = std::ffi::OsString::from("/select,");
            select.push(path);
            command.arg(select);
        } else {
            command.arg(path);
        }
        command.spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        let target = if reveal {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        Command::new(opener).arg(target).spawn().map(|_| ())
    }
}

/// Memutar hasil (`tampilkan_di_folder = false`) atau membuka foldernya.
/// Hanya untuk berkas `.mp4` yang sudah ada.
#[tauri::command]
pub fn ekspor_buka(jalur: PathBuf, tampilkan_di_folder: bool) -> AppResult<()> {
    let is_mp4 = jalur
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"));
    if !is_mp4 || !jalur.is_absolute() || !jalur.is_file() {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    open_with_system(&jalur, tampilkan_di_folder)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_folder_cache_aman() {
        assert_eq!(safe_name("proyek-1_a"), "proyek-1_a");
        assert_eq!(safe_name("../..\\x y"), "______x_y");
        assert_eq!(safe_name(""), "proyek");
    }
}
