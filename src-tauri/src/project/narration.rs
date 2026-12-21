//! Narasi per langkah: sidik (hash) untuk cache, penyimpanan audio, dan
//! bentuk data yang dikirim ke tampilan.
//!
//! Alur membuat narasi dibagi tiga supaya koneksi database tidak ditahan
//! selama menunggu layanan suara: `prepare` (baca), panggilan penyedia, lalu
//! `store` (tulis).

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::providers::voice::{Speech, SpeechContext};
use crate::settings::{VoiceProviderId, VoiceSettings};

use super::db::{Db, NarrationRow};

/// Batas naskah satu langkah, supaya salah tempel tidak menghabiskan kuota.
pub const SCRIPT_MAX_CHARS: usize = 5000;
/// Batas jumlah langkah dari satu kali "Tempel naskah".
pub const PASTE_MAX_STEPS: usize = 200;

const AUDIO_DIR: &str = "narasi";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NarrationState {
    /// Audio cocok dengan naskah dan pengaturan suara saat ini.
    Ready,
    /// Naskah atau pengaturan suara berubah sejak audio dibuat.
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NarrationView {
    pub state: NarrationState,
    pub duration_ms: u64,
    pub provider: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub id: i64,
    pub script: String,
    pub screen_text: String,
    /// Kosong bila langkah belum punya audio.
    pub narration: Option<NarrationView>,
}

/// Pekerjaan membuat narasi yang sudah siap dikirim ke penyedia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub step_id: i64,
    pub text: String,
    pub context: SpeechContext,
    pub provider: VoiceProviderId,
    fingerprint: String,
}

fn provider_name(id: VoiceProviderId) -> &'static str {
    match id {
        VoiceProviderId::Elevenlabs => "elevenlabs",
        VoiceProviderId::Azure => "azure",
    }
}

/// Sidik naskah + penyedia aktif + isian suaranya. Bila salah satu berubah,
/// sidik berubah dan audio lama dianggap usang. Naskah langkah tetangga tidak
/// ikut, supaya mengedit satu langkah tidak membuat langkah lain usang.
pub fn fingerprint(voice: &VoiceSettings, text: &str) -> String {
    let parts = match voice.active_provider {
        VoiceProviderId::Elevenlabs => serde_json::json!([
            "elevenlabs",
            voice.elevenlabs.voice_id,
            voice.elevenlabs.model_id,
            voice.elevenlabs.stability,
            voice.elevenlabs.similarity,
            text.trim(),
        ]),
        VoiceProviderId::Azure => serde_json::json!([
            "azure",
            voice.azure.region,
            voice.azure.voice_name,
            text.trim(),
        ]),
    };
    Sha256::digest(parts.to_string().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn audio_dir(project_dir: &Path) -> PathBuf {
    project_dir.join(AUDIO_DIR)
}

/// Nama berkas dari database dipakai sebagai path, jadi hanya nama polos
/// yang diterima.
fn audio_path(project_dir: &Path, file: &str) -> AppResult<PathBuf> {
    let plain = !file.is_empty()
        && !file.contains("..")
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if plain {
        Ok(audio_dir(project_dir).join(file))
    } else {
        Err(AppError::invalid_field("narration"))
    }
}

fn view(project_dir: &Path, row: NarrationRow, current: &str) -> Option<NarrationView> {
    let exists = audio_path(project_dir, &row.file).is_ok_and(|path| path.is_file());
    exists.then(|| NarrationView {
        state: if row.fingerprint == current {
            NarrationState::Ready
        } else {
            NarrationState::Stale
        },
        duration_ms: row.duration_ms,
        provider: row.provider,
    })
}

/// Semua langkah beserta status narasinya, menurut urutan.
pub fn steps_view(db: &Db, project_dir: &Path, voice: &VoiceSettings) -> AppResult<Vec<StepView>> {
    db.steps()?
        .into_iter()
        .map(|step| {
            let current = fingerprint(voice, &step.script);
            let narration = db
                .narration(step.id)?
                .and_then(|row| view(project_dir, row, &current));
            Ok(StepView {
                id: step.id,
                script: step.script,
                screen_text: step.screen_text,
                narration,
            })
        })
        .collect()
}

/// Menyiapkan pembuatan narasi satu langkah. `None` berarti audio yang ada
/// masih cocok (cache), jadi layanan tidak perlu dipanggil.
pub fn prepare(
    db: &Db,
    project_dir: &Path,
    voice: &VoiceSettings,
    step_id: i64,
) -> AppResult<Option<Job>> {
    let steps = db.steps()?;
    let index = steps
        .iter()
        .position(|step| step.id == step_id)
        .ok_or_else(|| AppError::invalid_field("step"))?;

    let text = steps[index].script.trim().to_string();
    if text.is_empty() {
        return Err(AppError::missing_field("script"));
    }
    if text.chars().count() > SCRIPT_MAX_CHARS {
        return Err(AppError::invalid_field("script"));
    }

    let fingerprint = fingerprint(voice, &text);
    if let Some(row) = db.narration(step_id)? {
        let state = view(project_dir, row, &fingerprint).map(|narration| narration.state);
        if state == Some(NarrationState::Ready) {
            return Ok(None);
        }
    }

    let neighbour = |offset: Option<usize>| {
        offset
            .and_then(|i| steps.get(i))
            .map(|step| step.script.trim().to_string())
            .filter(|script| !script.is_empty())
    };
    Ok(Some(Job {
        step_id,
        text,
        context: SpeechContext {
            previous_text: neighbour(index.checked_sub(1)),
            next_text: neighbour(Some(index + 1)),
        },
        provider: voice.active_provider,
        fingerprint,
    }))
}

/// Durasi audio dalam milidetik: diukur dari MP3, atau dari waktu per huruf
/// bila MP3 tidak bisa diukur.
fn duration_ms(speech: &Speech) -> AppResult<u64> {
    mp3_duration::from_read(&mut Cursor::new(&speech.audio))
        .ok()
        .map(|duration| duration.as_millis() as u64)
        .filter(|&ms| ms > 0)
        .or_else(|| speech.alignment.as_ref().and_then(|a| a.duration_ms()))
        .ok_or_else(|| AppError::with_detail(ErrorCode::Http, "200"))
}

/// Menyimpan audio hasil `job` ke folder proyek dan mencatatnya di database.
/// Audio lama dihapus setelah yang baru tercatat.
pub fn store(db: &Db, project_dir: &Path, job: &Job, speech: &Speech) -> AppResult<()> {
    let duration_ms = duration_ms(speech)?;
    let file = format!("langkah-{}-{}.mp3", job.step_id, &job.fingerprint[..12]);
    let path = audio_path(project_dir, &file)?;
    fs::create_dir_all(audio_dir(project_dir))?;
    let temp = path.with_extension("mp3.tmp");
    fs::write(&temp, &speech.audio)?;
    fs::rename(&temp, &path)?;

    let old = db.narration(job.step_id)?;
    let row = NarrationRow {
        provider: provider_name(job.provider).to_string(),
        fingerprint: job.fingerprint.clone(),
        file: file.clone(),
        duration_ms,
        alignment: speech
            .alignment
            .as_ref()
            .and_then(|alignment| serde_json::to_string(alignment).ok()),
    };
    if let Err(error) = db.set_narration(job.step_id, &row) {
        // Mis. langkah dihapus saat audio sedang dibuat.
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    if let Some(old) = old.filter(|old| old.file != file) {
        remove_audio(project_dir, &old.file);
    }
    Ok(())
}

/// Menghapus berkas audio. Gagal hapus tidak dianggap galat.
pub fn remove_audio(project_dir: &Path, file: &str) {
    if let Ok(path) = audio_path(project_dir, file) {
        let _ = fs::remove_file(path);
    }
}

/// Membaca audio narasi satu langkah (MP3), termasuk yang usang.
pub fn read_audio(db: &Db, project_dir: &Path, step_id: i64) -> AppResult<Vec<u8>> {
    let row = db
        .narration(step_id)?
        .ok_or_else(|| AppError::invalid_field("narration"))?;
    Ok(fs::read(audio_path(project_dir, &row.file)?)?)
}

/// Memecah naskah panjang: tiap paragraf (dipisah baris kosong) jadi satu
/// langkah. Baris di dalam paragraf digabung dengan spasi.
pub fn split_paragraphs(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim).chain(std::iter::once("")) {
        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(current.join(" "));
                current.clear();
            }
        } else {
            current.push(line);
        }
    }
    paragraphs
}

/// "Tempel naskah": menambah satu langkah per paragraf di akhir proyek.
pub fn paste(db: &Db, text: &str) -> AppResult<usize> {
    let paragraphs = split_paragraphs(text);
    if paragraphs.is_empty() {
        return Err(AppError::missing_field("script"));
    }
    let too_long = |p: &String| p.chars().count() > SCRIPT_MAX_CHARS;
    if paragraphs.len() > PASTE_MAX_STEPS || paragraphs.iter().any(too_long) {
        return Err(AppError::invalid_field("script"));
    }
    for paragraph in &paragraphs {
        db.add_step(paragraph, "")?;
    }
    Ok(paragraphs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::voice::Alignment;
    use crate::settings::{AzureSettings, ElevenLabsSettings};

    fn voice() -> VoiceSettings {
        VoiceSettings {
            active_provider: VoiceProviderId::Elevenlabs,
            elevenlabs: ElevenLabsSettings {
                voice_id: "SuaraUji".into(),
                model_id: "model-uji".into(),
                stability: Some(0.5),
                similarity: Some(0.7),
            },
            azure: AzureSettings {
                region: "wilayahuji".into(),
                voice_name: "xx-YY-UjiNeural".into(),
            },
        }
    }

    fn project() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        db.init_project("Uji", 1).unwrap();
        (dir, db)
    }

    /// Audio tiruan (bukan MP3 sungguhan) dengan waktu per huruf 0,5 detik.
    fn speech(bytes: &[u8]) -> Speech {
        Speech {
            audio: bytes.to_vec(),
            alignment: Some(Alignment {
                characters: vec!["a".into()],
                starts: vec![0.0],
                ends: vec![0.5],
            }),
        }
    }

    fn generate(db: &Db, dir: &Path, voice: &VoiceSettings, id: i64, bytes: &[u8]) -> bool {
        match prepare(db, dir, voice, id).unwrap() {
            Some(job) => {
                store(db, dir, &job, &speech(bytes)).unwrap();
                true
            }
            None => false,
        }
    }

    fn state(db: &Db, dir: &Path, voice: &VoiceSettings, index: usize) -> Option<NarrationState> {
        steps_view(db, dir, voice).unwrap()[index]
            .narration
            .as_ref()
            .map(|n| n.state)
    }

    fn audio_files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir.join(AUDIO_DIR))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn fingerprint_tracks_text_and_active_voice_only() {
        let base = voice();
        let print = fingerprint(&base, "Halo");
        assert_eq!(print.len(), 64);
        assert_eq!(print, fingerprint(&base, "  Halo\n"));
        assert_ne!(print, fingerprint(&base, "Halo."));

        let mut changed = voice();
        changed.elevenlabs.stability = Some(0.6);
        assert_ne!(print, fingerprint(&changed, "Halo"));

        // Isian penyedia yang tidak aktif tidak berpengaruh.
        let mut other = voice();
        other.azure.voice_name = "xx-YY-LainNeural".into();
        assert_eq!(print, fingerprint(&other, "Halo"));
        other.active_provider = VoiceProviderId::Azure;
        assert_ne!(print, fingerprint(&other, "Halo"));
    }

    #[test]
    fn second_request_uses_cache() {
        let (dir, db) = project();
        let voice = voice();
        let id = db.add_step("Buka menu Berkas.", "").unwrap();
        assert_eq!(state(&db, dir.path(), &voice, 0), None);

        assert!(generate(&db, dir.path(), &voice, id, b"satu"));
        assert_eq!(
            state(&db, dir.path(), &voice, 0),
            Some(NarrationState::Ready)
        );
        // Kedua kali: tidak ada pekerjaan, layanan tidak dipanggil.
        assert!(!generate(&db, dir.path(), &voice, id, b"dua"));
        assert_eq!(read_audio(&db, dir.path(), id).unwrap(), b"satu");

        let view = &steps_view(&db, dir.path(), &voice).unwrap()[0];
        let narration = view.narration.as_ref().unwrap();
        assert_eq!(narration.duration_ms, 500);
        assert_eq!(narration.provider, "elevenlabs");
    }

    #[test]
    fn edited_script_is_stale_until_regenerated() {
        let (dir, db) = project();
        let voice = voice();
        let id = db.add_step("Naskah lama.", "").unwrap();
        generate(&db, dir.path(), &voice, id, b"lama");

        db.update_step(id, "Naskah baru.", "").unwrap();
        assert_eq!(
            state(&db, dir.path(), &voice, 0),
            Some(NarrationState::Stale)
        );
        // Audio lama masih bisa diputar.
        assert_eq!(read_audio(&db, dir.path(), id).unwrap(), b"lama");

        assert!(generate(&db, dir.path(), &voice, id, b"baru"));
        assert_eq!(
            state(&db, dir.path(), &voice, 0),
            Some(NarrationState::Ready)
        );
        assert_eq!(read_audio(&db, dir.path(), id).unwrap(), b"baru");
        // Berkas lama dibersihkan.
        assert_eq!(audio_files(dir.path()).len(), 1);
    }

    #[test]
    fn changed_voice_settings_make_audio_stale() {
        let (dir, db) = project();
        let mut voice = voice();
        let id = db.add_step("Halo.", "").unwrap();
        generate(&db, dir.path(), &voice, id, b"x");
        voice.elevenlabs.voice_id = "SuaraLain".into();
        assert_eq!(
            state(&db, dir.path(), &voice, 0),
            Some(NarrationState::Stale)
        );
    }

    #[test]
    fn missing_audio_file_counts_as_no_narration() {
        let (dir, db) = project();
        let voice = voice();
        let id = db.add_step("Halo.", "").unwrap();
        generate(&db, dir.path(), &voice, id, b"x");
        fs::remove_dir_all(dir.path().join(AUDIO_DIR)).unwrap();
        assert_eq!(state(&db, dir.path(), &voice, 0), None);
        assert!(prepare(&db, dir.path(), &voice, id).unwrap().is_some());
    }

    #[test]
    fn job_carries_neighbour_scripts() {
        let (dir, db) = project();
        let voice = voice();
        let first = db.add_step("Satu.", "").unwrap();
        let middle = db.add_step(" Dua. ", "").unwrap();
        db.add_step("   ", "").unwrap();

        let job = prepare(&db, dir.path(), &voice, middle).unwrap().unwrap();
        assert_eq!(job.text, "Dua.");
        assert_eq!(job.context.previous_text.as_deref(), Some("Satu."));
        // Tetangga yang kosong tidak dikirim.
        assert_eq!(job.context.next_text, None);

        let job = prepare(&db, dir.path(), &voice, first).unwrap().unwrap();
        assert_eq!(job.context.previous_text, None);
        assert_eq!(job.context.next_text.as_deref(), Some("Dua."));
    }

    #[test]
    fn script_must_be_present_and_bounded() {
        let (dir, db) = project();
        let voice = voice();
        let empty = db.add_step("  ", "").unwrap();
        let long = db.add_step(&"a".repeat(SCRIPT_MAX_CHARS + 1), "").unwrap();
        assert_eq!(
            prepare(&db, dir.path(), &voice, empty).unwrap_err(),
            AppError::missing_field("script")
        );
        assert_eq!(
            prepare(&db, dir.path(), &voice, long).unwrap_err(),
            AppError::invalid_field("script")
        );
        assert_eq!(
            prepare(&db, dir.path(), &voice, 999).unwrap_err(),
            AppError::invalid_field("step")
        );
    }

    #[test]
    fn duration_is_measured_from_real_mp3() {
        // Nada 1,5 detik, MP3 44,1 kHz 128 kbps (format yang sama dengan narasi).
        let audio = include_bytes!("../../tests/fixtures/nada-1500ms.mp3").to_vec();
        let measured = duration_ms(&Speech {
            audio,
            alignment: None,
        })
        .unwrap();
        assert!((1450..=1600).contains(&measured), "{measured}");
    }

    #[test]
    fn audio_without_any_duration_is_rejected() {
        let (dir, db) = project();
        let voice = voice();
        let id = db.add_step("Halo.", "").unwrap();
        let job = prepare(&db, dir.path(), &voice, id).unwrap().unwrap();
        let silent = Speech {
            audio: b"bukan mp3".to_vec(),
            alignment: None,
        };
        assert_eq!(
            store(&db, dir.path(), &job, &silent).unwrap_err().code,
            ErrorCode::Http
        );
        assert!(audio_files(dir.path()).is_empty());
    }

    #[test]
    fn storing_for_a_deleted_step_leaves_no_file() {
        let (dir, db) = project();
        let voice = voice();
        let id = db.add_step("Halo.", "").unwrap();
        let job = prepare(&db, dir.path(), &voice, id).unwrap().unwrap();
        db.delete_step(id).unwrap();
        assert!(store(&db, dir.path(), &job, &speech(b"x")).is_err());
        assert!(audio_files(dir.path()).is_empty());
    }

    #[test]
    fn stored_file_name_cannot_escape_the_project() {
        let (dir, db) = project();
        let id = db.add_step("Halo.", "").unwrap();
        let row = NarrationRow {
            provider: "elevenlabs".into(),
            fingerprint: "x".into(),
            file: "../../rahasia.txt".into(),
            duration_ms: 1,
            alignment: None,
        };
        db.set_narration(id, &row).unwrap();
        assert_eq!(
            read_audio(&db, dir.path(), id).unwrap_err(),
            AppError::invalid_field("narration")
        );
    }

    #[test]
    fn paragraphs_become_steps() {
        let text = "Buka aplikasi.\r\nTunggu sampai terbuka.\r\n\r\n   \r\nKlik Berkas.\n\n\nPilih Simpan.\n";
        assert_eq!(
            split_paragraphs(text),
            [
                "Buka aplikasi. Tunggu sampai terbuka.",
                "Klik Berkas.",
                "Pilih Simpan."
            ]
        );
        assert!(split_paragraphs(" \n\n ").is_empty());

        let (_dir, db) = project();
        db.add_step("Sudah ada.", "").unwrap();
        assert_eq!(paste(&db, text).unwrap(), 3);
        let scripts: Vec<String> = db.steps().unwrap().into_iter().map(|s| s.script).collect();
        assert_eq!(scripts[0], "Sudah ada.");
        assert_eq!(scripts[3], "Pilih Simpan.");
        assert_eq!(
            paste(&db, "\n").unwrap_err(),
            AppError::missing_field("script")
        );
    }
}
