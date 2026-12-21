//! Catatan waktu satu sesi pilot. Bagian ekspor memakainya untuk memotong
//! jeda "berpikir" dan memburamkan saat pengguna mengisi data rahasia.
//!
//! Semua waktu dalam milidetik sejak perekaman dimulai.

use serde::Serialize;

use super::safety::Usage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlurSpan {
    pub start_ms: u64,
    pub end_ms: u64,
    /// Kotak `[x0, y0, x1, y1]` dalam piksel layar. `None` = seluruh layar.
    pub area: Option<[i32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Done,
    Skipped,
    Failed,
    /// Sesi dihentikan saat langkah ini sedang dikerjakan.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepReport {
    pub number: usize,
    pub title: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub status: StepStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RunOutcome {
    Finished,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub outcome: RunOutcome,
    pub steps: Vec<StepReport>,
    /// Bagian video yang dibuang: AI berpikir, atau pilot menunggu keputusan.
    pub cuts: Vec<Span>,
    /// Bagian video yang diburamkan: pengguna mengisi data rahasia.
    pub blurs: Vec<BlurSpan>,
    pub usage: Usage,
    pub cost_usd: Option<f64>,
}

/// Menggabungkan rentang yang bersinggungan atau tumpang tindih.
pub fn merge_spans(mut spans: Vec<Span>) -> Vec<Span> {
    spans.retain(|span| span.end_ms > span.start_ms);
    spans.sort_by_key(|span| span.start_ms);
    let mut merged: Vec<Span> = Vec::new();
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start_ms <= last.end_ms => {
                last.end_ms = last.end_ms.max(span.end_ms)
            }
            _ => merged.push(span),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_touching_and_overlapping_spans() {
        let span = |start_ms, end_ms| Span { start_ms, end_ms };
        assert_eq!(
            merge_spans(vec![
                span(500, 900),
                span(0, 100),
                span(100, 250),
                span(800, 1000),
                span(40, 40)
            ]),
            vec![span(0, 250), span(500, 1000)]
        );
        assert!(merge_spans(vec![]).is_empty());
    }
}
