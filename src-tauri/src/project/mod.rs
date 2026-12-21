//! Proyek video: satu folder per proyek di folder data aplikasi, berisi
//! database SQLite (`proyek.db`) dan audio narasi (`narasi/`).
//!
//! - `db`: tabel `proyek`, `langkah`, `narasi`.
//! - `narration`: sidik (hash) naskah, cache, dan penyimpanan audio.
//! - `commands`: perintah yang dipanggil tampilan.
//!
//! Bagian ekspor membaca hasilnya lewat `narration::steps_view` atau langsung
//! dari tabel `narasi` (berkas, durasi_ms, waktu_huruf).

pub mod commands;
pub mod db;
pub mod narration;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::{AppError, AppResult};

use db::Db;

const PROJECTS_DIR: &str = "proyek";
const NAME_MAX_CHARS: usize = 100;
const ID_MAX_CHARS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    /// Milidetik sejak 1 Januari 1970 (UTC).
    pub created_at: i64,
    pub step_count: u32,
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// ID proyek menjadi nama folder, jadi hanya huruf dan angka ASCII. Ini
/// mencegah ID dari tampilan menunjuk ke folder lain.
fn check_id(id: &str) -> AppResult<()> {
    let valid =
        !id.is_empty() && id.len() <= ID_MAX_CHARS && id.chars().all(|c| c.is_ascii_alphanumeric());
    if valid {
        Ok(())
    } else {
        Err(AppError::invalid_field("project"))
    }
}

/// Folder satu proyek. Galat bila ID tidak sah atau proyek belum ada.
pub fn project_dir(data_dir: &Path, id: &str) -> AppResult<PathBuf> {
    check_id(id)?;
    let dir = data_dir.join(PROJECTS_DIR).join(id);
    if dir.join(db::FILE_NAME).is_file() {
        Ok(dir)
    } else {
        Err(AppError::invalid_field("project"))
    }
}

fn summary(id: &str, db: &Db) -> AppResult<ProjectSummary> {
    let (name, created_at) = db.project()?;
    Ok(ProjectSummary {
        id: id.to_string(),
        name,
        created_at,
        step_count: db.step_count()?,
    })
}

/// Membuat proyek baru yang kosong.
pub fn create(data_dir: &Path, name: &str) -> AppResult<ProjectSummary> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::missing_field("projectName"));
    }
    if name.chars().count() > NAME_MAX_CHARS {
        return Err(AppError::invalid_field("projectName"));
    }

    let root = data_dir.join(PROJECTS_DIR);
    fs::create_dir_all(&root)?;
    let created_at = now_ms();
    let mut stamp = created_at;
    let (id, dir) = loop {
        let id = format!("p{stamp}");
        let dir = root.join(&id);
        match fs::create_dir(&dir) {
            Ok(()) => break (id, dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => stamp += 1,
            Err(error) => return Err(error.into()),
        }
    };

    let db = Db::open(&dir)?;
    db.init_project(name, created_at)?;
    summary(&id, &db)
}

/// Daftar proyek, yang terbaru di atas. Folder yang tidak bisa dibaca dilewati.
pub fn list(data_dir: &Path) -> AppResult<Vec<ProjectSummary>> {
    let entries = match fs::read_dir(data_dir.join(PROJECTS_DIR)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut projects: Vec<ProjectSummary> = entries
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name().into_string().ok()?;
            let dir = project_dir(data_dir, &id).ok()?;
            summary(&id, &Db::open(&dir).ok()?).ok()
        })
        .collect();
    projects.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    Ok(projects)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_then_list() {
        let data = tempfile::tempdir().unwrap();
        assert!(list(data.path()).unwrap().is_empty());

        let first = create(data.path(), "  Tutorial pertama ").unwrap();
        let second = create(data.path(), "Tutorial kedua").unwrap();
        assert_eq!(first.name, "Tutorial pertama");
        assert_eq!(first.step_count, 0);
        assert_ne!(first.id, second.id);

        let ids: Vec<String> = list(data.path())
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&first.id) && ids.contains(&second.id));
        assert!(project_dir(data.path(), &first.id).is_ok());
    }

    #[test]
    fn name_is_required_and_bounded() {
        let data = tempfile::tempdir().unwrap();
        assert_eq!(
            create(data.path(), "   ").unwrap_err(),
            AppError::missing_field("projectName")
        );
        assert_eq!(
            create(data.path(), &"x".repeat(NAME_MAX_CHARS + 1)).unwrap_err(),
            AppError::invalid_field("projectName")
        );
    }

    #[test]
    fn id_cannot_leave_the_projects_folder() {
        let data = tempfile::tempdir().unwrap();
        create(data.path(), "A").unwrap();
        for bad in ["", "..", "../x", "a/b", "a\\b", "p 1", "C:", "é"] {
            assert_eq!(
                project_dir(data.path(), bad).unwrap_err(),
                AppError::invalid_field("project"),
                "{bad}"
            );
        }
        // ID yang sah tapi belum ada juga ditolak.
        assert!(project_dir(data.path(), "p1").is_err());
    }
}
