//! Teks video: caption dipecah jadi baris subtitle, lalu ditulis sebagai ASS
//! (subtitle bergaya, dibakar ke video oleh FFmpeg) dan SRT (berkas terpisah).
//! Dua-duanya memakai waktu yang sama.

use std::fmt::Write as _;

use super::input::Quality;

/// Panjang satu baris subtitle yang nyaman dibaca.
pub const LINE_CHARS: usize = 42;
/// Satu tampilan subtitle paling banyak dua baris.
const CUE_CHARS: usize = LINE_CHARS * 2;
/// Nama keluarga font yang ditanam (lihat `assets/fonts`).
pub const FONT_NAME: &str = "Inter SemiBold";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Membungkus kata-kata jadi potongan paling panjang `max` huruf.
fn wrap(text: &str, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let length = current.chars().count() + word.chars().count();
        if !current.is_empty() && length + 1 > max {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Memecah caption satu langkah jadi beberapa tampilan subtitle sepanjang
/// `duration_ms`. Lama tiap tampilan sebanding dengan jumlah hurufnya.
pub fn cues(caption: &str, duration_ms: u64) -> Vec<Cue> {
    let chunks = wrap(caption, CUE_CHARS);
    let total: u64 = chunks.iter().map(|c| c.chars().count() as u64).sum();
    if total == 0 || duration_ms == 0 {
        return Vec::new();
    }
    let mut done = 0u64;
    chunks
        .into_iter()
        .map(|text| {
            let start_ms = duration_ms * done / total;
            done += text.chars().count() as u64;
            let end_ms = duration_ms * done / total;
            Cue {
                start_ms,
                end_ms,
                text,
            }
        })
        .collect()
}

/// Menggeser waktu, untuk menyusun subtitle seluruh video.
pub fn shift(cues: &[Cue], offset_ms: u64) -> Vec<Cue> {
    cues.iter()
        .map(|cue| Cue {
            start_ms: cue.start_ms + offset_ms,
            end_ms: cue.end_ms + offset_ms,
            text: cue.text.clone(),
        })
        .collect()
}

fn srt_time(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

pub fn srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (index, cue) in cues.iter().enumerate() {
        let _ = write!(
            out,
            "{}\r\n{} --> {}\r\n{}\r\n\r\n",
            index + 1,
            srt_time(cue.start_ms),
            srt_time(cue.end_ms),
            wrap(&cue.text, LINE_CHARS).join("\r\n")
        );
    }
    out
}

fn ass_time(ms: u64) -> String {
    let cs = ms / 10;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

/// Menjaga teks pengguna tidak terbaca sebagai perintah ASS. Kurung kurawal
/// di-escape, dan garis miring terbalik diberi penyambung tak terlihat
/// (U+2060) supaya `C:\New` tidak dibaca sebagai baris baru.
fn ass_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.trim().chars() {
        match ch {
            '\\' => out.push_str("\\\u{2060}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\r' => {}
            '\n' => out.push_str("\\N"),
            other => out.push(other),
        }
    }
    out
}

/// Teks yang dibakar ke satu segmen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Overlay {
    /// Teks di kiri atas, selama segmen.
    pub title: String,
    /// Teks besar di tengah (kartu judul, saat langkah tidak punya klip).
    pub card: String,
    pub cues: Vec<Cue>,
}

impl Overlay {
    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty() && self.card.trim().is_empty() && self.cues.is_empty()
    }
}

/// Berkas ASS untuk satu segmen. Ukuran huruf mengikuti tinggi video.
pub fn ass(quality: Quality, duration_ms: u64, overlay: &Overlay) -> String {
    let (w, h) = (quality.width(), quality.height());
    let size = |ratio: f64| (f64::from(h) * ratio).round() as u32;
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Caption,{FONT_NAME},{},&H00FFFFFF,&H00FFFFFF,&H50000000,&H50000000,0,0,0,0,100,100,0,0,3,{},0,2,{},{},{},1\n\
         Style: Title,{FONT_NAME},{},&H00FFFFFF,&H00FFFFFF,&H00B45A1E,&H00B45A1E,0,0,0,0,100,100,0,0,3,{},0,7,{},{},{},1\n\
         Style: Card,{FONT_NAME},{},&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,{},{},0,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        size(0.043),
        size(0.013),
        size(0.11),
        size(0.11),
        size(0.06),
        size(0.05),
        size(0.015),
        size(0.06),
        size(0.06),
        size(0.052),
        size(0.075),
        size(0.12),
        size(0.12),
    );
    let mut line = |start: u64, end: u64, style: &str, text: &str| {
        let _ = writeln!(
            out,
            "Dialogue: 0,{},{},{style},,0,0,0,,{}",
            ass_time(start),
            ass_time(end),
            ass_escape(text)
        );
    };
    if !overlay.card.trim().is_empty() {
        line(0, duration_ms, "Card", &overlay.card);
    }
    if !overlay.title.trim().is_empty() {
        line(0, duration_ms, "Title", &overlay.title);
    }
    for cue in &overlay.cues {
        line(cue.start_ms, cue.end_ms, "Caption", &cue.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_pendek_jadi_satu_tampilan_penuh() {
        let got = cues("Klik tombol Simpan.", 4000);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].start_ms, got[0].end_ms), (0, 4000));
    }

    #[test]
    fn caption_panjang_dipecah_berurutan_tanpa_celah() {
        let text = "kata ".repeat(60);
        let got = cues(&text, 30_000);
        assert!(got.len() > 1);
        assert_eq!(got[0].start_ms, 0);
        assert_eq!(got.last().unwrap().end_ms, 30_000);
        for pair in got.windows(2) {
            assert_eq!(pair[0].end_ms, pair[1].start_ms);
        }
        assert!(got.iter().all(|c| c.text.chars().count() <= CUE_CHARS));
    }

    #[test]
    fn caption_kosong_tidak_menghasilkan_subtitle() {
        assert!(cues("   ", 5000).is_empty());
    }

    #[test]
    fn srt_bernomor_dan_baris_dibungkus() {
        let all = [
            Cue {
                start_ms: 0,
                end_ms: 1500,
                text: "Halo".into(),
            },
            Cue {
                start_ms: 3_723_004,
                end_ms: 3_725_000,
                text: "Buka menu Pengaturan lalu pilih tab Suara AI di sebelah kiri".into(),
            },
        ];
        let text = srt(&all);
        assert!(text.starts_with("1\r\n00:00:00,000 --> 00:00:01,500\r\nHalo\r\n\r\n2\r\n"));
        assert!(text.contains("01:02:03,004 --> 01:02:05,000\r\n"));
        assert!(text.contains("Buka menu Pengaturan lalu pilih tab Suara\r\nAI di sebelah kiri"));
    }

    #[test]
    fn ass_meng_escape_teks_pengguna() {
        let overlay = Overlay {
            title: "C:\\New {x}\nbaris".into(),
            ..Default::default()
        };
        let text = ass(Quality::P720, 2500, &overlay);
        assert!(text.contains("PlayResY: 720"));
        assert!(text.contains(
            "Dialogue: 0,0:00:00.00,0:00:02.50,Title,,0,0,0,,C:\\\u{2060}New \\{x\\}\\Nbaris"
        ));
    }

    #[test]
    fn geser_menambah_waktu() {
        let moved = shift(&cues("Halo", 1000), 5000);
        assert_eq!((moved[0].start_ms, moved[0].end_ms), (5000, 6000));
    }
}
