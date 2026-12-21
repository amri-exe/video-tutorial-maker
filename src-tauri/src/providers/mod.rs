//! Penyedia layanan luar. Semua panggilan jaringan dilakukan dari sini (sisi
//! Rust), tidak pernah dari tampilan, supaya kunci API tidak terlihat di WebView.
//!
//! - `voice`: antarmuka `VoiceProvider` + ElevenLabs dan Azure Speech.
//! - `pilot`: cek kunci dan Model ID untuk Claude API dan OpenAI API.
//!   Antarmuka `PilotProvider` (computer use) ditambahkan oleh bagian Mode Otomatis.

pub mod azure;
pub mod elevenlabs;
pub mod pilot;
pub mod voice;

use std::time::Duration;

use crate::error::{AppError, AppResult, ErrorCode};

const USER_AGENT: &str = concat!("amrigolek-video-tutorial-maker/", env!("CARGO_PKG_VERSION"));

pub(crate) fn http_client(timeout: Duration) -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(timeout)
        .build()
        .map_err(|_| AppError::new(ErrorCode::Network))
}

/// Mengubah balasan yang bukan sukses menjadi galat aplikasi.
pub(crate) fn ensure_success(response: reqwest::Response) -> AppResult<reqwest::Response> {
    let status = response.status();
    if status.is_success() {
        Ok(response)
    } else {
        Err(AppError::from_status(status.as_u16()))
    }
}

/// Menolak nilai yang akan menjadi bagian alamat (URL) bila memuat karakter
/// di luar daftar aman. Ini mencegah isian mengubah tujuan permintaan, yang
/// bisa mengirim kunci API ke alamat lain.
pub(crate) fn require_url_safe(field: &str, value: &str, extra: &[char]) -> AppResult<()> {
    if value.is_empty() {
        return Err(AppError::missing_field(field));
    }
    let safe = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || extra.contains(&c));
    if safe {
        Ok(())
    } else {
        Err(AppError::invalid_field(field))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_safe_check() {
        assert!(require_url_safe("x", "abc-123", &['-']).is_ok());
        assert_eq!(
            require_url_safe("x", "", &[]).unwrap_err(),
            AppError::missing_field("x")
        );
        for bad in ["a/b", "a.b", "a?b", "a#b", "a b", "a@b", "é"] {
            assert_eq!(
                require_url_safe("x", bad, &['-']).unwrap_err(),
                AppError::invalid_field("x")
            );
        }
    }
}
