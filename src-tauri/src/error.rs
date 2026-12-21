//! Galat yang dikirim ke tampilan. Tampilan menerjemahkan `code` lewat i18n,
//! jadi tidak ada kalimat untuk pengguna di sini.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Isian Pengaturan belum diisi. `detail` = nama isian.
    MissingField,
    /// Isian berisi nilai yang tidak sah. `detail` = nama isian.
    InvalidField,
    /// Kunci API penyedia ini belum disimpan.
    MissingKey,
    /// Layanan menolak kunci API (HTTP 401/403).
    Unauthorized,
    /// Suara atau model tidak ditemukan di layanan (HTTP 404).
    NotFound,
    /// Kuota atau batas laju layanan terlampaui (HTTP 429).
    RateLimited,
    /// Layanan membalas status lain. `detail` = kode status.
    Http,
    /// Layanan tidak bisa dihubungi.
    Network,
    /// Gagal membaca atau menulis berkas pengaturan.
    Io,
    /// Layanan AI menolak permintaan Mode Otomatis.
    PilotRefused,
    /// Balasan layanan AI tidak bisa dipahami. `detail` = keterangan singkat.
    PilotBadReply,
    /// Mode Otomatis sedang berjalan.
    PilotBusy,
    /// Tidak ada Mode Otomatis yang berjalan atau menunggu.
    PilotIdle,
    /// Mode Otomatis hanya jalan di Windows.
    PilotUnsupported,
    /// Mouse, keyboard, atau screenshot gagal. `detail` = keterangan singkat.
    PilotDevice,
    /// Rencana tidak sah. `detail` = sebabnya (`empty`, `too_many_steps`, `too_long`).
    PilotPlan,
    /// Batas pemakaian sesi tercapai. `detail` = `tokens` atau `cost`.
    PilotBudget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppError {
    pub code: ErrorCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AppError {
    pub fn new(code: ErrorCode) -> Self {
        Self { code, detail: None }
    }

    pub fn with_detail(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: Some(detail.into()),
        }
    }

    pub fn missing_field(field: &str) -> Self {
        Self::with_detail(ErrorCode::MissingField, field)
    }

    pub fn invalid_field(field: &str) -> Self {
        Self::with_detail(ErrorCode::InvalidField, field)
    }

    /// Memetakan status HTTP yang bukan sukses ke galat aplikasi.
    /// Badan balasan sengaja tidak ikut, supaya tidak ada data layanan di log.
    pub fn from_status(status: u16) -> Self {
        match status {
            401 | 403 => Self::new(ErrorCode::Unauthorized),
            404 => Self::new(ErrorCode::NotFound),
            429 => Self::new(ErrorCode::RateLimited),
            other => Self::with_detail(ErrorCode::Http, other.to_string()),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.detail {
            Some(detail) => write!(f, "{:?} ({detail})", self.code),
            None => write!(f, "{:?}", self.code),
        }
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::with_detail(ErrorCode::Io, error.kind().to_string())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(error: reqwest::Error) -> Self {
        match error.status() {
            Some(status) => Self::from_status(status.as_u16()),
            None => Self::new(ErrorCode::Network),
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;
