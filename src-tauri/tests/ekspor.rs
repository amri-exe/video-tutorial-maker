//! Tes ekspor dengan FFmpeg sungguhan. Klip dan narasi dibuat FFmpeg sendiri
//! (pola uji dan nada), jadi tidak butuh rekaman. Dilewati bila FFmpeg tidak
//! terpasang di mesin uji.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use video_tutorial_maker_lib::error::ErrorCode;
use video_tutorial_maker_lib::export::input::{BlurRegion, ExportInput, ExportStep, Quality};
use video_tutorial_maker_lib::export::runner::Ffmpeg;
use video_tutorial_maker_lib::export::{self, Progress};

fn ffmpeg() -> Option<Ffmpeg> {
    let ffmpeg = Ffmpeg::locate();
    if ffmpeg.available() {
        Some(ffmpeg)
    } else {
        eprintln!("FFmpeg tidak ditemukan, tes ekspor dilewati.");
        None
    }
}

fn make(args: &[&str], output: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-y", "-v", "error"])
        .args(args)
        .arg(output)
        .status()
        .expect("ffmpeg jalan");
    assert!(status.success(), "gagal membuat {}", output.display());
}

/// Klip 2 detik, 1280×720, dengan suara.
fn clip(dir: &Path) -> PathBuf {
    let path = dir.join("klip satu.mp4");
    make(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=25:d=2",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=2",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
        &path,
    );
    path
}

/// Narasi tiruan 3 detik, mono 44,1 kHz (beda dari target, sengaja).
fn narration(dir: &Path) -> PathBuf {
    let path = dir.join("narasi.mp3");
    make(&["-f", "lavfi", "-i", "sine=f=220:r=44100:d=3"], &path);
    path
}

fn input(dir: &Path) -> ExportInput {
    let clip = clip(dir);
    let narration = narration(dir);
    ExportInput {
        project_id: "uji".into(),
        output_path: dir.join("hasil").join("video.mp4"),
        quality: Quality::P720,
        write_srt: true,
        steps: vec![
            ExportStep {
                title: "Buka aplikasi".into(),
                clip_path: Some(clip.clone()),
                narration_path: Some(narration.clone()),
                caption: "Buka folder C:\\Users lalu klik {Simpan}.".into(),
                on_screen_text: "Langkah 1".into(),
                blur_regions: vec![BlurRegion {
                    x: 100,
                    y: 100,
                    width: 300,
                    height: 80,
                    start_ms: 0,
                    end_ms: 1500,
                }],
            },
            ExportStep {
                title: "Kartu judul".into(),
                narration_path: Some(narration),
                caption: "Langkah ini tidak punya rekaman.".into(),
                ..Default::default()
            },
            ExportStep {
                title: "Tanpa narasi".into(),
                clip_path: Some(clip),
                ..Default::default()
            },
        ],
    }
}

#[test]
fn ekspor_tiga_langkah_jadi_satu_mp4() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let input = input(dir.path());
    let work = dir.path().join("cache");
    let cancel = AtomicBool::new(false);

    let mut seen: Vec<Progress> = Vec::new();
    let outcome = export::run(&ffmpeg, &input, &work, &cancel, &mut |p| seen.push(p)).unwrap();

    // Narasi 3 d + jeda 0,4 d; kartu judul sama; klip 2 d apa adanya.
    let clip_ms = outcome.duration_ms - 6800;
    assert!((1950..=2100).contains(&clip_ms), "durasi klip {clip_ms}");
    assert_eq!(outcome.reused_segments, 0);
    assert_eq!(outcome.output_path, input.output_path);

    let media = ffmpeg
        .probe(&outcome.output_path)
        .unwrap()
        .expect("MP4 terbaca");
    assert!(media.has_video && media.has_audio);
    assert_eq!(media.size, Some((1280, 720)));
    let drift = media.duration_ms.abs_diff(outcome.duration_ms);
    assert!(drift <= 150, "durasi berkas meleset {drift} ms");

    let srt = std::fs::read_to_string(outcome.srt_path.as_ref().unwrap()).unwrap();
    assert!(srt.contains("1\r\n00:00:00,000 --> 00:00:03,"));
    assert!(srt.contains("2\r\n00:00:03,4"));
    assert!(srt.contains("C:\\Users lalu klik {Simpan}."));

    assert!(seen
        .windows(2)
        .all(|pair| pair[0].percent <= pair[1].percent));
    assert_eq!(seen.last().unwrap().percent, 100.0);
    assert!(!work.join("daftar.txt").exists());
    assert!(!input.output_path.with_extension("mp4.part").exists());

    // Untuk melihat hasil dengan mata: VTM_SIMPAN_HASIL=<folder>.
    if let Some(keep) = std::env::var_os("VTM_SIMPAN_HASIL") {
        std::fs::copy(&outcome.output_path, Path::new(&keep).join("video.mp4")).unwrap();
    }

    // Ekspor ulang: semua segmen dari cache, berkas lama tidak ditimpa.
    let again = export::run(&ffmpeg, &input, &work, &cancel, &mut |_| {}).unwrap();
    assert_eq!(again.reused_segments, 3);
    assert_eq!(
        again.output_path,
        dir.path().join("hasil").join("video (2).mp4")
    );

    // Mengubah satu langkah hanya merender langkah itu.
    let mut changed = input.clone();
    changed.steps[1].caption = "Teks baru.".into();
    let third = export::run(&ffmpeg, &changed, &work, &cancel, &mut |_| {}).unwrap();
    assert_eq!(third.reused_segments, 2);
}

#[test]
fn batal_tidak_meninggalkan_berkas_keluaran() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let input = input(dir.path());
    let cancel = AtomicBool::new(false);

    // Batalkan begitu render langkah pertama melaporkan kemajuan.
    let error = export::run(
        &ffmpeg,
        &input,
        &dir.path().join("cache"),
        &cancel,
        &mut |p| {
            if p.percent > 0.0 {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    )
    .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    let leftovers: Vec<_> = std::fs::read_dir(dir.path().join("hasil"))
        .map(|entries| entries.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "tersisa: {leftovers:?}");
    let parts = std::fs::read_dir(dir.path().join("cache"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .count();
    assert_eq!(parts, 0);
}

#[test]
fn berkas_rusak_menunjuk_nomor_langkah() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let mut input = input(dir.path());
    let broken = dir.path().join("rusak.mp4");
    std::fs::write(&broken, b"bukan video").unwrap();
    input.steps[2].clip_path = Some(broken);

    let cancel = AtomicBool::new(false);
    let error = export::run(
        &ffmpeg,
        &input,
        &dir.path().join("cache"),
        &cancel,
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ExportMediaInvalid);
    assert_eq!(error.detail.as_deref(), Some("3"));
}
