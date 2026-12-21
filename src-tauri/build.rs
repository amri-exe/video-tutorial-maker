use std::path::PathBuf;

/// FFmpeg dibundel sebagai sidecar (`bundle.externalBin`). Berkasnya tidak ada
/// di repo; di Windows diunduh dengan `scripts/fetch-ffmpeg.ps1`.
fn ensure_ffmpeg_sidecar() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let windows = target.contains("windows");
    let name = format!("ffmpeg-{target}{}", if windows { ".exe" } else { "" });
    let path = PathBuf::from("binaries").join(name);
    println!("cargo:rerun-if-changed={}", path.display());
    if path.exists() {
        return;
    }
    if windows {
        panic!(
            "FFmpeg belum ada di {}. Jalankan: npm run ffmpeg:unduh",
            path.display()
        );
    }
    // Di luar Windows perekam tidak jalan. Berkas kosong cukup supaya
    // `cargo check` dan tes unit bisa berjalan.
    std::fs::create_dir_all("binaries").expect("gagal membuat folder binaries");
    std::fs::write(&path, b"").expect("gagal membuat berkas pengganti FFmpeg");
}

fn main() {
    ensure_ffmpeg_sidecar();
    tauri_build::build()
}
