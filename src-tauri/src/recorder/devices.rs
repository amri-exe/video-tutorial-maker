//! Sumber rekaman: monitor (lewat DXGI, sama dengan penomoran `ddagrab`) dan
//! mikrofon (lewat daftar perangkat DirectShow milik FFmpeg).

use serde::Serialize;

use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    /// `output_idx` untuk `ddagrab`.
    pub index: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Microphone {
    /// Nama yang diberikan ke FFmpeg (`audio=<id>`).
    pub id: String,
    /// Nama yang ditampilkan ke pengguna.
    pub name: String,
}

/// Monitor pada kartu grafis pertama, urut seperti `output_idx` di `ddagrab`.
#[cfg(windows)]
pub fn list_monitors() -> AppResult<Vec<Monitor>> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

    use crate::error::{AppError, ErrorCode};

    let failed = |_| AppError::new(ErrorCode::Io);
    let mut monitors = Vec::new();
    // SAFETY: panggilan COM DXGI biasa; semua objek dilepas otomatis oleh
    // pembungkus `windows` saat keluar dari cakupan.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(failed)?;
        let adapter = factory.EnumAdapters1(0).map_err(failed)?;
        let mut index = 0;
        // EnumOutputs gagal dengan DXGI_ERROR_NOT_FOUND setelah monitor terakhir.
        while let Ok(output) = adapter.EnumOutputs(index) {
            let desc = output.GetDesc().map_err(failed)?;
            let rect = desc.DesktopCoordinates;
            let length = desc
                .DeviceName
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(desc.DeviceName.len());
            monitors.push(Monitor {
                index,
                name: String::from_utf16_lossy(&desc.DeviceName[..length]),
                width: (rect.right - rect.left).unsigned_abs(),
                height: (rect.bottom - rect.top).unsigned_abs(),
                primary: rect.left == 0 && rect.top == 0,
            });
            index += 1;
        }
    }
    Ok(monitors)
}

/// Di luar Windows tidak ada sumber rekaman.
#[cfg(not(windows))]
pub fn list_monitors() -> AppResult<Vec<Monitor>> {
    Ok(Vec::new())
}

/// Isi di antara tanda kutip pertama dan terakhir pada satu baris.
fn quoted(line: &str) -> Option<&str> {
    let start = line.find('"')? + 1;
    let end = line.rfind('"')?;
    (end > start).then(|| &line[start..end])
}

/// Membaca mikrofon dari stderr `ffmpeg -list_devices true -f dshow -i dummy`.
///
/// Mendukung dua bentuk keluaran: yang baru (`"Nama" (audio)`) dan yang lama
/// (judul bagian "DirectShow audio devices"). "Alternative name" dipakai
/// sebagai id karena tidak berisi titik dua, yang punya arti khusus di dshow.
pub fn parse_dshow_microphones(stderr: &str) -> Vec<Microphone> {
    let mut microphones: Vec<Microphone> = Vec::new();
    let mut audio_section = false;
    let mut last_was_audio = false;

    for line in stderr.lines() {
        // Awalan baris berbeda antarversi: `[dshow @ ...]` atau `[in#0 @ ...]`.
        if !line.trim_start().starts_with('[') {
            continue;
        }
        if line.contains("DirectShow video devices") {
            audio_section = false;
            last_was_audio = false;
            continue;
        }
        if line.contains("DirectShow audio devices") {
            audio_section = true;
            last_was_audio = false;
            continue;
        }
        let Some(value) = quoted(line) else { continue };

        if line.contains("Alternative name") {
            if last_was_audio {
                if let Some(microphone) = microphones.last_mut() {
                    microphone.id = value.to_string();
                }
            }
            last_was_audio = false;
            continue;
        }

        let tail = line.rsplit('"').next().unwrap_or("");
        last_was_audio = if tail.contains("(audio)") {
            true
        } else if tail.contains("(video)") || tail.contains("(none)") {
            false
        } else {
            audio_section
        };
        if last_was_audio {
            microphones.push(Microphone {
                id: value.to_string(),
                name: value.to_string(),
            });
        }
    }
    microphones
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW_FORMAT: &str = r#"[dshow @ 000001] "Integrated Camera" (video)
[dshow @ 000001]   Alternative name "@device_pnp_\\?\usb#vid_04f2&pid_b6d0#{65e8773d}\global"
[dshow @ 000001] "Mikrofon (Realtek(R) Audio)" (audio)
[dshow @ 000001]   Alternative name "@device_cm_{33D9A762-90C8-11D0-BD43-00A0C911CE86}\wave_{AAAA}"
[dshow @ 000001] "Headset "Gaming" (USB)" (audio)
[dshow @ 000001]   Alternative name "@device_cm_{33D9A762-90C8-11D0-BD43-00A0C911CE86}\wave_{BBBB}"
[in#0 @ 000002] Error opening input: Immediate exit requested
"#;

    const OLD_FORMAT: &str = r#"[dshow @ 0000] DirectShow video devices (some may be both video and audio devices)
[dshow @ 0000]  "USB Camera"
[dshow @ 0000]     Alternative name "@device_pnp_cam"
[dshow @ 0000] DirectShow audio devices
[dshow @ 0000]  "Microphone (USB Audio)"
[dshow @ 0000]     Alternative name "@device_cm_{X}\wave_{Y}"
"#;

    #[test]
    fn reads_audio_devices_with_alternative_name_as_id() {
        let microphones = parse_dshow_microphones(NEW_FORMAT);
        assert_eq!(microphones.len(), 2);
        assert_eq!(microphones[0].name, "Mikrofon (Realtek(R) Audio)");
        assert_eq!(
            microphones[0].id,
            r"@device_cm_{33D9A762-90C8-11D0-BD43-00A0C911CE86}\wave_{AAAA}"
        );
        assert_eq!(microphones[1].name, r#"Headset "Gaming" (USB)"#);
        assert!(microphones[1].id.ends_with("wave_{BBBB}"));
    }

    /// Keluaran asli FFmpeg 9.1 di PC uji (21 Des 2026).
    const FFMPEG_9_FORMAT: &str = r#"[in#0 @ 0000012a5b0c20c0] "OBS Virtual Camera" (video)
[in#0 @ 0000012a5b0c20c0]   Alternative name "@device_sw_{860BB310-5D01-11D0-BD3B-00A0C911CE86}\{A3FCE0F5-3493-419F-958A-ABA1250EC20B}"
[in#0 @ 0000012a5b0c20c0] "CABLE Output (VB-Audio Virtual Cable)" (audio)
[in#0 @ 0000012a5b0c20c0]   Alternative name "@device_cm_{33D9A762-90C8-11D0-BD43-00A0C911CE86}\wave_{BB189B20-47A9-4DB4-AC27-73F60D527E64}"
Error opening input file dummy.
"#;

    #[test]
    fn reads_ffmpeg_9_prefix() {
        let microphones = parse_dshow_microphones(FFMPEG_9_FORMAT);
        assert_eq!(microphones.len(), 1);
        assert_eq!(microphones[0].name, "CABLE Output (VB-Audio Virtual Cable)");
        assert!(microphones[0].id.starts_with("@device_cm_{33D9A762"));
    }

    #[test]
    fn reads_old_sectioned_format() {
        let microphones = parse_dshow_microphones(OLD_FORMAT);
        assert_eq!(
            microphones,
            vec![Microphone {
                id: r"@device_cm_{X}\wave_{Y}".into(),
                name: "Microphone (USB Audio)".into(),
            }]
        );
    }

    #[test]
    fn device_without_alternative_name_uses_its_name() {
        let microphones = parse_dshow_microphones("[dshow @ 1] \"Mic\" (audio)\n");
        assert_eq!(microphones[0].id, "Mic");
    }

    #[test]
    fn no_devices_gives_empty_list() {
        assert!(parse_dshow_microphones("Could not enumerate audio only devices").is_empty());
        assert!(parse_dshow_microphones("Error opening input file \"dummy\" (audio)").is_empty());
    }
}
