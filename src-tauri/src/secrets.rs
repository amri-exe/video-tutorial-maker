//! Kunci API, disimpan di berkas `.env` di folder data aplikasi (di luar repo).
//!
//! Berkas ini teks biasa (pilihan Amri, RANCANGAN_03 Q1b). Nilai kunci hanya
//! dibaca di sisi Rust; tampilan hanya tahu "sudah diisi" atau "belum".

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::settings::write_atomic;

const FILE_NAME: &str = ".env";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SecretId {
    Elevenlabs,
    Azure,
    Claude,
    Openai,
}

impl SecretId {
    pub const ALL: [SecretId; 4] = [
        SecretId::Elevenlabs,
        SecretId::Azure,
        SecretId::Claude,
        SecretId::Openai,
    ];

    /// Nama variabel di berkas `.env`. Sama dengan `.env.example` di repo.
    pub fn env_name(self) -> &'static str {
        match self {
            SecretId::Elevenlabs => "ELEVENLABS_API_KEY",
            SecretId::Azure => "AZURE_SPEECH_KEY",
            SecretId::Claude => "ANTHROPIC_API_KEY",
            SecretId::Openai => "OPENAI_API_KEY",
        }
    }
}

/// Penyedia mana yang kuncinya sudah disimpan. Tidak memuat nilai kunci.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct SecretStatus {
    pub elevenlabs: bool,
    pub azure: bool,
    pub claude: bool,
    pub openai: bool,
}

fn file_path(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

fn read_lines(dir: &Path) -> AppResult<Vec<String>> {
    match fs::read_to_string(file_path(dir)) {
        Ok(text) => Ok(text.lines().map(str::to_string).collect()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

/// Memecah satu baris `NAMA=nilai`. Komentar dan baris kosong diabaikan.
fn parse_line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (name, value) = line.split_once('=')?;
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|inner| inner.strip_suffix('\''))
        })
        .unwrap_or(value);
    Some((name.trim(), value))
}

fn write_lines(dir: &Path, lines: &[String]) -> AppResult<()> {
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    write_atomic(dir, FILE_NAME, &text)
}

/// Mengambil kunci API. `None` bila belum disimpan.
pub fn get(dir: &Path, id: SecretId) -> AppResult<Option<String>> {
    let lines = read_lines(dir)?;
    Ok(lines
        .iter()
        .filter_map(|line| parse_line(line))
        .find(|(name, value)| *name == id.env_name() && !value.is_empty())
        .map(|(_, value)| value.to_string()))
}

/// Mengambil kunci API, atau galat `missing_key` bila belum disimpan.
pub fn require(dir: &Path, id: SecretId) -> AppResult<String> {
    get(dir, id)?.ok_or_else(|| AppError::new(crate::error::ErrorCode::MissingKey))
}

/// Menyimpan kunci API. Baris lain di berkas dibiarkan.
pub fn set(dir: &Path, id: SecretId, value: &str) -> AppResult<()> {
    let value = value.trim();
    if value.is_empty() || value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::invalid_field("apiKey"));
    }
    let mut lines = without(read_lines(dir)?, id);
    lines.push(format!("{}={}", id.env_name(), value));
    write_lines(dir, &lines)
}

/// Menghapus kunci API. Tidak galat bila memang belum ada.
pub fn delete(dir: &Path, id: SecretId) -> AppResult<()> {
    let lines = read_lines(dir)?;
    let kept = without(lines.clone(), id);
    if kept.len() == lines.len() {
        return Ok(());
    }
    write_lines(dir, &kept)
}

fn without(lines: Vec<String>, id: SecretId) -> Vec<String> {
    lines
        .into_iter()
        .filter(|line| parse_line(line).is_none_or(|(name, _)| name != id.env_name()))
        .collect()
}

pub fn status(dir: &Path) -> AppResult<SecretStatus> {
    Ok(SecretStatus {
        elevenlabs: get(dir, SecretId::Elevenlabs)?.is_some(),
        azure: get(dir, SecretId::Azure)?.is_some(),
        claude: get(dir, SecretId::Claude)?.is_some(),
        openai: get(dir, SecretId::Openai)?.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    #[test]
    fn empty_folder_has_no_keys() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(status(dir.path()).unwrap(), SecretStatus::default());
        assert_eq!(get(dir.path(), SecretId::Claude).unwrap(), None);
        assert_eq!(
            require(dir.path(), SecretId::Claude).unwrap_err().code,
            ErrorCode::MissingKey
        );
    }

    #[test]
    fn set_get_replace_delete() {
        let dir = tempfile::tempdir().unwrap();
        set(dir.path(), SecretId::Elevenlabs, " kunci-uji-1 ").unwrap();
        set(dir.path(), SecretId::Openai, "kunci-uji-2").unwrap();
        set(dir.path(), SecretId::Elevenlabs, "kunci-uji-3").unwrap();

        assert_eq!(
            get(dir.path(), SecretId::Elevenlabs).unwrap().as_deref(),
            Some("kunci-uji-3")
        );
        let text = fs::read_to_string(file_path(dir.path())).unwrap();
        assert_eq!(text.matches("ELEVENLABS_API_KEY=").count(), 1);

        delete(dir.path(), SecretId::Elevenlabs).unwrap();
        delete(dir.path(), SecretId::Azure).unwrap();
        let now = status(dir.path()).unwrap();
        assert!(!now.elevenlabs && now.openai && !now.azure && !now.claude);
    }

    #[test]
    fn keeps_other_lines_and_reads_quotes() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            file_path(dir.path()),
            "# catatan\nLAIN=tetap\nAZURE_SPEECH_KEY=\"kunci-uji\"\nOPENAI_API_KEY=\n",
        )
        .unwrap();
        assert_eq!(
            get(dir.path(), SecretId::Azure).unwrap().as_deref(),
            Some("kunci-uji")
        );
        assert_eq!(get(dir.path(), SecretId::Openai).unwrap(), None);

        set(dir.path(), SecretId::Claude, "kunci-uji-4").unwrap();
        let text = fs::read_to_string(file_path(dir.path())).unwrap();
        assert!(text.contains("# catatan\n") && text.contains("LAIN=tetap\n"));
    }

    #[test]
    fn rejects_empty_or_multiline_values() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["", "   ", "a\nB=c", "a b"] {
            assert_eq!(
                set(dir.path(), SecretId::Claude, bad).unwrap_err().code,
                ErrorCode::InvalidField
            );
        }
    }
}
