//! Antarmuka penyedia suara AI. Bagian naskah dan suara memakai `build` lalu
//! `synthesize` untuk membuat narasi tiap langkah.

use async_trait::async_trait;

use crate::error::AppResult;
use crate::settings::{Settings, VoiceProviderId};

use super::azure::AzureVoice;
use super::elevenlabs::ElevenLabsVoice;

#[async_trait]
pub trait VoiceProvider: Send + Sync {
    /// Mengecek kunci API dan suara yang dipilih tanpa membuat audio.
    async fn test_connection(&self) -> AppResult<()>;

    /// Mengubah teks menjadi audio MP3.
    async fn synthesize(&self, text: &str) -> AppResult<Vec<u8>>;
}

/// Membuat penyedia suara dari Pengaturan. Galat `missing_field` bila ada
/// isian yang belum diisi; tidak ada nilai pengganti.
pub fn build(
    id: VoiceProviderId,
    settings: &Settings,
    api_key: String,
) -> AppResult<Box<dyn VoiceProvider>> {
    Ok(match id {
        VoiceProviderId::Elevenlabs => {
            Box::new(ElevenLabsVoice::new(&settings.voice.elevenlabs, api_key)?)
        }
        VoiceProviderId::Azure => Box::new(AzureVoice::new(&settings.voice.azure, api_key)?),
    })
}
