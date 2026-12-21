//! Perintah proyek, langkah, dan narasi yang dipanggil tampilan lewat `invoke`.
//!
//! Perintah yang mengubah langkah mengembalikan daftar langkah terbaru, supaya
//! tampilan selalu menampilkan isi database.

use std::path::PathBuf;

use base64::Engine;
use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::providers::voice;
use crate::secrets::{self, SecretId};
use crate::settings::{self, VoiceProviderId};

use super::db::Db;
use super::narration::{self, StepView, SCRIPT_MAX_CHARS};
use super::ProjectSummary;

/// Batas teks di layar (judul pendek).
const SCREEN_TEXT_MAX_CHARS: usize = 200;
/// Naskah boleh disimpan sedikit lebih panjang dari batas narasi, supaya
/// ketikan tidak hilang; pembuatan suara yang menolaknya.
const STORED_SCRIPT_MAX_CHARS: usize = SCRIPT_MAX_CHARS * 4;

fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|_| AppError::new(ErrorCode::Io))
}

/// Konteks satu proyek: folder data, folder proyek, dan database yang terbuka.
struct Project {
    data_dir: PathBuf,
    dir: PathBuf,
    db: Db,
}

impl Project {
    fn open(app: &AppHandle, id: &str) -> AppResult<Self> {
        let data_dir = data_dir(app)?;
        let dir = super::project_dir(&data_dir, id)?;
        let db = Db::open(&dir)?;
        Ok(Self { data_dir, dir, db })
    }

    fn steps(&self) -> AppResult<Vec<StepView>> {
        let voice = settings::load(&self.data_dir)?.voice;
        narration::steps_view(&self.db, &self.dir, &voice)
    }
}

fn voice_secret(id: VoiceProviderId) -> SecretId {
    match id {
        VoiceProviderId::Elevenlabs => SecretId::Elevenlabs,
        VoiceProviderId::Azure => SecretId::Azure,
    }
}

#[tauri::command]
pub fn proyek_daftar(app: AppHandle) -> AppResult<Vec<ProjectSummary>> {
    super::list(&data_dir(&app)?)
}

#[tauri::command]
pub fn proyek_buat(app: AppHandle, nama: String) -> AppResult<ProjectSummary> {
    super::create(&data_dir(&app)?, &nama)
}

#[tauri::command]
pub fn langkah_daftar(app: AppHandle, proyek: String) -> AppResult<Vec<StepView>> {
    Project::open(&app, &proyek)?.steps()
}

#[tauri::command]
pub fn langkah_tambah(app: AppHandle, proyek: String) -> AppResult<Vec<StepView>> {
    let project = Project::open(&app, &proyek)?;
    project.db.add_step("", "")?;
    project.steps()
}

#[tauri::command]
pub fn langkah_simpan(
    app: AppHandle,
    proyek: String,
    id: i64,
    naskah: String,
    teks_layar: String,
) -> AppResult<Vec<StepView>> {
    if naskah.chars().count() > STORED_SCRIPT_MAX_CHARS {
        return Err(AppError::invalid_field("script"));
    }
    let teks_layar = teks_layar.trim();
    if teks_layar.chars().count() > SCREEN_TEXT_MAX_CHARS {
        return Err(AppError::invalid_field("screenText"));
    }
    let project = Project::open(&app, &proyek)?;
    project.db.update_step(id, &naskah, teks_layar)?;
    project.steps()
}

#[tauri::command]
pub fn langkah_hapus(app: AppHandle, proyek: String, id: i64) -> AppResult<Vec<StepView>> {
    let project = Project::open(&app, &proyek)?;
    let audio = project.db.narration(id)?.map(|row| row.file);
    project.db.delete_step(id)?;
    if let Some(file) = audio {
        narration::remove_audio(&project.dir, &file);
    }
    project.steps()
}

#[tauri::command]
pub fn langkah_pindah(
    app: AppHandle,
    proyek: String,
    id: i64,
    naik: bool,
) -> AppResult<Vec<StepView>> {
    let mut project = Project::open(&app, &proyek)?;
    project.db.move_step(id, naik)?;
    project.steps()
}

/// "Tempel naskah": tiap paragraf menjadi satu langkah baru di akhir.
#[tauri::command]
pub fn naskah_tempel(app: AppHandle, proyek: String, teks: String) -> AppResult<Vec<StepView>> {
    let project = Project::open(&app, &proyek)?;
    narration::paste(&project.db, &teks)?;
    project.steps()
}

/// Membuat narasi satu langkah dengan penyedia aktif. Bila audio yang ada
/// masih cocok, layanan tidak dipanggil.
#[tauri::command]
pub async fn narasi_buat(app: AppHandle, proyek: String, id: i64) -> AppResult<Vec<StepView>> {
    // Koneksi database tidak ditahan selama menunggu layanan.
    let (data_dir, dir, job, settings) = {
        let project = Project::open(&app, &proyek)?;
        let settings = settings::load(&project.data_dir)?;
        let job = narration::prepare(&project.db, &project.dir, &settings.voice, id)?;
        (project.data_dir, project.dir, job, settings)
    };

    if let Some(job) = job {
        let api_key = secrets::require(&data_dir, voice_secret(job.provider))?;
        let speech = voice::build(job.provider, &settings, api_key)?
            .narrate(&job.text, &job.context)
            .await?;
        narration::store(&Db::open(&dir)?, &dir, &job, &speech)?;
    }
    narration::steps_view(&Db::open(&dir)?, &dir, &settings.voice)
}

/// Audio narasi satu langkah, MP3 dalam base64, untuk diputar di tampilan.
#[tauri::command]
pub fn narasi_audio(app: AppHandle, proyek: String, id: i64) -> AppResult<String> {
    let project = Project::open(&app, &proyek)?;
    let audio = narration::read_audio(&project.db, &project.dir, id)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(audio))
}
