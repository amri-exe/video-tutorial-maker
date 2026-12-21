//! Masukan ekspor. Bagian lain (editor, perekam, suara, Mode Otomatis) cukup
//! mengisi struktur ini; modul ekspor tidak membaca tabel database langsung.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Sisi terkecil area buram, dalam piksel klip.
pub const MIN_BLUR_SIDE: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// 1920×1080, 30 fps.
    #[default]
    P1080,
    /// 1280×720, 30 fps.
    P720,
}

impl Quality {
    pub fn width(self) -> u32 {
        match self {
            Self::P1080 => 1920,
            Self::P720 => 1280,
        }
    }

    pub fn height(self) -> u32 {
        match self {
            Self::P1080 => 1080,
            Self::P720 => 720,
        }
    }

    pub fn fps(self) -> u32 {
        30
    }
}

/// Area yang diburamkan, dalam piksel klip asli (sebelum diskala).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlurRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportStep {
    pub title: String,
    /// Klip MP4 dari perekam. Kosong = kartu judul.
    pub clip_path: Option<PathBuf>,
    /// Audio narasi dari suara AI.
    pub narration_path: Option<PathBuf>,
    /// Teks naskah. Jadi caption di bawah dan baris subtitle.
    pub caption: String,
    /// Teks judul/callout di kiri atas.
    pub on_screen_text: String,
    pub blur_regions: Vec<BlurRegion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportInput {
    /// Dipakai sebagai nama folder cache segmen.
    pub project_id: String,
    pub output_path: PathBuf,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default = "yes")]
    pub write_srt: bool,
    pub steps: Vec<ExportStep>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueCode {
    NoSteps,
    /// Langkah tidak punya klip, narasi, maupun teks.
    EmptyStep,
    ClipMissing,
    NarrationMissing,
    BlurInvalid,
    OutputInvalid,
}

/// Masalah yang ditemukan sebelum ekspor mulai. `step` dihitung dari 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub code: IssueCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
}

fn is_file(path: &Path) -> bool {
    path.is_file()
}

fn blank(path: &Option<PathBuf>) -> bool {
    path.as_ref().is_none_or(|p| p.as_os_str().is_empty())
}

impl ExportStep {
    pub fn clip(&self) -> Option<&Path> {
        self.clip_path
            .as_deref()
            .filter(|p| !p.as_os_str().is_empty())
    }

    pub fn narration(&self) -> Option<&Path> {
        self.narration_path
            .as_deref()
            .filter(|p| !p.as_os_str().is_empty())
    }
}

/// Memeriksa masukan tanpa menjalankan FFmpeg.
pub fn validate(input: &ExportInput) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut push = |code, step| issues.push(Issue { code, step });

    let is_mp4 = input
        .output_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"));
    if !is_mp4 || !input.output_path.is_absolute() {
        push(IssueCode::OutputInvalid, None);
    }
    if input.steps.is_empty() {
        push(IssueCode::NoSteps, None);
    }
    for (index, step) in input.steps.iter().enumerate() {
        let number = Some(index + 1);
        let no_text = step.caption.trim().is_empty() && step.on_screen_text.trim().is_empty();
        if blank(&step.clip_path) && blank(&step.narration_path) && no_text {
            push(IssueCode::EmptyStep, number);
        }
        if step.clip().is_some_and(|p| !is_file(p)) {
            push(IssueCode::ClipMissing, number);
        }
        if step.narration().is_some_and(|p| !is_file(p)) {
            push(IssueCode::NarrationMissing, number);
        }
        let bad_blur = step
            .blur_regions
            .iter()
            .any(|r| r.width < MIN_BLUR_SIDE || r.height < MIN_BLUR_SIDE || r.end_ms <= r.start_ms);
        if bad_blur {
            push(IssueCode::BlurInvalid, number);
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(steps: Vec<ExportStep>) -> ExportInput {
        ExportInput {
            project_id: "p".into(),
            output_path: std::env::temp_dir().join("hasil.mp4"),
            quality: Quality::P1080,
            write_srt: true,
            steps,
        }
    }

    #[test]
    fn langkah_teks_saja_sah() {
        let step = ExportStep {
            caption: "Halo".into(),
            ..Default::default()
        };
        assert!(validate(&input(vec![step])).is_empty());
    }

    #[test]
    fn menolak_tanpa_langkah_dan_keluaran_bukan_mp4() {
        let mut bad = input(vec![]);
        bad.output_path = "hasil.avi".into();
        let codes: Vec<_> = validate(&bad).into_iter().map(|i| i.code).collect();
        assert_eq!(codes, [IssueCode::OutputInvalid, IssueCode::NoSteps]);
    }

    #[test]
    fn melaporkan_nomor_langkah_yang_bermasalah() {
        let ok = ExportStep {
            caption: "Halo".into(),
            ..Default::default()
        };
        let missing = ExportStep {
            clip_path: Some("/tidak/ada.mp4".into()),
            narration_path: Some("/tidak/ada.mp3".into()),
            blur_regions: vec![BlurRegion {
                x: 0,
                y: 0,
                width: 4,
                height: 100,
                start_ms: 0,
                end_ms: 10,
            }],
            ..Default::default()
        };
        let issues = validate(&input(vec![ok, ExportStep::default(), missing]));
        let got: Vec<_> = issues.iter().map(|i| (i.code, i.step)).collect();
        assert_eq!(
            got,
            [
                (IssueCode::EmptyStep, Some(2)),
                (IssueCode::ClipMissing, Some(3)),
                (IssueCode::NarrationMissing, Some(3)),
                (IssueCode::BlurInvalid, Some(3)),
            ]
        );
    }

    #[test]
    fn membaca_json_camel_case_dengan_nilai_bawaan() {
        let json = r#"{"projectId":"p","outputPath":"/x/a.mp4","steps":[{"title":"A","clipPath":"/x/a.mp4"}]}"#;
        let parsed: ExportInput = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.quality, Quality::P1080);
        assert!(parsed.write_srt);
        assert_eq!(parsed.steps[0].clip(), Some(Path::new("/x/a.mp4")));
    }
}
