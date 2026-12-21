//! Perintah yang dipanggil tampilan lewat `invoke`. Nama perintah memakai
//! bahasa Indonesia supaya sama dengan rancangan (mis. `suara_coba`).

use std::path::PathBuf;

use base64::Engine;
use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::providers::{pilot, voice};
use crate::secrets::{self, SecretId, SecretStatus};
use crate::settings::{self, Settings, VoiceProviderId};

/// Batas teks "Coba suara", supaya uji coba tidak menghabiskan kuota.
const SAMPLE_TEXT_MAX_CHARS: usize = 300;

/// Folder data aplikasi di PC pengguna (di Windows: `%APPDATA%\<identifier>`).
fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|_| AppError::new(ErrorCode::Io))
}

#[tauri::command]
pub fn pengaturan_muat(app: AppHandle) -> AppResult<Settings> {
    settings::load(&data_dir(&app)?)
}

#[tauri::command]
pub fn pengaturan_simpan(app: AppHandle, pengaturan: Settings) -> AppResult<Settings> {
    settings::save(&data_dir(&app)?, pengaturan)
}

#[tauri::command]
pub fn kunci_status(app: AppHandle) -> AppResult<SecretStatus> {
    secrets::status(&data_dir(&app)?)
}

#[tauri::command]
pub fn kunci_simpan(app: AppHandle, penyedia: SecretId, nilai: String) -> AppResult<()> {
    secrets::set(&data_dir(&app)?, penyedia, &nilai)
}

#[tauri::command]
pub fn kunci_hapus(app: AppHandle, penyedia: SecretId) -> AppResult<()> {
    secrets::delete(&data_dir(&app)?, penyedia)
}

fn voice_id(penyedia: SecretId) -> Option<VoiceProviderId> {
    match penyedia {
        SecretId::Elevenlabs => Some(VoiceProviderId::Elevenlabs),
        SecretId::Azure => Some(VoiceProviderId::Azure),
        SecretId::Claude | SecretId::Openai => None,
    }
}

fn voice_secret(penyedia: VoiceProviderId) -> SecretId {
    match penyedia {
        VoiceProviderId::Elevenlabs => SecretId::Elevenlabs,
        VoiceProviderId::Azure => SecretId::Azure,
    }
}

/// Mengecek kunci API dan isian tersimpan milik satu penyedia.
#[tauri::command]
pub async fn koneksi_uji(app: AppHandle, penyedia: SecretId) -> AppResult<()> {
    let dir = data_dir(&app)?;
    let settings = settings::load(&dir)?;
    let api_key = secrets::require(&dir, penyedia)?;

    if let Some(id) = voice_id(penyedia) {
        return voice::build(id, &settings, api_key)?
            .test_connection()
            .await;
    }
    match penyedia {
        SecretId::Claude => pilot::test_claude(api_key, &settings.pilot.claude_model_id).await,
        _ => pilot::test_openai(&api_key, &settings.pilot.openai_model_id).await,
    }
}

/// Membuat contoh audio dari teks pendek. Mengembalikan MP3 dalam base64.
#[tauri::command]
pub async fn suara_coba(
    app: AppHandle,
    penyedia: VoiceProviderId,
    teks: String,
) -> AppResult<String> {
    let teks = teks.trim();
    if teks.is_empty() {
        return Err(AppError::missing_field("sampleText"));
    }
    if teks.chars().count() > SAMPLE_TEXT_MAX_CHARS {
        return Err(AppError::invalid_field("sampleText"));
    }

    let dir = data_dir(&app)?;
    let settings = settings::load(&dir)?;
    let api_key = secrets::require(&dir, voice_secret(penyedia))?;
    let audio = voice::build(penyedia, &settings, api_key)?
        .synthesize(teks)
        .await?;
    Ok(base64::engine::general_purpose::STANDARD.encode(audio))
}
