//! Mesin Rust amrigolek Video Tutorial Maker.
//!
//! Bagian lain (perekam, naskah, ekspor, Mode Otomatis) membaca Pengaturan
//! lewat `settings::load` dan kunci API lewat `secrets::get`. Kunci API tidak
//! pernah dikirim ke tampilan (WebView).

pub mod commands;
pub mod error;
pub mod pilot;
pub mod providers;
pub mod secrets;
pub mod settings;

pub fn run() {
    tauri::Builder::default()
        .manage(pilot::commands::PilotState::default())
        .invoke_handler(tauri::generate_handler![
            commands::pengaturan_muat,
            commands::pengaturan_simpan,
            commands::kunci_status,
            commands::kunci_simpan,
            commands::kunci_hapus,
            commands::koneksi_uji,
            commands::suara_coba,
            pilot::commands::pilot_rencana_susun,
            pilot::commands::pilot_jalankan,
            pilot::commands::pilot_keputusan,
            pilot::commands::pilot_hentikan,
            pilot::commands::pilot_status,
            pilot::commands::pilot_laporan,
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi");
}
