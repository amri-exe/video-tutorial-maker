//! Sidik segmen. Segmen yang masukannya tidak berubah tidak dirender ulang.

use std::path::Path;
use std::time::UNIX_EPOCH;

use super::input::{ExportStep, Quality};

/// Naikkan bila cara render berubah, supaya cache lama tidak terpakai.
const RENDER_VERSION: u32 = 1;

/// FNV-1a 64-bit: sederhana dan hasilnya sama di semua PC dan versi Rust.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Ukuran dan waktu ubah berkas. Berkas yang diganti akan mengubah sidik.
fn file_stamp(path: Option<&Path>) -> String {
    let Some(path) = path else {
        return "-".into();
    };
    let meta = std::fs::metadata(path).ok();
    let size = meta.as_ref().map_or(0, |m| m.len());
    let modified = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis());
    format!("{}|{size}|{modified}", path.display())
}

pub fn segment_key(step: &ExportStep, quality: Quality) -> String {
    let blur: Vec<String> = step
        .blur_regions
        .iter()
        .map(|r| {
            format!(
                "{},{},{},{},{},{}",
                r.x, r.y, r.width, r.height, r.start_ms, r.end_ms
            )
        })
        .collect();
    let description = [
        RENDER_VERSION.to_string(),
        format!("{}x{}@{}", quality.width(), quality.height(), quality.fps()),
        file_stamp(step.clip()),
        file_stamp(step.narration()),
        step.title.clone(),
        step.caption.clone(),
        step.on_screen_text.clone(),
        blur.join(";"),
    ]
    .join("\u{1f}");
    format!("{:016x}", fnv1a(description.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidik_tetap_untuk_masukan_sama_dan_berubah_bila_teks_berubah() {
        let step = ExportStep {
            caption: "Halo".into(),
            ..Default::default()
        };
        let mut other = step.clone();
        other.caption = "Halo!".into();
        assert_eq!(
            segment_key(&step, Quality::P1080),
            segment_key(&step, Quality::P1080)
        );
        assert_ne!(
            segment_key(&step, Quality::P1080),
            segment_key(&other, Quality::P1080)
        );
        assert_ne!(
            segment_key(&step, Quality::P1080),
            segment_key(&step, Quality::P720)
        );
        assert_eq!(segment_key(&step, Quality::P1080).len(), 16);
    }

    #[test]
    fn berkas_yang_diganti_mengubah_sidik() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("a.mp4");
        std::fs::write(&clip, b"satu").unwrap();
        let step = ExportStep {
            clip_path: Some(clip.clone()),
            ..Default::default()
        };
        let before = segment_key(&step, Quality::P1080);
        std::fs::write(&clip, b"dua lebih panjang").unwrap();
        assert_ne!(before, segment_key(&step, Quality::P1080));
    }
}
