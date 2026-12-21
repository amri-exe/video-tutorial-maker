//! Perekam layar dan mikrofon (FFmpeg `ddagrab` + `dshow`).
//!
//! Dari Rust (mis. Mode Otomatis): `recorder::start`, `recorder::stop`,
//! `recorder::mark`, `recorder::status`. Dari tampilan: perintah `perekam_*`
//! dan event `perekam://status`.

pub mod args;
pub mod devices;
pub mod session;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::ffmpeg;
use crate::settings::write_atomic;

pub use args::{Area, RecordOptions};
pub use devices::{Microphone, Monitor};
pub use session::{Mark, Phase, RecordingInfo, Status};

use session::{ExitPlan, Session};

/// Event yang dikirim ke tampilan tiap status berubah. Isinya `Status`.
pub const STATUS_EVENT: &str = "perekam://status";
/// Tombol Stop global. F8 dipakai henti darurat Mode Otomatis.
pub const STOP_KEY: Code = Code::F10;
/// Batas tunggu FFmpeg menutup berkas setelah `q` sebelum dimatikan.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Subfolder di folder Video pengguna bila folder tujuan tidak diberikan.
const DEFAULT_FOLDER: &str = "amrigolek Video Tutorial Maker";

#[derive(Default)]
struct Inner {
    session: Session,
    child: Option<CommandChild>,
}

#[derive(Default)]
pub struct RecorderState(Mutex<Inner>);

impl RecorderState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        // Mutex beracun hanya terjadi bila ada panic saat terkunci; datanya
        // tetap dipakai supaya rekaman yang berjalan masih bisa dihentikan.
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sources {
    pub monitors: Vec<Monitor>,
    pub microphones: Vec<Microphone>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn emit_status(app: &AppHandle, status: &Status) {
    let _ = app.emit(STATUS_EVENT, status);
}

async fn list_microphones(app: &AppHandle) -> AppResult<Vec<Microphone>> {
    // FFmpeg selalu keluar dengan galat di sini ("dummy" bukan perangkat);
    // daftarnya ada di stderr.
    let finished = ffmpeg::run(app, args::list_devices_args()).await?;
    Ok(devices::parse_dshow_microphones(&finished.stderr))
}

/// Monitor dan mikrofon yang bisa direkam.
pub async fn sources(app: &AppHandle) -> AppResult<Sources> {
    if !cfg!(windows) {
        return Err(AppError::new(ErrorCode::Unsupported));
    }
    Ok(Sources {
        monitors: devices::list_monitors()?,
        microphones: list_microphones(app).await?,
    })
}

pub fn status(app: &AppHandle) -> Status {
    app.state::<RecorderState>().lock().session.status()
}

fn output_folder(app: &AppHandle, options: &RecordOptions) -> AppResult<PathBuf> {
    let folder = match &options.folder {
        Some(folder) => folder.clone(),
        None => app
            .path()
            .video_dir()
            .map_err(|_| AppError::new(ErrorCode::Io))?
            .join(DEFAULT_FOLDER),
    };
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Mengecek opsi terhadap perangkat yang ada, lalu menyiapkan sesi.
async fn prepare(app: &AppHandle, options: RecordOptions) -> AppResult<(RecordOptions, PathBuf)> {
    let monitors = devices::list_monitors()?;
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.index == options.monitor)
        .ok_or_else(|| AppError::invalid_field("monitor"))?;
    let monitor_size = (monitor.width, monitor.height);
    let options = options.normalized(Some(monitor_size))?;

    if let Some(id) = &options.microphone {
        let microphones = list_microphones(app).await?;
        if !microphones.iter().any(|microphone| &microphone.id == id) {
            return Err(AppError::invalid_field("microphone"));
        }
    }

    let folder = output_folder(app, &options)?;
    let now = chrono::Local::now();
    let stem = now.format("rekaman-%Y%m%d-%H%M%S").to_string();
    let temp = folder.join(format!("{stem}.mkv"));
    let size = options
        .area
        .map(|area| (area.width, area.height))
        .unwrap_or(monitor_size);

    app.state::<RecorderState>().lock().session.begin(
        options.clone(),
        Some(size),
        temp.clone(),
        folder.join(format!("{stem}.mp4")),
        now.to_rfc3339(),
    );
    Ok((options, temp))
}

/// Mulai merekam. Kembali setelah FFmpeg dijalankan; status berubah menjadi
/// `recording` saat frame pertama tertulis (lihat event `perekam://status`).
pub async fn start(app: &AppHandle, options: RecordOptions) -> AppResult<Status> {
    if !cfg!(windows) {
        return Err(AppError::new(ErrorCode::Unsupported));
    }
    app.state::<RecorderState>().lock().session.reserve()?;

    match launch(app, options).await {
        Ok(()) => {}
        Err(error) => {
            restore_window(app);
            app.state::<RecorderState>()
                .lock()
                .session
                .fail(error.clone());
            emit_status(app, &status(app));
            return Err(error);
        }
    }
    let current = status(app);
    emit_status(app, &current);
    Ok(current)
}

async fn launch(app: &AppHandle, options: RecordOptions) -> AppResult<()> {
    let (options, temp) = prepare(app, options).await?;

    // Jendela aplikasi dikecilkan supaya tidak ikut terekam.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.minimize();
    }

    let (mut events, child) = ffmpeg::command(app, args::record_args(&options, &temp))?
        .spawn()
        .map_err(|_| AppError::new(ErrorCode::FfmpegMissing))?;
    app.state::<RecorderState>().lock().child = Some(child);

    // Gagal mendaftar tombol (mis. dipakai aplikasi lain) bukan alasan untuk
    // batal merekam; Stop tetap bisa dari jendela aplikasi.
    let _ = app
        .global_shortcut()
        .register(Shortcut::new(None, STOP_KEY));

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(event) = events.recv().await {
            match event {
                CommandEvent::Stdout(bytes) => on_stdout(&app, &bytes),
                CommandEvent::Stderr(bytes) => {
                    let line = String::from_utf8_lossy(&bytes);
                    app.state::<RecorderState>().lock().session.on_stderr(&line);
                }
                CommandEvent::Terminated(_) => break,
                _ => {}
            }
        }
        on_exit(&app).await;
    });
    Ok(())
}

fn on_stdout(app: &AppHandle, bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let mut changed = false;
    {
        let state = app.state::<RecorderState>();
        let mut inner = state.lock();
        for progress in text.lines().filter_map(ffmpeg::parse_progress) {
            changed |= inner.session.on_progress(progress, now_ms());
        }
    }
    if changed {
        emit_status(app, &status(app));
    }
}

fn has_content(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > 0)
}

fn restore_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Dipanggil sekali setelah proses FFmpeg perekam berakhir.
async fn on_exit(app: &AppHandle) {
    let _ = app
        .global_shortcut()
        .unregister(Shortcut::new(None, STOP_KEY));

    let state = app.state::<RecorderState>();
    let (plan, temp, target) = {
        let mut inner = state.lock();
        inner.child = None;
        let temp = inner.session.temp().to_path_buf();
        let plan = inner.session.exit_plan(has_content(&temp));
        (plan, temp, inner.session.target().to_path_buf())
    };

    match plan {
        ExitPlan::Finalize => {
            // Bila penyalinan ke MP4 gagal, MKV tetap dipakai sebagai hasil.
            let remuxed = ffmpeg::run(app, args::remux_args(&temp, &target))
                .await
                .is_ok_and(|finished| finished.success && has_content(&target));
            let path = if remuxed {
                let _ = std::fs::remove_file(&temp);
                target
            } else {
                let _ = std::fs::remove_file(&target);
                temp
            };
            let info = state.lock().session.finish(path.clone());
            if let Some(info) = info {
                let _ = write_info(&path, &info);
            }
        }
        ExitPlan::Cancelled => {
            let _ = std::fs::remove_file(&temp);
            state.lock().session.cancel();
        }
        ExitPlan::Failed => {
            let _ = std::fs::remove_file(&temp);
            let mut inner = state.lock();
            let error = inner.session.ffmpeg_error();
            inner.session.fail(error);
        }
    }

    restore_window(app);
    emit_status(app, &status(app));
}

/// Menulis catatan rekaman ke `<nama video>.json`.
fn write_info(video: &Path, info: &RecordingInfo) -> AppResult<()> {
    let (Some(folder), Some(stem)) = (video.parent(), video.file_stem()) else {
        return Err(AppError::new(ErrorCode::Io));
    };
    let text = serde_json::to_string_pretty(info).map_err(|_| AppError::new(ErrorCode::Io))?;
    write_atomic(folder, &format!("{}.json", stem.to_string_lossy()), &text)
}

/// Menghentikan rekaman dengan rapi. Kembali segera; hasil akhirnya datang
/// lewat event `perekam://status` (`done` berisi `path`).
pub fn stop(app: &AppHandle) -> AppResult<Status> {
    let current = {
        let state = app.state::<RecorderState>();
        let mut inner = state.lock();
        inner.session.request_stop()?;
        if let Some(child) = inner.child.as_mut() {
            // Bila `q` tidak terkirim, pengatur waktu di bawah yang mematikan.
            let _ = ffmpeg::request_quit(child);
        }
        inner.session.status()
    };
    emit_status(app, &current);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STOP_TIMEOUT).await;
        let stuck = {
            let state = app.state::<RecorderState>();
            let mut inner = state.lock();
            if inner.session.phase() == Phase::Stopping {
                inner.child.take()
            } else {
                None
            }
        };
        if let Some(child) = stuck {
            let _ = child.kill();
        }
    });
    Ok(current)
}

/// Menambah penanda waktu pada rekaman yang sedang berjalan.
pub fn mark(app: &AppHandle, label: &str) -> AppResult<Mark> {
    app.state::<RecorderState>()
        .lock()
        .session
        .mark(label, now_ms())
}

#[tauri::command]
pub async fn perekam_sumber(app: AppHandle) -> AppResult<Sources> {
    sources(&app).await
}

#[tauri::command]
pub async fn perekam_mulai(app: AppHandle, opsi: RecordOptions) -> AppResult<Status> {
    start(&app, opsi).await
}

#[tauri::command]
pub fn perekam_henti(app: AppHandle) -> AppResult<Status> {
    stop(&app)
}

#[tauri::command]
pub fn perekam_status(app: AppHandle) -> Status {
    status(&app)
}

#[tauri::command]
pub fn perekam_tanda(app: AppHandle, label: String) -> AppResult<Mark> {
    mark(&app, &label)
}
