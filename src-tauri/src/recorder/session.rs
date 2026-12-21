//! Mesin status satu sesi rekam. Tidak menyentuh proses atau berkas, jadi
//! seluruh aturannya bisa dites.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::ffmpeg::Progress;

use super::args::{Area, RecordOptions};

const STDERR_TAIL: usize = 5;
const MARK_LABEL_MAX_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    /// FFmpeg sudah dijalankan, frame pertama belum tertulis.
    Starting,
    Recording,
    /// `q` sudah dikirim, menunggu berkas ditutup.
    Stopping,
    Done,
    Failed,
}

/// Penanda waktu di dalam rekaman (mis. awal satu langkah Mode Otomatis).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub label: String,
    /// Milidetik sejak frame pertama.
    pub at_ms: u64,
}

/// Yang dikirim ke tampilan lewat `perekam_status` dan event `perekam://status`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: Phase,
    /// Waktu frame pertama (milidetik sejak 1970), untuk penghitung di tampilan.
    pub started_at_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub path: Option<String>,
    pub error: Option<AppError>,
}

/// Catatan satu rekaman, ditulis ke berkas `.json` di samping video. Isinya
/// sama dengan kolom tabel `recordings` yang nanti dibuat bagian proyek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInfo {
    pub path: String,
    pub duration_ms: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: u32,
    pub has_audio: bool,
    pub monitor: u32,
    pub area: Option<Area>,
    pub marks: Vec<Mark>,
    pub created_at: String,
}

/// Yang harus dilakukan setelah proses FFmpeg berakhir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitPlan {
    /// Ada rekaman yang bisa dipakai: salin ke MP4.
    Finalize,
    /// Dihentikan sebelum ada frame: kembali ke awal tanpa galat.
    Cancelled,
    Failed,
}

#[derive(Debug, Default)]
pub struct Session {
    phase: Phase,
    options: Option<RecordOptions>,
    size: Option<(u32, u32)>,
    temp: PathBuf,
    target: PathBuf,
    created_at: String,
    started_at_ms: Option<u64>,
    media_ms: u64,
    marks: Vec<Mark>,
    stderr_tail: VecDeque<String>,
    final_path: Option<PathBuf>,
    error: Option<AppError>,
}

impl Session {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.phase,
            Phase::Starting | Phase::Recording | Phase::Stopping
        )
    }

    pub fn temp(&self) -> &Path {
        &self.temp
    }

    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Memesan perekam. Dipanggil sebelum pekerjaan lambat (cek perangkat),
    /// supaya dua permintaan mulai tidak berjalan bersamaan.
    pub fn reserve(&mut self) -> AppResult<()> {
        if self.is_active() {
            return Err(AppError::new(ErrorCode::Busy));
        }
        *self = Self {
            phase: Phase::Starting,
            ..Self::default()
        };
        Ok(())
    }

    /// Mengisi data sesi setelah dipesan. `size` = ukuran video bila diketahui.
    pub fn begin(
        &mut self,
        options: RecordOptions,
        size: Option<(u32, u32)>,
        temp: PathBuf,
        target: PathBuf,
        created_at: String,
    ) {
        self.options = Some(options);
        self.size = size;
        self.temp = temp;
        self.target = target;
        self.created_at = created_at;
    }

    /// Mengembalikan `true` bila status berubah menjadi merekam.
    pub fn on_progress(&mut self, progress: Progress, now_ms: u64) -> bool {
        match progress {
            Progress::Frame(count) if count > 0 && self.phase == Phase::Starting => {
                self.phase = Phase::Recording;
                self.started_at_ms = Some(now_ms);
                true
            }
            Progress::OutTimeMs(ms) => {
                self.media_ms = self.media_ms.max(ms);
                false
            }
            _ => false,
        }
    }

    pub fn on_stderr(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        if self.stderr_tail.len() == STDERR_TAIL {
            self.stderr_tail.pop_front();
        }
        self.stderr_tail.push_back(line.to_string());
    }

    pub fn request_stop(&mut self) -> AppResult<()> {
        match self.phase {
            Phase::Starting | Phase::Recording => {
                self.phase = Phase::Stopping;
                Ok(())
            }
            _ => Err(AppError::new(ErrorCode::NotRecording)),
        }
    }

    pub fn mark(&mut self, label: &str, now_ms: u64) -> AppResult<Mark> {
        let (Phase::Recording, Some(started)) = (self.phase, self.started_at_ms) else {
            return Err(AppError::new(ErrorCode::NotRecording));
        };
        let label = label.trim();
        if label.is_empty() {
            return Err(AppError::missing_field("label"));
        }
        if label.chars().count() > MARK_LABEL_MAX_CHARS {
            return Err(AppError::invalid_field("label"));
        }
        let mark = Mark {
            label: label.to_string(),
            at_ms: now_ms.saturating_sub(started),
        };
        self.marks.push(mark.clone());
        Ok(mark)
    }

    /// `has_file` = berkas sementara ada dan tidak kosong. Rekaman yang sudah
    /// punya frame selalu diselamatkan, juga bila FFmpeg mati sendiri.
    pub fn exit_plan(&self, has_file: bool) -> ExitPlan {
        if has_file && self.started_at_ms.is_some() {
            ExitPlan::Finalize
        } else if self.phase == Phase::Stopping && self.started_at_ms.is_none() {
            ExitPlan::Cancelled
        } else {
            ExitPlan::Failed
        }
    }

    pub fn finish(&mut self, path: PathBuf) -> Option<RecordingInfo> {
        let options = self.options.clone()?;
        let info = RecordingInfo {
            path: path.to_string_lossy().into_owned(),
            duration_ms: self.media_ms,
            width: self.size.map(|size| size.0),
            height: self.size.map(|size| size.1),
            fps: options.fps,
            has_audio: options.microphone.is_some(),
            monitor: options.monitor,
            area: options.area,
            marks: self.marks.clone(),
            created_at: self.created_at.clone(),
        };
        self.phase = Phase::Done;
        self.final_path = Some(path);
        Some(info)
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    pub fn fail(&mut self, error: AppError) {
        self.phase = Phase::Failed;
        self.error = Some(error);
    }

    /// Galat dari pesan terakhir FFmpeg.
    pub fn ffmpeg_error(&self) -> AppError {
        match self.stderr_tail.back() {
            Some(line) => AppError::with_detail(ErrorCode::Ffmpeg, line.clone()),
            None => AppError::new(ErrorCode::Ffmpeg),
        }
    }

    pub fn status(&self) -> Status {
        Status {
            state: self.phase,
            started_at_ms: self.started_at_ms,
            duration_ms: (self.phase == Phase::Done).then_some(self.media_ms),
            path: self
                .final_path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            error: self.error.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started() -> Session {
        let mut session = Session::default();
        session.reserve().unwrap();
        session.begin(
            RecordOptions {
                monitor: 0,
                area: None,
                microphone: Some("mic".into()),
                fps: 30,
                folder: None,
            },
            Some((1920, 1080)),
            PathBuf::from("a.mkv"),
            PathBuf::from("a.mp4"),
            "2026-12-21T21:40:00+07:00".into(),
        );
        session
    }

    fn recording() -> Session {
        let mut session = started();
        assert!(session.on_progress(Progress::Frame(1), 10_000));
        session
    }

    #[test]
    fn first_frame_moves_starting_to_recording() {
        let mut session = started();
        assert_eq!(session.phase(), Phase::Starting);
        assert!(!session.on_progress(Progress::Frame(0), 9_000));
        assert!(session.on_progress(Progress::Frame(3), 10_000));
        assert!(!session.on_progress(Progress::Frame(4), 11_000));
        assert_eq!(session.status().started_at_ms, Some(10_000));
    }

    #[test]
    fn second_start_is_refused_while_active() {
        let mut session = recording();
        assert_eq!(session.reserve().unwrap_err().code, ErrorCode::Busy);
        session.request_stop().unwrap();
        assert_eq!(session.reserve().unwrap_err().code, ErrorCode::Busy);
    }

    #[test]
    fn stop_needs_an_active_recording() {
        let mut session = Session::default();
        assert_eq!(
            session.request_stop().unwrap_err().code,
            ErrorCode::NotRecording
        );
        let mut session = recording();
        session.request_stop().unwrap();
        assert_eq!(
            session.request_stop().unwrap_err().code,
            ErrorCode::NotRecording
        );
    }

    #[test]
    fn marks_are_relative_to_first_frame() {
        let mut session = started();
        assert_eq!(
            session.mark("awal", 9_500).unwrap_err().code,
            ErrorCode::NotRecording
        );
        session.on_progress(Progress::Frame(1), 10_000);
        assert_eq!(session.mark("  Langkah 1 ", 12_500).unwrap().at_ms, 2_500);
        assert_eq!(
            session.mark(" ", 13_000).unwrap_err(),
            AppError::missing_field("label")
        );
    }

    #[test]
    fn stopped_recording_is_finalized_with_info() {
        let mut session = recording();
        session.on_progress(Progress::OutTimeMs(61_000), 71_000);
        session.mark("Langkah 1", 15_000).unwrap();
        session.request_stop().unwrap();
        assert_eq!(session.exit_plan(true), ExitPlan::Finalize);

        let info = session.finish(PathBuf::from("a.mp4")).unwrap();
        assert_eq!(info.duration_ms, 61_000);
        assert_eq!((info.width, info.height), (Some(1920), Some(1080)));
        assert!(info.has_audio);
        assert_eq!(info.marks.len(), 1);

        let status = session.status();
        assert_eq!(status.state, Phase::Done);
        assert_eq!(status.path.as_deref(), Some("a.mp4"));
        assert_eq!(status.duration_ms, Some(61_000));
        // Setelah selesai, perekam bisa dipakai lagi.
        assert!(session.reserve().is_ok());
    }

    #[test]
    fn stop_before_first_frame_is_a_cancel() {
        let mut session = started();
        session.request_stop().unwrap();
        assert_eq!(session.exit_plan(false), ExitPlan::Cancelled);
        session.cancel();
        assert_eq!(session.status(), Status::default());
    }

    #[test]
    fn unexpected_exit_fails_with_last_ffmpeg_line() {
        let mut session = started();
        for line in ["satu", "dua", "", "tiga", "empat", "lima", " enam "] {
            session.on_stderr(line);
        }
        assert_eq!(session.exit_plan(false), ExitPlan::Failed);
        let error = session.ffmpeg_error();
        assert_eq!(error, AppError::with_detail(ErrorCode::Ffmpeg, "enam"));
        session.fail(error.clone());
        assert_eq!(session.status().state, Phase::Failed);
        assert_eq!(session.status().error, Some(error));
    }

    #[test]
    fn crash_while_recording_keeps_what_was_recorded() {
        // Proses mati sendiri (bukan diminta berhenti): MKV tetap terbaca.
        assert_eq!(recording().exit_plan(true), ExitPlan::Finalize);
        assert_eq!(recording().exit_plan(false), ExitPlan::Failed);
    }
}
