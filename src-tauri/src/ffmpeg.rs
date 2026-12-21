//! Pembungkus sidecar FFmpeg, dipakai bersama oleh perekam dan ekspor.
//!
//! Aturan: proses yang menulis berkas video dihentikan dengan `request_quit`
//! (huruf `q`), bukan dimatikan, supaya berkasnya tidak rusak.

use tauri::AppHandle;
use tauri_plugin_shell::process::{Command, CommandChild};
use tauri_plugin_shell::ShellExt;

use crate::error::{AppError, AppResult, ErrorCode};

/// Nama sidecar di `bundle.externalBin` (`binaries/ffmpeg`).
const SIDECAR: &str = "ffmpeg";

/// Perintah FFmpeg dengan argumen yang diberikan. Jalankan dengan `.spawn()`
/// (proses panjang) atau lewat `run` (proses pendek).
pub fn command(app: &AppHandle, args: Vec<String>) -> AppResult<Command> {
    app.shell()
        .sidecar(SIDECAR)
        .map(|command| command.args(args))
        .map_err(|_| AppError::new(ErrorCode::FfmpegMissing))
}

pub struct Finished {
    pub success: bool,
    pub stderr: String,
}

/// Menjalankan FFmpeg sampai selesai dan mengumpulkan stderr.
pub async fn run(app: &AppHandle, args: Vec<String>) -> AppResult<Finished> {
    let output = command(app, args)?
        .output()
        .await
        .map_err(|_| AppError::new(ErrorCode::FfmpegMissing))?;
    Ok(Finished {
        success: output.status.success(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Meminta FFmpeg menutup berkas dan keluar dengan rapi.
pub fn request_quit(child: &mut CommandChild) -> AppResult<()> {
    child
        .write(b"q")
        .map_err(|_| AppError::new(ErrorCode::Ffmpeg))
}

/// Satu baris keluaran `-progress pipe:1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Jumlah frame yang sudah ditulis.
    Frame(u64),
    /// Panjang video yang sudah ditulis, dalam milidetik.
    OutTimeMs(u64),
    End,
}

pub fn parse_progress(line: &str) -> Option<Progress> {
    let (key, value) = line.trim().split_once('=')?;
    match key {
        "frame" => value.trim().parse().ok().map(Progress::Frame),
        "out_time_us" => value
            .trim()
            .parse::<u64>()
            .ok()
            .map(|us| Progress::OutTimeMs(us / 1000)),
        "progress" if value.trim() == "end" => Some(Progress::End),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_lines() {
        assert_eq!(parse_progress("frame=42"), Some(Progress::Frame(42)));
        assert_eq!(
            parse_progress("out_time_us=1500000\r"),
            Some(Progress::OutTimeMs(1500))
        );
        assert_eq!(parse_progress("progress=end"), Some(Progress::End));
    }

    #[test]
    fn ignores_other_lines() {
        assert_eq!(parse_progress("progress=continue"), None);
        assert_eq!(parse_progress("out_time_us=N/A"), None);
        assert_eq!(parse_progress("bitrate= 512.0kbits/s"), None);
        assert_eq!(parse_progress("tanpa tanda sama dengan"), None);
    }
}
