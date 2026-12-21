//! Mesin Rust amrigolek Video Tutorial Maker.
//!
//! Bagian lain (perekam, naskah, ekspor, Mode Otomatis) membaca Pengaturan
//! lewat `settings::load` dan kunci API lewat `secrets::get`. Kunci API tidak
//! pernah dikirim ke tampilan (WebView).

pub mod commands;
pub mod error;
pub mod providers;
pub mod secrets;
pub mod settings;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::pengaturan_muat,
            commands::pengaturan_simpan,
            commands::kunci_status,
            commands::kunci_simpan,
            commands::kunci_hapus,
            commands::koneksi_uji,
            commands::suara_coba,
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi");
}
