//! Penyusun argumen FFmpeg untuk perekam. Fungsi murni, jadi bisa dites
//! tanpa Windows.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const FPS_CHOICES: [u32; 2] = [30, 60];
/// Sisi terkecil area rekam, dalam piksel.
pub const AREA_MIN: u32 = 64;

/// Area di dalam satu monitor. `x` dan `y` dihitung dari pojok kiri atas monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordOptions {
    /// Nomor monitor (`output_idx` milik `ddagrab`).
    pub monitor: u32,
    /// Kosong = layar penuh.
    #[serde(default)]
    pub area: Option<Area>,
    /// Id mikrofon dari `perekam_sumber`. Kosong = tanpa suara.
    #[serde(default)]
    pub microphone: Option<String>,
    pub fps: u32,
    /// Folder tujuan. Kosong = folder Video milik pengguna.
    #[serde(default)]
    pub folder: Option<PathBuf>,
}

impl RecordOptions {
    /// Menolak nilai yang tidak sah dan membulatkan area ke angka genap
    /// (syarat H.264 yuv420p). `monitor_size` = (lebar, tinggi) bila diketahui.
    pub fn normalized(mut self, monitor_size: Option<(u32, u32)>) -> AppResult<Self> {
        if !FPS_CHOICES.contains(&self.fps) {
            return Err(AppError::invalid_field("fps"));
        }
        self.microphone = self
            .microphone
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty());

        if let Some(area) = &mut self.area {
            area.width -= area.width % 2;
            area.height -= area.height % 2;
            if area.width < AREA_MIN || area.height < AREA_MIN {
                return Err(AppError::invalid_field("area"));
            }
            if let Some((width, height)) = monitor_size {
                let fits = |start: u32, size: u32, limit: u32| {
                    start.checked_add(size).is_some_and(|end| end <= limit)
                };
                if !fits(area.x, area.width, width) || !fits(area.y, area.height, height) {
                    return Err(AppError::invalid_field("area"));
                }
            }
        }
        Ok(self)
    }
}

fn text(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

/// Argumen untuk merekam ke `output` (MKV, supaya berkas tetap terbaca bila
/// proses mati mendadak). Opsi harus sudah lewat `normalized`.
pub fn record_args(options: &RecordOptions, output: &Path) -> Vec<String> {
    let mut grab = format!(
        "ddagrab=output_idx={}:framerate={}:draw_mouse=1",
        options.monitor, options.fps
    );
    if let Some(area) = options.area {
        grab.push_str(&format!(
            ":offset_x={}:offset_y={}:video_size={}x{}",
            area.x, area.y, area.width, area.height
        ));
    }

    // Tanpa `-nostdin`: perekaman dihentikan dengan mengirim huruf `q`.
    let mut args = text(&["-hide_banner", "-y", "-loglevel", "warning", "-nostats"]);
    args.extend(text(&["-f", "lavfi", "-i"]));
    args.push(grab);
    if let Some(microphone) = &options.microphone {
        // Tanpa `-thread_queue_size`: FFmpeg 9 menolaknya sebagai opsi input.
        args.extend(text(&["-f", "dshow", "-audio_buffer_size", "50", "-i"]));
        args.push(format!("audio={microphone}"));
    }
    // `ddagrab` memberi frame di GPU; diturunkan ke RAM lalu dijadikan yuv420p
    // dengan ukuran genap untuk libx264.
    args.extend(text(&[
        "-vf",
        "hwdownload,format=bgra,crop=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "20",
        "-g",
    ]));
    args.push((options.fps * 2).to_string());
    if options.microphone.is_some() {
        args.extend(text(&["-c:a", "aac", "-b:a", "160k"]));
    }
    args.extend(text(&["-progress", "pipe:1"]));
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Argumen untuk menyalin MKV ke MP4 tanpa encode ulang.
pub fn remux_args(input: &Path, output: &Path) -> Vec<String> {
    let mut args = text(&["-hide_banner", "-y", "-loglevel", "error", "-nostdin", "-i"]);
    args.push(input.to_string_lossy().into_owned());
    args.extend(text(&["-c", "copy", "-movflags", "+faststart"]));
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Argumen untuk meminta daftar perangkat DirectShow (hasilnya di stderr).
pub fn list_devices_args() -> Vec<String> {
    text(&[
        "-hide_banner",
        "-nostdin",
        "-list_devices",
        "true",
        "-f",
        "dshow",
        "-i",
        "dummy",
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    fn options() -> RecordOptions {
        RecordOptions {
            monitor: 0,
            area: None,
            microphone: None,
            fps: 30,
            folder: None,
        }
    }

    fn joined(options: &RecordOptions) -> String {
        record_args(options, Path::new("out.mkv")).join(" ")
    }

    #[test]
    fn full_screen_without_microphone_has_no_audio() {
        let line = joined(&options());
        assert!(line.contains("-f lavfi -i ddagrab=output_idx=0:framerate=30:draw_mouse=1 -vf"));
        assert!(line.contains("-c:v libx264 -preset veryfast -crf 20 -g 60"));
        assert!(!line.contains("dshow"));
        assert!(!line.contains("-c:a"));
        assert!(!line.contains("-nostdin"));
        assert!(line.ends_with("-progress pipe:1 out.mkv"));
    }

    #[test]
    fn microphone_is_one_argument_after_dshow_input() {
        let mut options = options();
        options.microphone = Some("Mikrofon (USB Audio)".into());
        let args = record_args(&options, Path::new("out.mkv"));
        let at = args.iter().position(|arg| arg == "dshow").unwrap();
        assert_eq!(
            args[at..at + 5],
            [
                "dshow",
                "-audio_buffer_size",
                "50",
                "-i",
                "audio=Mikrofon (USB Audio)"
            ]
        );
        assert!(!args.iter().any(|arg| arg == "-thread_queue_size"));
        assert!(args.join(" ").contains("-c:a aac -b:a 160k"));
    }

    #[test]
    fn area_and_sixty_fps() {
        let mut options = options();
        options.monitor = 1;
        options.fps = 60;
        options.area = Some(Area {
            x: 100,
            y: 50,
            width: 1280,
            height: 720,
        });
        let line = joined(&options);
        assert!(line.contains(
            "ddagrab=output_idx=1:framerate=60:draw_mouse=1:offset_x=100:offset_y=50:video_size=1280x720"
        ));
        assert!(line.contains("-g 120"));
    }

    #[test]
    fn normalized_rounds_area_down_to_even() {
        let mut options = options();
        options.area = Some(Area {
            x: 1,
            y: 1,
            width: 801,
            height: 601,
        });
        let area = options
            .normalized(Some((1920, 1080)))
            .unwrap()
            .area
            .unwrap();
        assert_eq!((area.width, area.height), (800, 600));
    }

    #[test]
    fn normalized_rejects_bad_values() {
        let mut bad_fps = options();
        bad_fps.fps = 24;
        assert_eq!(
            bad_fps.normalized(None).unwrap_err(),
            AppError::invalid_field("fps")
        );

        let mut tiny = options();
        tiny.area = Some(Area {
            x: 0,
            y: 0,
            width: 10,
            height: 500,
        });
        assert_eq!(
            tiny.normalized(None).unwrap_err().code,
            ErrorCode::InvalidField
        );

        let mut outside = options();
        outside.area = Some(Area {
            x: 1000,
            y: 0,
            width: 1280,
            height: 720,
        });
        assert_eq!(
            outside.clone().normalized(Some((1920, 1080))).unwrap_err(),
            AppError::invalid_field("area")
        );
        // Ukuran monitor tidak diketahui: batas tidak dicek.
        assert!(outside.normalized(None).is_ok());
    }

    #[test]
    fn blank_microphone_means_none() {
        let mut options = options();
        options.microphone = Some("   ".into());
        assert_eq!(options.normalized(None).unwrap().microphone, None);
    }

    #[test]
    fn remux_copies_streams() {
        let line = remux_args(Path::new("a.mkv"), Path::new("a.mp4")).join(" ");
        assert!(line.ends_with("-i a.mkv -c copy -movflags +faststart a.mp4"));
    }
}
