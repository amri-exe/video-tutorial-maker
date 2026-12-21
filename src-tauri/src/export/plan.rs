//! Menyusun argumen FFmpeg. Semua fungsi di sini murni (tanpa menyentuh
//! berkas), supaya mudah dites.
//!
//! Fase A: tiap langkah dirender jadi segmen seragam (ukuran, fps, codec,
//! audio sama). Fase B: segmen digabung tanpa encode ulang.

use std::ffi::OsString;
use std::path::Path;

use super::input::{BlurRegion, ExportStep, Quality, MIN_BLUR_SIDE};

/// Jeda setelah narasi selesai, sebelum langkah berikutnya.
pub const PAUSE_MS: u64 = 400;
/// Lama minimal kartu judul (langkah tanpa klip).
pub const CARD_MIN_MS: u64 = 3000;
/// Warna latar kartu judul.
const CARD_COLOR: &str = "0x0F172A";
/// Nama folder font di dalam folder kerja.
pub const FONTS_DIR: &str = "fonts";

/// Yang perlu diketahui dari satu berkas media.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Media {
    pub duration_ms: u64,
    pub has_video: bool,
    pub has_audio: bool,
    /// Ukuran gambar, bila terbaca.
    pub size: Option<(u32, u32)>,
}

/// Lama segmen (Q1a): ikuti yang lebih panjang antara klip dan narasi.
pub fn segment_duration(clip_ms: Option<u64>, narration_ms: Option<u64>) -> u64 {
    match (clip_ms, narration_ms) {
        (Some(clip), Some(narration)) => clip.max(narration + PAUSE_MS),
        (Some(clip), None) => clip,
        (None, Some(narration)) => narration.max(CARD_MIN_MS) + PAUSE_MS,
        (None, None) => CARD_MIN_MS,
    }
}

fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

fn parse_clock(text: &str) -> Option<u64> {
    let mut parts = text.trim().split(':');
    let hours: u64 = parts.next()?.parse().ok()?;
    let minutes: u64 = parts.next()?.parse().ok()?;
    let secs: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3_600_000 + minutes * 60_000 + (secs * 1000.0).round() as u64)
}

fn parse_size(line: &str) -> Option<(u32, u32)> {
    line.split([',', ' ', '['])
        .filter_map(|token| {
            let (w, h) = token.split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        })
        .find(|&(w, h)| w >= 16 && h >= 16)
}

/// Membaca keluaran `ffmpeg -i <berkas>` (stderr). `None` bila durasi tidak
/// terbaca, artinya berkas bukan media yang sah.
pub fn parse_probe(stderr: &str) -> Option<Media> {
    let mut media = Media::default();
    let mut found = false;
    for line in stderr.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Duration:") {
            let value = rest.split(',').next()?;
            media.duration_ms = parse_clock(value)?;
            found = true;
        } else if line.starts_with("Stream #") {
            if let Some((_, video)) = line.split_once("Video:") {
                // Sampul album di MP3 juga terbaca sebagai video; abaikan.
                if !line.contains("(attached pic)") {
                    media.has_video = true;
                    media.size = parse_size(video);
                }
            } else if line.contains("Audio:") {
                media.has_audio = true;
            }
        }
    }
    (found && media.duration_ms > 0).then_some(media)
}

/// Membaca satu baris `-progress pipe:1`. Mengembalikan posisi dalam ms.
pub fn parse_progress(line: &str) -> Option<u64> {
    // Walau bernama "ms", nilai `out_time_ms` adalah mikrodetik.
    let value = line
        .strip_prefix("out_time_us=")
        .or_else(|| line.strip_prefix("out_time_ms="))?;
    value
        .trim()
        .parse::<i64>()
        .ok()
        .map(|us| us.max(0) as u64 / 1000)
}

/// Memotong area buram supaya tetap di dalam gambar. `None` bila areanya di
/// luar gambar atau terlalu kecil.
fn clamp_blur(region: &BlurRegion, size: Option<(u32, u32)>) -> Option<(u32, u32, u32, u32)> {
    let (mut w, mut h) = (region.width, region.height);
    if let Some((clip_w, clip_h)) = size {
        if region.x >= clip_w || region.y >= clip_h {
            return None;
        }
        w = w.min(clip_w - region.x);
        h = h.min(clip_h - region.y);
    }
    // Ukuran genap, supaya cocok dengan format warna video.
    let (w, h) = (w & !1, h & !1);
    (w >= MIN_BLUR_SIDE && h >= MIN_BLUR_SIDE).then_some((region.x, region.y, w, h))
}

fn blur_chain(regions: &[BlurRegion], size: Option<(u32, u32)>, graph: &mut String) -> String {
    let mut current = "0:v".to_string();
    for (index, region) in regions.iter().enumerate() {
        let Some((x, y, w, h)) = clamp_blur(region, size) else {
            continue;
        };
        // Radius buram dibatasi ukuran bidang warna (setengah ukuran gambar).
        let radius = (w.min(h) / 4).saturating_sub(1).clamp(1, 24);
        graph.push_str(&format!(
            "[{current}]split[b{index}a][b{index}b];\
             [b{index}b]crop={w}:{h}:{x}:{y},boxblur={radius}:3[b{index}c];\
             [b{index}a][b{index}c]overlay={x}:{y}:enable='between(t,{},{})'[b{index}o];",
            seconds(region.start_ms),
            seconds(region.end_ms),
        ));
        current = format!("b{index}o");
    }
    current
}

fn ext(args: &mut Vec<OsString>, items: &[&str]) {
    args.extend(items.iter().map(OsString::from));
}

/// Yang dibutuhkan untuk merender satu segmen.
pub struct Segment<'a> {
    pub step: &'a ExportStep,
    pub quality: Quality,
    pub clip: Option<Media>,
    pub duration_ms: u64,
    /// Nama berkas ASS di folder kerja, bila ada teks.
    pub ass_name: Option<&'a str>,
    /// Nama berkas keluaran di folder kerja.
    pub out_name: &'a str,
}

/// Argumen FFmpeg fase A. FFmpeg dijalankan dari folder kerja, jadi berkas
/// ASS, font, dan keluaran memakai nama relatif. Ini menghindari masalah
/// escape path Windows di dalam filter.
pub fn segment_args(segment: &Segment) -> Vec<OsString> {
    let Segment {
        step,
        quality,
        clip,
        duration_ms,
        ass_name,
        out_name,
    } = segment;
    let (w, h, fps) = (quality.width(), quality.height(), quality.fps());
    let mut args: Vec<OsString> = Vec::new();

    ext(
        &mut args,
        &["-y", "-hide_banner", "-loglevel", "error", "-nostats"],
    );
    ext(&mut args, &["-progress", "pipe:1", "-stats_period", "0.5"]);

    // Masukan 0: gambar.
    let clip_path = step.clip().filter(|_| clip.is_some());
    match clip_path {
        Some(path) => {
            ext(&mut args, &["-i"]);
            args.push(path.into());
        }
        None => {
            let color = format!("color=c={CARD_COLOR}:s={w}x{h}:r={fps}");
            ext(&mut args, &["-f", "lavfi", "-i", &color]);
        }
    }

    // Masukan 1: suara. Q2a: bila ada narasi, suara asli klip dibisukan.
    let clip_audio = clip_path.is_some() && clip.is_some_and(|m| m.has_audio);
    let audio_source = match step.narration() {
        Some(path) => {
            args.push("-i".into());
            args.push(path.into());
            "1:a"
        }
        None if clip_audio => "0:a",
        None => {
            ext(
                &mut args,
                &["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"],
            );
            "1:a"
        }
    };

    let mut graph = String::new();
    let video_source = match clip_path {
        Some(_) => blur_chain(&step.blur_regions, clip.and_then(|m| m.size), &mut graph),
        None => "0:v".to_string(),
    };
    graph.push_str(&format!(
        "[{video_source}]fps={fps},scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,\
         pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1"
    ));
    // Q1a: narasi lebih panjang dari klip, gambar terakhir dibekukan.
    if let Some(media) = clip.filter(|m| clip_path.is_some() && m.duration_ms < *duration_ms) {
        let freeze = duration_ms - media.duration_ms + 1000;
        graph.push_str(&format!(
            ",tpad=stop_mode=clone:stop_duration={}",
            seconds(freeze)
        ));
    }
    if let Some(name) = ass_name {
        graph.push_str(&format!(",subtitles=f={name}:fontsdir={FONTS_DIR}"));
    }
    graph.push_str(",format=yuv420p[v];");
    graph.push_str(&format!(
        "[{audio_source}]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad[a]"
    ));

    let duration = seconds(*duration_ms);
    let (fps_text, gop) = (fps.to_string(), (fps * 2).to_string());
    ext(
        &mut args,
        &["-filter_complex", &graph, "-map", "[v]", "-map", "[a]"],
    );
    ext(&mut args, &["-t", &duration]);
    ext(
        &mut args,
        &["-c:v", "libx264", "-preset", "medium", "-crf", "20"],
    );
    ext(
        &mut args,
        &[
            "-r",
            &fps_text,
            "-g",
            &gop,
            "-video_track_timescale",
            "15360",
        ],
    );
    ext(
        &mut args,
        &["-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-ac", "2"],
    );
    ext(&mut args, &["-f", "mp4", out_name]);
    args
}

/// Isi berkas daftar untuk fase B.
pub fn concat_list(segment_names: &[String]) -> String {
    segment_names
        .iter()
        .map(|name| format!("file '{name}'\n"))
        .collect()
}

/// Argumen FFmpeg fase B: gabung tanpa encode ulang, lalu `+faststart`
/// supaya video langsung bisa diputar di web.
pub fn concat_args(list_name: &str, output: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        list_name,
        "-c",
        "copy",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    args.push(output.into());
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const CLIP: Media = Media {
        duration_ms: 5000,
        has_video: true,
        has_audio: true,
        size: Some((2560, 1440)),
    };

    fn joined(args: &[OsString]) -> String {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn args_for(
        step: &ExportStep,
        clip: Option<Media>,
        duration_ms: u64,
        ass: Option<&str>,
    ) -> String {
        joined(&segment_args(&Segment {
            step,
            quality: Quality::P1080,
            clip,
            duration_ms,
            ass_name: ass,
            out_name: "seg.mp4",
        }))
    }

    #[test]
    fn durasi_mengikuti_yang_lebih_panjang() {
        assert_eq!(segment_duration(Some(5000), Some(8000)), 8400);
        assert_eq!(segment_duration(Some(9000), Some(8000)), 9000);
        assert_eq!(segment_duration(Some(5000), None), 5000);
        assert_eq!(segment_duration(None, Some(1000)), 3400);
        assert_eq!(segment_duration(None, None), 3000);
    }

    #[test]
    fn membaca_keluaran_probe() {
        let text = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'a.mp4':\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 900 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 2560x1440 [SAR 1:1 DAR 16:9], 800 kb/s, 30 fps\n  Stream #0:1[0x2](und): Audio: aac (LC), 48000 Hz, stereo, fltp\n";
        assert_eq!(
            parse_probe(text),
            Some(Media {
                duration_ms: 62_500,
                has_video: true,
                has_audio: true,
                size: Some((2560, 1440)),
            })
        );
        assert_eq!(parse_probe("a.txt: Invalid data found"), None);
        assert_eq!(parse_probe("  Duration: N/A, bitrate: N/A"), None);
    }

    #[test]
    fn sampul_mp3_bukan_video() {
        let text = "  Duration: 00:00:03.00, start: 0.0\n  Stream #0:0: Audio: mp3, 44100 Hz, mono\n  Stream #0:1: Video: mjpeg, yuvj420p, 500x500 (attached pic)\n";
        let media = parse_probe(text).unwrap();
        assert!(media.has_audio && !media.has_video);
    }

    #[test]
    fn membaca_baris_kemajuan() {
        assert_eq!(parse_progress("out_time_us=1500000"), Some(1500));
        assert_eq!(parse_progress("out_time_ms=2000000"), Some(2000));
        assert_eq!(parse_progress("out_time_us=-9223372036854775807"), Some(0));
        assert_eq!(parse_progress("frame=12"), None);
    }

    #[test]
    fn narasi_lebih_panjang_membekukan_gambar_dan_membisukan_klip() {
        let step = ExportStep {
            clip_path: Some(PathBuf::from("/klip/a b.mp4")),
            narration_path: Some(PathBuf::from("/suara/n.mp3")),
            ..Default::default()
        };
        let text = args_for(&step, Some(CLIP), 8400, Some("seg.ass"));
        assert!(text.contains("-i /klip/a b.mp4 -i /suara/n.mp3"));
        assert!(text.contains("tpad=stop_mode=clone:stop_duration=4.400"));
        assert!(text.contains("subtitles=f=seg.ass:fontsdir=fonts"));
        assert!(text.contains("[1:a]aresample=48000"));
        assert!(text.contains("-t 8.400"));
        assert!(text.contains("scale=1920:1080:force_original_aspect_ratio=decrease"));
        assert!(text.ends_with("-f mp4 seg.mp4"));
    }

    #[test]
    fn tanpa_narasi_memakai_suara_klip_tanpa_bekukan() {
        let step = ExportStep {
            clip_path: Some(PathBuf::from("/klip/a.mp4")),
            ..Default::default()
        };
        let text = args_for(&step, Some(CLIP), 5000, None);
        assert!(text.contains("[0:a]aresample=48000"));
        assert!(!text.contains("tpad"));
        assert!(!text.contains("subtitles"));
        assert!(!text.contains("anullsrc"));
    }

    #[test]
    fn klip_bisu_tanpa_narasi_diberi_senyap() {
        let step = ExportStep {
            clip_path: Some(PathBuf::from("/klip/a.mp4")),
            ..Default::default()
        };
        let silent = Media {
            has_audio: false,
            ..CLIP
        };
        let text = args_for(&step, Some(silent), 5000, None);
        assert!(text.contains("anullsrc=r=48000:cl=stereo"));
        assert!(text.contains("[1:a]aresample"));
    }

    #[test]
    fn tanpa_klip_jadi_kartu_judul() {
        let step = ExportStep {
            narration_path: Some(PathBuf::from("/suara/n.mp3")),
            blur_regions: vec![BlurRegion {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
                start_ms: 0,
                end_ms: 1000,
            }],
            ..Default::default()
        };
        let text = args_for(&step, None, 3400, Some("seg.ass"));
        assert!(text.contains("-f lavfi -i color=c=0x0F172A:s=1920x1080:r=30"));
        assert!(!text.contains("boxblur"));
    }

    #[test]
    fn area_buram_dipotong_ke_dalam_gambar() {
        let region = |x, y, width, height| BlurRegion {
            x,
            y,
            width,
            height,
            start_ms: 1500,
            end_ms: 4000,
        };
        let step = ExportStep {
            clip_path: Some(PathBuf::from("/klip/a.mp4")),
            blur_regions: vec![region(2500, 100, 301, 81), region(9000, 0, 50, 50)],
            ..Default::default()
        };
        let text = args_for(&step, Some(CLIP), 5000, None);
        assert!(text.contains("crop=60:80:2500:100,boxblur=14:3"));
        assert!(text.contains("overlay=2500:100:enable='between(t,1.500,4.000)'[b0o];[b0o]fps=30"));
        assert!(!text.contains("b1a"));
    }

    #[test]
    fn gabung_tanpa_encode_ulang() {
        let text = joined(&concat_args(
            "daftar.txt",
            Path::new("/hasil/video.mp4.part"),
        ));
        assert!(text.contains("-f concat -safe 0 -i daftar.txt -c copy -movflags +faststart"));
        assert!(text.ends_with("-f mp4 /hasil/video.mp4.part"));
        assert_eq!(
            concat_list(&["a.mp4".into(), "b.mp4".into()]),
            "file 'a.mp4'\nfile 'b.mp4'\n"
        );
    }
}
