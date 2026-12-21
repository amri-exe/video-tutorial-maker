//! Mesin Rust amrigolek Video Tutorial Maker.
//!
//! Bagian lain (perekam, naskah, ekspor, Mode Otomatis) membaca Pengaturan
//! lewat `settings::load` dan kunci API lewat `secrets::get`. Kunci API tidak
//! pernah dikirim ke tampilan (WebView).

pub mod commands;
pub mod error;
pub mod ffmpeg;
pub mod providers;
pub mod recorder;
pub mod secrets;
pub mod settings;

use tauri_plugin_global_shortcut::ShortcutState;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    // Satu-satunya tombol yang didaftarkan adalah Stop perekam.
                    if event.state() == ShortcutState::Pressed {
                        let _ = recorder::stop(app);
                    }
                })
                .build(),
        )
        .manage(recorder::RecorderState::default())
        .invoke_handler(tauri::generate_handler![
            commands::pengaturan_muat,
            commands::pengaturan_simpan,
            commands::kunci_status,
            commands::kunci_simpan,
            commands::kunci_hapus,
            commands::koneksi_uji,
            commands::suara_coba,
            recorder::perekam_sumber,
            recorder::perekam_mulai,
            recorder::perekam_henti,
            recorder::perekam_status,
            recorder::perekam_tanda,
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi");
}
