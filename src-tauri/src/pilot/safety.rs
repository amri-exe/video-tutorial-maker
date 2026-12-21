//! Pengaman pilot: tanda henti darurat dan batas pemakaian.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;

use crate::settings::PilotSettings;

/// Tanda henti darurat. Disetel oleh F8, mouse di pojok kiri atas, atau tombol
/// Hentikan. Sekali disetel tidak bisa dicabut untuk sesi itu.
#[derive(Debug, Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Pojok kiri atas: mouse di sini berarti pengguna meminta berhenti.
pub const CORNER_PX: i32 = 2;
/// Pilot sendiri tidak pernah menaruh kursor lebih dekat dari ini ke pojok.
pub const CORNER_KEEP_OUT_PX: i32 = 6;

pub fn in_stop_corner(x: i32, y: i32) -> bool {
    x <= CORNER_PX && y <= CORNER_PX
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetExceeded {
    Tokens,
    Cost,
}

/// Batas pemakaian satu sesi. Batas token selalu berlaku. Batas biaya hanya
/// berlaku bila dua harga diisi di Pengaturan, karena aplikasi tidak tahu
/// harga model yang dipilih pengguna.
#[derive(Debug, Clone, PartialEq)]
pub struct Budget {
    token_limit: u64,
    cost_limit_usd: Option<f64>,
    prices: Option<(f64, f64)>,
    used: Usage,
}

impl Budget {
    pub fn new(token_limit: u64, cost_limit_usd: Option<f64>, prices: Option<(f64, f64)>) -> Self {
        Self {
            token_limit,
            cost_limit_usd,
            prices,
            used: Usage::default(),
        }
    }

    /// `None` bila batas token belum diisi.
    pub fn from_settings(settings: &PilotSettings) -> Option<Self> {
        let prices = settings
            .price_input_usd_per_mtok
            .zip(settings.price_output_usd_per_mtok);
        Some(Self::new(
            settings.token_limit?,
            settings.cost_limit_usd,
            prices,
        ))
    }

    pub fn used(&self) -> Usage {
        self.used
    }

    pub fn token_limit(&self) -> u64 {
        self.token_limit
    }

    /// Perkiraan biaya dalam USD. `None` bila harga belum diisi.
    pub fn cost_usd(&self) -> Option<f64> {
        let (input, output) = self.prices?;
        Some(
            (self.used.input_tokens as f64 * input + self.used.output_tokens as f64 * output)
                / 1_000_000.0,
        )
    }

    pub fn add(&mut self, usage: Usage) -> Result<(), BudgetExceeded> {
        self.used.input_tokens = self.used.input_tokens.saturating_add(usage.input_tokens);
        self.used.output_tokens = self.used.output_tokens.saturating_add(usage.output_tokens);
        self.check()
    }

    pub fn check(&self) -> Result<(), BudgetExceeded> {
        if self.used.total() >= self.token_limit {
            return Err(BudgetExceeded::Tokens);
        }
        match (self.cost_usd(), self.cost_limit_usd) {
            (Some(cost), Some(limit)) if cost >= limit => Err(BudgetExceeded::Cost),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, output: u64) -> Usage {
        Usage {
            input_tokens: input,
            output_tokens: output,
        }
    }

    #[test]
    fn stop_flag_is_shared_between_clones() {
        let flag = StopFlag::new();
        let copy = flag.clone();
        assert!(!copy.is_stopped());
        flag.stop();
        assert!(copy.is_stopped());
    }

    #[test]
    fn token_limit_always_applies() {
        let mut budget = Budget::new(1_000, None, None);
        assert_eq!(budget.add(usage(400, 100)), Ok(()));
        assert_eq!(budget.cost_usd(), None);
        assert_eq!(budget.add(usage(400, 100)), Err(BudgetExceeded::Tokens));
        assert_eq!(budget.used().total(), 1_000);
    }

    #[test]
    fn cost_limit_needs_prices() {
        // Tanpa harga, batas biaya tidak bisa dihitung, jadi hanya token yang dijaga.
        let mut budget = Budget::new(10_000_000, Some(0.01), None);
        assert_eq!(budget.add(usage(1_000_000, 0)), Ok(()));

        let mut budget = Budget::new(10_000_000, Some(1.0), Some((4.0, 20.0)));
        assert_eq!(budget.add(usage(100_000, 10_000)), Ok(()));
        assert!((budget.cost_usd().unwrap() - 0.6).abs() < 1e-9);
        assert_eq!(budget.add(usage(100_000, 0)), Err(BudgetExceeded::Cost));
    }

    #[test]
    fn corner_is_small() {
        assert!(in_stop_corner(0, 0));
        assert!(in_stop_corner(2, 2));
        assert!(!in_stop_corner(3, 0));
        assert!(!in_stop_corner(0, 300));
    }
}
