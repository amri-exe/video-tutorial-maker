//! Menjalankan FFmpeg: mencari binary, membaca info berkas, membaca
//! kemajuan, dan menghentikan dengan rapi (kirim `q`) saat dibatalkan.
//!
//! Catatan: bila pembungkus bersama `ffmpeg.rs` dari bagian perekam sudah
//! masuk, isi berkas ini bisa dipindah ke sana.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{AppError, AppResult, ErrorCode};

use super::plan::{parse_probe, parse_progress, Media};

/// Variabel lingkungan untuk menunjuk FFmpeg lain (uji dan pengembangan).
pub const FFMPEG_ENV: &str = "VTM_FFMPEG";

#[cfg(windows)]
const BINARY: &str = "ffmpeg.exe";
#[cfg(not(windows))]
const BINARY: &str = "ffmpeg";

/// Hasil satu kali jalan FFmpeg yang gagal.
#[derive(Debug)]
pub enum RunError {
    Cancelled,
    /// Tidak bisa dijalankan sama sekali (binary tidak ada).
    Missing,
    /// Keluar dengan galat. Isi = ekor stderr, untuk berkas log.
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Ffmpeg {
    binary: PathBuf,
}

fn command(binary: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(binary);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: jangan munculkan jendela konsol hitam.
        command.creation_flags(0x0800_0000);
    }
    command
}

impl Ffmpeg {
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
        }
    }

    /// Urutan pencarian: variabel `VTM_FFMPEG`, sidecar di sebelah exe
    /// aplikasi, lalu `ffmpeg` di PATH.
    pub fn locate() -> Self {
        if let Some(path) = std::env::var_os(FFMPEG_ENV).filter(|v| !v.is_empty()) {
            return Self::new(path);
        }
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join(BINARY)))
            .filter(|path| path.is_file());
        Self::new(beside_exe.unwrap_or_else(|| PathBuf::from(BINARY)))
    }

    /// Benar bila FFmpeg bisa dijalankan.
    pub fn available(&self) -> bool {
        command(&self.binary)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Membaca durasi dan jenis isi satu berkas media.
    pub fn probe(&self, path: &Path) -> AppResult<Option<Media>> {
        let output = command(&self.binary)
            .args(["-hide_banner", "-i"])
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .map_err(|_| AppError::new(ErrorCode::FfmpegMissing))?;
        Ok(parse_probe(&String::from_utf8_lossy(&output.stderr)))
    }

    /// Menjalankan FFmpeg di folder `cwd`. `on_time` menerima posisi keluaran
    /// (ms) tiap kali FFmpeg melaporkan kemajuan. Argumen harus memuat
    /// `-progress pipe:1`.
    pub fn run(
        &self,
        cwd: &Path,
        args: &[OsString],
        cancel: &AtomicBool,
        on_time: &mut dyn FnMut(u64),
    ) -> Result<(), RunError> {
        let mut child = command(&self.binary)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| RunError::Missing)?;

        // stderr dibaca di thread lain supaya FFmpeg tidak macet menunggu.
        let mut stderr = child.stderr.take().expect("stderr dipipa");
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });

        let stdout = child.stdout.take().expect("stdout dipipa");
        let mut stdin = child.stdin.take();
        let mut cancelled = false;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(ms) = parse_progress(&line) {
                on_time(ms);
            }
            if !cancelled && cancel.load(Ordering::Relaxed) {
                cancelled = true;
                // `q` meminta FFmpeg berhenti dan menutup berkas dengan benar.
                if let Some(mut pipe) = stdin.take() {
                    let _ = pipe.write_all(b"q\n");
                }
            }
        }
        drop(stdin);
        let status = child.wait();
        let stderr_text = errors.join().unwrap_or_default();

        if cancelled || cancel.load(Ordering::Relaxed) {
            return Err(RunError::Cancelled);
        }
        match status {
            Ok(status) if status.success() => Ok(()),
            _ => Err(RunError::Failed(tail(&stderr_text, 2000))),
        }
    }
}

fn tail(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    text.chars().skip(count.saturating_sub(max_chars)).collect()
}
