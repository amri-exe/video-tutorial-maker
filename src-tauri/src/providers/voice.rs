//! Antarmuka penyedia suara AI. Bagian naskah dan suara memakai `build` lalu
//! `synthesize` untuk membuat narasi tiap langkah.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::settings::{Settings, VoiceProviderId};

use super::azure::AzureVoice;
use super::elevenlabs::ElevenLabsVoice;

/// Naskah langkah sebelum dan sesudah. Penyedia yang mendukungnya memakai ini
/// supaya nada suara antar langkah menyambung.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpeechContext {
    pub previous_text: Option<String>,
    pub next_text: Option<String>,
}

/// Waktu mulai dan selesai tiap huruf narasi, dalam detik. Dipakai bagian
/// ekspor untuk subtitle. Tiga daftar ini sama panjangnya.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Alignment {
    pub characters: Vec<String>,
    pub starts: Vec<f64>,
    pub ends: Vec<f64>,
}

impl Alignment {
    /// Daftar yang panjangnya tidak sama dianggap tidak ada.
    pub fn checked(self) -> Option<Self> {
        let len = self.characters.len();
        (len > 0 && self.starts.len() == len && self.ends.len() == len).then_some(self)
    }

    /// Waktu selesai huruf terakhir, dalam milidetik.
    pub fn duration_ms(&self) -> Option<u64> {
        let end = self.ends.iter().copied().fold(f64::NAN, f64::max);
        (end.is_finite() && end > 0.0).then(|| (end * 1000.0).round() as u64)
    }
}

/// Hasil narasi satu langkah.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    /// Audio MP3.
    pub audio: Vec<u8>,
    /// Kosong bila penyedia tidak memberi waktu per huruf.
    pub alignment: Option<Alignment>,
}

#[async_trait]
pub trait VoiceProvider: Send + Sync {
    /// Mengecek kunci API dan suara yang dipilih tanpa membuat audio.
    async fn test_connection(&self) -> AppResult<()>;

    /// Mengubah teks menjadi audio MP3.
    async fn synthesize(&self, text: &str) -> AppResult<Vec<u8>>;

    /// Membuat narasi satu langkah. Bawaan: sama dengan `synthesize`, tanpa
    /// konteks dan tanpa waktu per huruf.
    async fn narrate(&self, text: &str, _context: &SpeechContext) -> AppResult<Speech> {
        Ok(Speech {
            audio: self.synthesize(text).await?,
            alignment: None,
        })
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_needs_equal_lengths() {
        let good = Alignment {
            characters: vec!["H".into(), "i".into()],
            starts: vec![0.0, 0.2],
            ends: vec![0.2, 0.45],
        };
        assert_eq!(good.clone().checked().unwrap().duration_ms(), Some(450));
        let mut bad = good;
        bad.ends.pop();
        assert!(bad.checked().is_none());
        assert!(Alignment::default().checked().is_none());
    }
}
