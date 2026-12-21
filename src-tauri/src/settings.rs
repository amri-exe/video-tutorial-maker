//! Pengaturan yang bukan rahasia, disimpan di `settings.json` di folder data
//! aplikasi. Isian penyedia kosong sampai pengguna mengisinya; tidak ada
//! Voice ID, Model ID, atau region bawaan di kode.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

const FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Id,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceProviderId {
    #[default]
    Elevenlabs,
    Azure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PilotProviderId {
    Claude,
    Openai,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseSpeed {
    Slow,
    #[default]
    Medium,
    Fast,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralSettings {
    pub language: Language,
    pub theme: Theme,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ElevenLabsSettings {
    pub voice_id: String,
    pub model_id: String,
    /// 0.0–1.0. Kosong sampai diisi.
    pub stability: Option<f64>,
    /// 0.0–1.0. Kosong sampai diisi.
    pub similarity: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AzureSettings {
    pub region: String,
    pub voice_name: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VoiceSettings {
    pub active_provider: VoiceProviderId,
    pub elevenlabs: ElevenLabsSettings,
    pub azure: AzureSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PilotSettings {
    /// Belum dipilih sampai pengguna memilih.
    pub provider: Option<PilotProviderId>,
    pub claude_model_id: String,
    pub openai_model_id: String,
    pub mouse_speed: MouseSpeed,
    /// Kecepatan ketik, huruf per detik.
    pub typing_cps: u32,
    /// Batas langkah per sesi. Wajib diisi sebelum Mode Otomatis jalan.
    pub max_steps: Option<u32>,
    /// Batas token (satuan pemakaian AI) per sesi. Wajib diisi sebelum Mode Otomatis jalan.
    pub token_limit: Option<u64>,
    /// Batas biaya per sesi dalam USD. Hanya bisa dijaga bila dua harga di bawah diisi.
    pub cost_limit_usd: Option<f64>,
    /// Harga token masukan, USD per 1 juta token. Opsional.
    pub price_input_usd_per_mtok: Option<f64>,
    /// Harga token keluaran, USD per 1 juta token. Opsional.
    pub price_output_usd_per_mtok: Option<f64>,
}

pub const TYPING_CPS_MIN: u32 = 1;
pub const TYPING_CPS_MAX: u32 = 20;
const TYPING_CPS_DEFAULT: u32 = 8;

impl Default for PilotSettings {
    fn default() -> Self {
        Self {
            provider: None,
            claude_model_id: String::new(),
            openai_model_id: String::new(),
            mouse_speed: MouseSpeed::default(),
            typing_cps: TYPING_CPS_DEFAULT,
            max_steps: None,
            token_limit: None,
            cost_limit_usd: None,
            price_input_usd_per_mtok: None,
            price_output_usd_per_mtok: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub general: GeneralSettings,
    pub voice: VoiceSettings,
    pub pilot: PilotSettings,
}

impl Settings {
    /// Merapikan spasi dan menolak nilai di luar rentang.
    pub fn normalized(mut self) -> AppResult<Self> {
        for text in [
            &mut self.voice.elevenlabs.voice_id,
            &mut self.voice.elevenlabs.model_id,
            &mut self.voice.azure.region,
            &mut self.voice.azure.voice_name,
            &mut self.pilot.claude_model_id,
            &mut self.pilot.openai_model_id,
        ] {
            *text = text.trim().to_string();
        }

        check_unit_range("stability", self.voice.elevenlabs.stability)?;
        check_unit_range("similarity", self.voice.elevenlabs.similarity)?;

        if !(TYPING_CPS_MIN..=TYPING_CPS_MAX).contains(&self.pilot.typing_cps) {
            return Err(AppError::invalid_field("typingCps"));
        }
        if self.pilot.max_steps == Some(0) {
            return Err(AppError::invalid_field("maxSteps"));
        }
        if self.pilot.token_limit == Some(0) {
            return Err(AppError::invalid_field("tokenLimit"));
        }
        for (field, value) in [
            ("costLimitUsd", self.pilot.cost_limit_usd),
            ("priceInputUsdPerMtok", self.pilot.price_input_usd_per_mtok),
            (
                "priceOutputUsdPerMtok",
                self.pilot.price_output_usd_per_mtok,
            ),
        ] {
            if value.is_some_and(|number| !number.is_finite() || number <= 0.0) {
                return Err(AppError::invalid_field(field));
            }
        }
        Ok(self)
    }
}

fn check_unit_range(field: &str, value: Option<f64>) -> AppResult<()> {
    match value {
        Some(number) if !(0.0..=1.0).contains(&number) => Err(AppError::invalid_field(field)),
        _ => Ok(()),
    }
}

fn file_path(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

/// Membaca pengaturan. Berkas yang belum ada berarti pengaturan awal.
pub fn load(dir: &Path) -> AppResult<Settings> {
    match fs::read_to_string(file_path(dir)) {
        Ok(text) => serde_json::from_str(&text).map_err(|_| AppError::invalid_field(FILE_NAME)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error.into()),
    }
}

/// Menyimpan pengaturan setelah dirapikan, lalu mengembalikan hasil yang tersimpan.
pub fn save(dir: &Path, settings: Settings) -> AppResult<Settings> {
    let settings = settings.normalized()?;
    let text =
        serde_json::to_string_pretty(&settings).map_err(|_| AppError::invalid_field(FILE_NAME))?;
    write_atomic(dir, FILE_NAME, &text)?;
    Ok(settings)
}

/// Menulis ke berkas sementara lalu mengganti nama, supaya berkas tidak
/// terpotong bila aplikasi berhenti di tengah penulisan.
pub(crate) fn write_atomic(dir: &Path, name: &str, text: &str) -> AppResult<()> {
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{name}.tmp"));
    fs::write(&temp, text)?;
    fs::rename(&temp, dir.join(name))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    #[test]
    fn default_has_no_provider_values() {
        let settings = Settings::default();
        assert_eq!(settings.voice.active_provider, VoiceProviderId::Elevenlabs);
        assert!(settings.voice.elevenlabs.voice_id.is_empty());
        assert!(settings.voice.elevenlabs.model_id.is_empty());
        assert_eq!(settings.voice.elevenlabs.stability, None);
        assert_eq!(settings.voice.elevenlabs.similarity, None);
        assert!(settings.voice.azure.region.is_empty());
        assert!(settings.voice.azure.voice_name.is_empty());
        assert_eq!(settings.pilot.provider, None);
        assert!(settings.pilot.claude_model_id.is_empty());
        assert!(settings.pilot.openai_model_id.is_empty());
        assert_eq!(settings.pilot.max_steps, None);
        assert_eq!(settings.pilot.cost_limit_usd, None);
        assert_eq!(settings.pilot.token_limit, None);
        assert_eq!(settings.pilot.price_input_usd_per_mtok, None);
        assert_eq!(settings.pilot.price_output_usd_per_mtok, None);
        assert_eq!(settings.pilot.mouse_speed, MouseSpeed::Medium);
        assert_eq!(settings.pilot.typing_cps, 8);
    }

    #[test]
    fn missing_file_loads_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).unwrap(), Settings::default());
    }

    #[test]
    fn save_then_load_round_trips_and_trims() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        settings.general.language = Language::En;
        settings.voice.elevenlabs.voice_id = "  suara-uji  ".into();
        settings.voice.elevenlabs.stability = Some(0.4);
        settings.pilot.provider = Some(PilotProviderId::Openai);
        settings.pilot.max_steps = Some(30);

        let saved = save(dir.path(), settings).unwrap();
        assert_eq!(saved.voice.elevenlabs.voice_id, "suara-uji");
        assert_eq!(load(dir.path()).unwrap(), saved);
    }

    #[test]
    fn partial_file_fills_the_rest_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(file_path(dir.path()), r#"{"general":{"theme":"light"}}"#).unwrap();
        let settings = load(dir.path()).unwrap();
        assert_eq!(settings.general.theme, Theme::Light);
        assert_eq!(settings.general.language, Language::Id);
        assert_eq!(settings.pilot, PilotSettings::default());
    }

    #[test]
    fn rejects_out_of_range_values() {
        let dir = tempfile::tempdir().unwrap();

        let mut settings = Settings::default();
        settings.voice.elevenlabs.stability = Some(1.5);
        assert_eq!(
            save(dir.path(), settings).unwrap_err(),
            AppError::invalid_field("stability")
        );

        let mut settings = Settings::default();
        settings.pilot.typing_cps = 0;
        assert_eq!(
            save(dir.path(), settings).unwrap_err().code,
            ErrorCode::InvalidField
        );

        let mut settings = Settings::default();
        settings.pilot.cost_limit_usd = Some(0.0);
        assert_eq!(
            save(dir.path(), settings).unwrap_err().code,
            ErrorCode::InvalidField
        );

        let mut settings = Settings::default();
        settings.pilot.token_limit = Some(0);
        assert_eq!(
            save(dir.path(), settings).unwrap_err(),
            AppError::invalid_field("tokenLimit")
        );

        let mut settings = Settings::default();
        settings.pilot.price_output_usd_per_mtok = Some(-1.0);
        assert_eq!(
            save(dir.path(), settings).unwrap_err(),
            AppError::invalid_field("priceOutputUsdPerMtok")
        );

        let mut settings = Settings::default();
        settings.pilot.max_steps = Some(0);
        assert_eq!(
            save(dir.path(), settings).unwrap_err().code,
            ErrorCode::InvalidField
        );
    }
}
