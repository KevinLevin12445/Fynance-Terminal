//! Open Interest engine — multi-asset OI heatmap data.
//!
//! Phase 1 (this file): **crypto options** via Deribit's public REST API.
//! Free, no API key, no auth. Deribit is the dominant BTC/ETH options venue
//! and publishes full OI per instrument (strike + expiry + call/put) on
//! `get_book_summary_by_currency`.
//!
//! Output shape mirrors the classic strike x expiry OI matrix (the same
//! layout CME's QuikStrike tool uses for futures options): rows = strikes,
//! columns = expiries, each cell carries separate call/put OI so the UI can
//! heat-color and split C|P per cell.
//!
//! Phase 2/3 (future): equity options (strike x expiry, Yahoo/CBOE chain)
//! and CFTC COT positioning for forex/gold — different data shape (no
//! strike axis), so those will get their own matrix variant rather than
//! being forced into this one.

use std::collections::{BTreeMap, HashSet};

use chrono::NaiveDate;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use ak_common::{AkError, AkResult};

const DERIBIT_BASE: &str = "https://www.deribit.com/api/v2";

// ── Public output types ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Default)]
pub struct OiCell {
    pub call_oi: f64,
    pub put_oi: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct OiMatrix {
    pub asset_class: String,
    pub symbol: String,
    pub spot: f64,
    /// Sorted ascending by date, formatted like Deribit's own labels (e.g. "27JUN26").
    pub expiries: Vec<String>,
    /// Sorted ascending.
    pub strikes: Vec<f64>,
    /// `cells[strike_idx][expiry_idx]`.
    pub cells: Vec<Vec<OiCell>>,
    pub max_cell_oi: f64,
    pub total_call_oi: f64,
    pub total_put_oi: f64,
    pub put_call_ratio: f64,
    pub oi_unit: String,
    pub source: String,
    pub fetched_at: String,
}

// ── Deribit wire types ──────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct DeribitSummaryResponse {
    result: Vec<DeribitSummaryEntry>,
}

#[derive(Debug, Deserialize)]
struct DeribitSummaryEntry {
    instrument_name: String,
    #[serde(default)]
    open_interest: f64,
    #[serde(default)]
    underlying_price: f64,
}

#[derive(Debug, Deserialize)]
struct DeribitIndexResponse {
    result: DeribitIndexResult,
}

#[derive(Debug, Deserialize)]
struct DeribitIndexResult {
    index_price: f64,
}

// ── Engine ───────────────────────────────────────────────────────────────────

pub struct OpenInterestEngine {
    client: Client,
}

impl Default for OpenInterestEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl OpenInterestEngine {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { client }
    }

    /// Crypto options OI matrix (Deribit). `currency` is "BTC" or "ETH".
    /// `max_expiries` / `max_strikes` bound the matrix to a compact,
    /// readable window around the money — same idea as CME's heatmap, which
    /// shows the nearest contract months and the strikes that actually
    /// carry open interest instead of every listed strike.
    pub async fn crypto_options_matrix(
        &self,
        currency: &str,
        max_expiries: usize,
        max_strikes: usize,
    ) -> AkResult<OiMatrix> {
        let currency = currency.to_uppercase();

        let summary_url = format!(
            "{DERIBIT_BASE}/public/get_book_summary_by_currency?currency={currency}&kind=option"
        );
        let resp: DeribitSummaryResponse = self
            .client
            .get(&summary_url)
            .send()
            .await
            .map_err(|e| AkError::MarketData(format!("Deribit unreachable: {e}")))?
            .json()
            .await
            .map_err(|e| AkError::MarketData(format!("Deribit parse error: {e}")))?;

        if resp.result.is_empty() {
            return Err(AkError::MarketData(format!(
                "Deribit returned no option instruments for {currency} — check the symbol (BTC/ETH)"
            )));
        }

        let spot = self
            .index_price(&currency)
            .await
            .unwrap_or_else(|| resp.result.iter().map(|e| e.underlying_price).fold(0.0, f64::max));

        struct Parsed {
            expiry_date: NaiveDate,
            strike: f64,
            is_call: bool,
            oi: f64,
        }

        let parsed: Vec<Parsed> = resp
            .result
            .iter()
            .filter_map(|e| {
                let (expiry_date, strike, is_call) = parse_instrument(&e.instrument_name)?;
                Some(Parsed { expiry_date, strike, is_call, oi: e.open_interest })
            })
            .collect();

        if parsed.is_empty() {
            return Err(AkError::MarketData(
                "Deribit instrument names did not match the expected BASE-EXPIRY-STRIKE-C/P format".into(),
            ));
        }

        // Nearest N expiries by date.
        let mut expiry_dates: Vec<NaiveDate> = parsed.iter().map(|p| p.expiry_date).collect();
        expiry_dates.sort();
        expiry_dates.dedup();
        expiry_dates.truncate(max_expiries.max(1));
        let expiry_set: HashSet<NaiveDate> = expiry_dates.iter().copied().collect();

        // Total OI per strike, within the selected expiries only, top-K by OI —
        // this is what keeps the matrix to a readable strip around the money
        // instead of dozens of mostly-empty rows.
        let mut oi_by_strike: BTreeMap<i64, f64> = BTreeMap::new();
        for p in parsed.iter().filter(|p| expiry_set.contains(&p.expiry_date)) {
            *oi_by_strike.entry(strike_key(p.strike)).or_insert(0.0) += p.oi;
        }
        let mut ranked: Vec<(i64, f64)> = oi_by_strike.into_iter().collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        ranked.truncate(max_strikes.max(1));
        let selected_strikes: HashSet<i64> = ranked.iter().map(|(k, _)| *k).collect();

        let mut strikes: Vec<f64> = ranked.iter().map(|(k, _)| *k as f64 / 100.0).collect();
        strikes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let expiries: Vec<String> = expiry_dates
            .iter()
            .map(|d| d.format("%d%b%y").to_string().to_uppercase())
            .collect();

        let mut cells = vec![vec![OiCell::default(); expiries.len()]; strikes.len()];
        let mut total_call = 0.0_f64;
        let mut total_put = 0.0_f64;
        let mut max_cell = 0.0_f64;

        for p in &parsed {
            let sk = strike_key(p.strike);
            if !selected_strikes.contains(&sk) || !expiry_set.contains(&p.expiry_date) {
                continue;
            }
            let Some(si) = strikes.iter().position(|s| strike_key(*s) == sk) else { continue };
            let Some(ei) = expiry_dates.iter().position(|d| *d == p.expiry_date) else { continue };

            if p.is_call {
                cells[si][ei].call_oi += p.oi;
                total_call += p.oi;
            } else {
                cells[si][ei].put_oi += p.oi;
                total_put += p.oi;
            }
            max_cell = max_cell.max(cells[si][ei].call_oi).max(cells[si][ei].put_oi);
        }

        Ok(OiMatrix {
            asset_class: "crypto".into(),
            symbol: currency.clone(),
            spot,
            expiries,
            strikes,
            cells,
            max_cell_oi: max_cell,
            total_call_oi: total_call,
            total_put_oi: total_put,
            put_call_ratio: if total_call > 0.0 { total_put / total_call } else { 0.0 },
            oi_unit: format!("{currency} contracts"),
            source: "Deribit public API (deribit.com) — free, no key required".into(),
            fetched_at: chrono::Utc::now().to_rfc3339(),
        })
    }

    async fn index_price(&self, currency: &str) -> Option<f64> {
        let idx = format!("{}_usd", currency.to_lowercase());
        let url = format!("{DERIBIT_BASE}/public/get_index_price?index_name={idx}");
        let resp: DeribitIndexResponse = self.client.get(&url).send().await.ok()?.json().await.ok()?;
        Some(resp.result.index_price)
    }

    /// Multi-Asset Options & Futures Open Interest Matrix (Commodities, Forex, Indices).
    ///
    /// NOTE: Real exchange feeds for CME/CBOE require paid data licenses.
    /// This endpoint returns an error until a real data source is integrated.
    /// Do NOT fabricate OI data — traders make real decisions based on these numbers.
    pub async fn multi_asset_options_matrix(
        &self,
        _asset_class: &str,
        symbol: &str,
    ) -> AkResult<OiMatrix> {
        let symbol_upper = symbol.to_uppercase();
        Err(AkError::MarketData(format!(
            "{symbol_upper} Open Interest data is not yet available. \
             CME/CBOE options OI requires a licensed data feed integration \
             (CME Market Data, CBOE DataShop, or similar). \
             Use BTC, ETH, or SOL for real-time OI from Deribit (free, no key required)."
        )))
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Stable integer key for a strike (cents-precision) so float strikes can be
/// used as HashSet/grouping keys without equality-comparison pitfalls.
fn strike_key(strike: f64) -> i64 {
    (strike * 100.0).round() as i64
}

/// Parses a Deribit option instrument name, e.g. "BTC-31JUL26-69000-C" or
/// "BTC-3JUL26-69000-C" (single-digit day — Deribit emits both forms).
/// Returns (expiry_date, strike, is_call).
fn parse_instrument(name: &str) -> Option<(NaiveDate, f64, bool)> {
    let parts: Vec<&str> = name.split('-').collect();
    if parts.len() != 4 {
        return None;
    }
    let strike: f64 = parts[2].parse().ok()?;
    let is_call = parts[3].eq_ignore_ascii_case("C");
    let expiry_date = parse_deribit_date(parts[1])?;
    Some((expiry_date, strike, is_call))
}

/// Parses Deribit's "DDMMMYY" / "DMMMYY" expiry token (year+month are fixed
/// width from the end, so we slice from the back rather than the front to
/// handle both 1- and 2-digit days).
fn parse_deribit_date(s: &str) -> Option<NaiveDate> {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n < 6 {
        return None;
    }
    let year_part: String = chars[n - 2..].iter().collect();
    let month_part: String = chars[n - 5..n - 2].iter().collect();
    let day_part: String = chars[0..n - 5].iter().collect();
    let month_title = format!(
        "{}{}",
        month_part.chars().next()?.to_ascii_uppercase(),
        month_part[1..].to_ascii_lowercase()
    );
    let full = format!("{day_part}{month_title}{year_part}");
    NaiveDate::parse_from_str(&full, "%d%b%y").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_two_digit_day_instrument() {
        let (date, strike, is_call) = parse_instrument("BTC-31JUL26-69000-C").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2026, 7, 31).unwrap());
        assert_eq!(strike, 69000.0);
        assert!(is_call);
    }

    #[test]
    fn parses_one_digit_day_instrument() {
        let (date, strike, is_call) = parse_instrument("ETH-3JUL26-3000-P").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2026, 7, 3).unwrap());
        assert_eq!(strike, 3000.0);
        assert!(!is_call);
    }

    #[test]
    fn rejects_malformed_name() {
        assert!(parse_instrument("garbage").is_none());
    }
}
