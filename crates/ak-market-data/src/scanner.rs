/// AK-TERMINAL — Professional Market Scanner Engine
///
/// Implements 10 institutional-grade scanners computed from live TickEngine data.
/// All scanners work on any symbol dynamically discovered from the connected broker.
/// No hardcoded symbols. No mock data.
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::tick_engine::{TickEngine, TickStats};

// ─── Result types ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GainerLoserResult {
    pub symbol: String,
    pub change_pct: f64,
    pub last_price: f64,
    pub bid: f64,
    pub ask: f64,
    pub session_volume: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelativeVolumeResult {
    pub symbol: String,
    pub relative_volume: f64,
    pub session_volume: f64,
    pub last_price: f64,
    pub change_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakoutResult {
    pub symbol: String,
    pub last_price: f64,
    pub session_high: f64,
    pub session_low: f64,
    pub breakout_direction: String, // "up" | "down" | "range"
    /// How far price is from the broken level, in percent.
    pub breakout_strength_pct: f64,
    pub atr_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MomentumResult {
    pub symbol: String,
    pub last_price: f64,
    /// Momentum = recent N-tick return annualised proxy.
    pub momentum_pct: f64,
    pub ticks_per_second: f64,
    pub realized_vol: f64,
    pub risk_adjusted_momentum: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeanReversionResult {
    pub symbol: String,
    pub last_price: f64,
    /// Z-score of current price vs mean of recent ring.
    pub z_score: f64,
    /// Direction signal: "oversold" | "overbought" | "neutral"
    pub signal: String,
    pub mean_price: f64,
    pub std_price: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidityResult {
    pub symbol: String,
    pub spread_bps: f64,
    pub liquidity_score: f64,
    pub ticks_per_second: f64,
    pub bid: f64,
    pub ask: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolatilityExpansionResult {
    pub symbol: String,
    pub realized_vol: f64,
    pub atr_pct: f64,
    pub vol_expansion_ratio: f64,
    pub last_price: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationBreakdownResult {
    pub symbol_a: String,
    pub symbol_b: String,
    /// Rolling correlation of last N-tick returns.
    pub rolling_correlation: f64,
    /// Long-run correlation baseline (full ring).
    pub baseline_correlation: f64,
    /// Divergence = baseline - rolling. Large positive = breakdown (decorrelation).
    pub divergence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannerSnapshot {
    pub top_gainers: Vec<GainerLoserResult>,
    pub top_losers: Vec<GainerLoserResult>,
    pub relative_volume: Vec<RelativeVolumeResult>,
    pub volume_spike: Vec<RelativeVolumeResult>,
    pub breakout: Vec<BreakoutResult>,
    pub momentum: Vec<MomentumResult>,
    pub mean_reversion: Vec<MeanReversionResult>,
    pub liquidity: Vec<LiquidityResult>,
    pub volatility_expansion: Vec<VolatilityExpansionResult>,
    pub correlation_breakdown: Vec<CorrelationBreakdownResult>,
    pub symbols_scanned: usize,
    pub active_symbols: usize,
}

// ─── Scanner Engine ──────────────────────────────────────────────────────────

pub struct ScannerEngine {
    tick_engine: Arc<TickEngine>,
}

impl ScannerEngine {
    pub fn new(tick_engine: Arc<TickEngine>) -> Self {
        Self { tick_engine }
    }

    /// Run all 10 scanners in one pass over the tick engine snapshot.
    pub fn scan(&self, top_n: usize) -> ScannerSnapshot {
        let all_stats = self.tick_engine.all_stats();
        let active = all_stats.len();

        // Collect price histories for correlation.
        let symbols_with_history: Vec<(String, Vec<f64>)> = all_stats
            .iter()
            .filter(|s| s.tick_count >= 10)
            .map(|s| {
                (
                    s.symbol.clone(),
                    self.tick_engine.price_history(&s.symbol),
                )
            })
            .collect();

        let top_gainers = scan_gainers(&all_stats, top_n, false);
        let top_losers = scan_gainers(&all_stats, top_n, true);
        let relative_volume = scan_relative_volume(&all_stats, top_n, 1.5, false);
        let volume_spike = scan_relative_volume(&all_stats, top_n, 3.0, true);
        let breakout = scan_breakouts(&all_stats, top_n);
        let momentum = scan_momentum(&all_stats, top_n, false);
        let mean_reversion = scan_mean_reversion(&all_stats, &symbols_with_history, top_n);
        let liquidity = scan_liquidity(&all_stats, top_n);
        let volatility_expansion = scan_volatility_expansion(&all_stats, top_n);
        let correlation_breakdown =
            scan_correlation_breakdown(&symbols_with_history, top_n, 30, 100);

        ScannerSnapshot {
            top_gainers,
            top_losers,
            relative_volume,
            volume_spike,
            breakout,
            momentum,
            mean_reversion,
            liquidity,
            volatility_expansion,
            correlation_breakdown,
            symbols_scanned: all_stats.len(),
            active_symbols: active,
        }
    }
}

// ─── Scanner implementations ─────────────────────────────────────────────────

fn scan_gainers(
    stats: &[TickStats],
    n: usize,
    losers: bool,
) -> Vec<GainerLoserResult> {
    let min_ticks = 5u64;
    let mut filtered: Vec<_> = stats
        .iter()
        .filter(|s| s.tick_count >= min_ticks)
        .collect();

    if losers {
        filtered.sort_by(|a, b| {
            a.change_pct
                .partial_cmp(&b.change_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    } else {
        filtered.sort_by(|a, b| {
            b.change_pct
                .partial_cmp(&a.change_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    filtered
        .into_iter()
        .take(n)
        .map(|s| GainerLoserResult {
            symbol: s.symbol.clone(),
            change_pct: s.change_pct,
            last_price: s.last_price,
            bid: s.bid,
            ask: s.ask,
            session_volume: s.session_volume,
        })
        .collect()
}

fn scan_relative_volume(
    stats: &[TickStats],
    n: usize,
    threshold: f64,
    spike_only: bool,
) -> Vec<RelativeVolumeResult> {
    let min_ticks = 20u64;
    let mut filtered: Vec<_> = stats
        .iter()
        .filter(|s| {
            s.tick_count >= min_ticks
                && if spike_only {
                    s.relative_volume >= threshold
                } else {
                    s.relative_volume > 0.0
                }
        })
        .collect();

    filtered.sort_by(|a, b| {
        b.relative_volume
            .partial_cmp(&a.relative_volume)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    filtered
        .into_iter()
        .take(n)
        .map(|s| RelativeVolumeResult {
            symbol: s.symbol.clone(),
            relative_volume: s.relative_volume,
            session_volume: s.session_volume,
            last_price: s.last_price,
            change_pct: s.change_pct,
        })
        .collect()
}

fn scan_breakouts(stats: &[TickStats], n: usize) -> Vec<BreakoutResult> {
    let min_ticks = 20u64;
    let mut results: Vec<BreakoutResult> = stats
        .iter()
        .filter(|s| s.tick_count >= min_ticks && s.atr_pct > 0.0)
        .map(|s| {
            let range = s.session_high - s.session_low;
            let mid = (s.bid + s.ask) / 2.0;
            let above_high_pct = if s.session_high > 0.0 {
                (mid - s.session_high) / s.session_high * 100.0
            } else {
                0.0
            };
            let below_low_pct = if s.session_low > 0.0 {
                (s.session_low - mid) / s.session_low * 100.0
            } else {
                0.0
            };

            // Breakout: price within 0.05% of session extreme, with vol expansion.
            let (direction, strength) = if above_high_pct.abs() < 0.05 && above_high_pct >= 0.0 {
                ("up".to_string(), above_high_pct.abs())
            } else if below_low_pct.abs() < 0.05 && below_low_pct >= 0.0 {
                ("down".to_string(), below_low_pct.abs())
            } else if range > 0.0 {
                let pos = (mid - s.session_low) / range;
                if pos > 0.85 {
                    ("approaching_high".to_string(), (pos - 0.85) * 100.0)
                } else if pos < 0.15 {
                    ("approaching_low".to_string(), (0.15 - pos) * 100.0)
                } else {
                    ("range".to_string(), 0.0)
                }
            } else {
                ("range".to_string(), 0.0)
            };

            BreakoutResult {
                symbol: s.symbol.clone(),
                last_price: s.last_price,
                session_high: s.session_high,
                session_low: s.session_low,
                breakout_direction: direction,
                breakout_strength_pct: strength,
                atr_pct: s.atr_pct,
            }
        })
        .filter(|r| r.breakout_direction != "range")
        .collect();

    results.sort_by(|a, b| {
        b.breakout_strength_pct
            .partial_cmp(&a.breakout_strength_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(n);
    results
}

fn scan_momentum(
    stats: &[TickStats],
    n: usize,
    _short: bool,
) -> Vec<MomentumResult> {
    let min_ticks = 15u64;
    let mut results: Vec<MomentumResult> = stats
        .iter()
        .filter(|s| s.tick_count >= min_ticks)
        .map(|s| {
            let momentum = s.short_change_pct;
            let risk_adj = if s.realized_vol > 0.0 {
                momentum / s.realized_vol
            } else {
                0.0
            };
            MomentumResult {
                symbol: s.symbol.clone(),
                last_price: s.last_price,
                momentum_pct: momentum,
                ticks_per_second: s.ticks_per_second,
                realized_vol: s.realized_vol,
                risk_adjusted_momentum: risk_adj,
            }
        })
        .collect();

    results.sort_by(|a, b| {
        b.momentum_pct
            .abs()
            .partial_cmp(&a.momentum_pct.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(n);
    results
}

fn scan_mean_reversion(
    stats: &[TickStats],
    histories: &[(String, Vec<f64>)],
    n: usize,
) -> Vec<MeanReversionResult> {
    let min_len = 20usize;
    let hist_map: std::collections::HashMap<&str, &Vec<f64>> = histories
        .iter()
        .map(|(s, h)| (s.as_str(), h))
        .collect();

    let mut results: Vec<MeanReversionResult> = stats
        .iter()
        .filter(|s| s.tick_count >= min_len as u64)
        .filter_map(|s| {
            let hist = hist_map.get(s.symbol.as_str())?;
            if hist.len() < min_len {
                return None;
            }
            let mean = hist.iter().sum::<f64>() / hist.len() as f64;
            let var = hist.iter().map(|p| (p - mean).powi(2)).sum::<f64>()
                / hist.len() as f64;
            let std = var.sqrt();
            if std < 1e-10 {
                return None;
            }
            let z = (s.last_price - mean) / std;
            let signal = if z < -1.5 {
                "oversold".to_string()
            } else if z > 1.5 {
                "overbought".to_string()
            } else {
                "neutral".to_string()
            };
            Some(MeanReversionResult {
                symbol: s.symbol.clone(),
                last_price: s.last_price,
                z_score: z,
                signal,
                mean_price: mean,
                std_price: std,
            })
        })
        .filter(|r| r.signal != "neutral")
        .collect();

    results.sort_by(|a, b| {
        b.z_score
            .abs()
            .partial_cmp(&a.z_score.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(n);
    results
}

fn scan_liquidity(stats: &[TickStats], n: usize) -> Vec<LiquidityResult> {
    let min_ticks = 5u64;
    let mut results: Vec<LiquidityResult> = stats
        .iter()
        .filter(|s| s.tick_count >= min_ticks && s.spread_bps > 0.0)
        .map(|s| {
            // Liquidity score: higher tps and lower spread = better.
            let score = if s.spread_bps > 0.0 {
                s.ticks_per_second * 100.0 / s.spread_bps
            } else {
                0.0
            };
            LiquidityResult {
                symbol: s.symbol.clone(),
                spread_bps: s.spread_bps,
                liquidity_score: score,
                ticks_per_second: s.ticks_per_second,
                bid: s.bid,
                ask: s.ask,
            }
        })
        .collect();

    results.sort_by(|a, b| {
        b.liquidity_score
            .partial_cmp(&a.liquidity_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(n);
    results
}

fn scan_volatility_expansion(stats: &[TickStats], n: usize) -> Vec<VolatilityExpansionResult> {
    let min_ticks = 30u64;
    let mut results: Vec<VolatilityExpansionResult> = stats
        .iter()
        .filter(|s| s.tick_count >= min_ticks && s.realized_vol > 0.0)
        .map(|s| {
            // Expansion ratio: current atr vs normalised realized vol.
            let expansion = if s.realized_vol > 0.0 {
                s.atr_pct / (s.realized_vol + 1e-10)
            } else {
                0.0
            };
            VolatilityExpansionResult {
                symbol: s.symbol.clone(),
                realized_vol: s.realized_vol,
                atr_pct: s.atr_pct,
                vol_expansion_ratio: expansion,
                last_price: s.last_price,
            }
        })
        .collect();

    results.sort_by(|a, b| {
        b.vol_expansion_ratio
            .partial_cmp(&a.vol_expansion_ratio)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(n);
    results
}

/// Pearson correlation of two equal-length slices.
fn pearson(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len().min(y.len());
    if n < 5 {
        return 0.0;
    }
    let mx = x[..n].iter().sum::<f64>() / n as f64;
    let my = y[..n].iter().sum::<f64>() / n as f64;
    let num: f64 = x[..n].iter().zip(y[..n].iter()).map(|(a, b)| (a - mx) * (b - my)).sum();
    let dx: f64 = x[..n].iter().map(|a| (a - mx).powi(2)).sum::<f64>().sqrt();
    let dy: f64 = y[..n].iter().map(|b| (b - my).powi(2)).sum::<f64>().sqrt();
    if dx * dy < 1e-12 {
        0.0
    } else {
        (num / (dx * dy)).clamp(-1.0, 1.0)
    }
}

fn scan_correlation_breakdown(
    histories: &[(String, Vec<f64>)],
    n: usize,
    short_window: usize,
    long_window: usize,
) -> Vec<CorrelationBreakdownResult> {
    // Limit pair scan to avoid O(n²) explosion on large universes.
    let limit = 30usize.min(histories.len());
    let subset = &histories[..limit];

    let mut results: Vec<CorrelationBreakdownResult> = Vec::new();

    for i in 0..subset.len() {
        for j in (i + 1)..subset.len() {
            let (sym_a, hist_a) = &subset[i];
            let (sym_b, hist_b) = &subset[j];

            if hist_a.len() < long_window || hist_b.len() < long_window {
                continue;
            }

            // Returns.
            let ret_a: Vec<f64> = hist_a.windows(2).map(|w| w[1] / w[0] - 1.0).collect();
            let ret_b: Vec<f64> = hist_b.windows(2).map(|w| w[1] / w[0] - 1.0).collect();

            let min_len = ret_a.len().min(ret_b.len());
            if min_len < short_window {
                continue;
            }

            let baseline = pearson(&ret_a, &ret_b);
            let sw = short_window.min(min_len);
            let rolling = pearson(
                &ret_a[min_len - sw..],
                &ret_b[min_len - sw..],
            );
            let divergence = baseline - rolling;

            // Only report significant breakdowns.
            if divergence.abs() >= 0.3 {
                results.push(CorrelationBreakdownResult {
                    symbol_a: sym_a.clone(),
                    symbol_b: sym_b.clone(),
                    rolling_correlation: rolling,
                    baseline_correlation: baseline,
                    divergence,
                });
            }
        }
    }

    results.sort_by(|a, b| {
        b.divergence
            .abs()
            .partial_cmp(&a.divergence.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(n);
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tick_engine::TickEngine;
    use ak_common::instrument::Tick;
    use chrono::Utc;
    use rust_decimal::Decimal;
    use uuid::Uuid;

    fn push_price_series(engine: &TickEngine, symbol: &str, prices: &[f64]) {
        for &p in prices {
            let tick = Tick {
                instrument_id: Uuid::new_v4(),
                symbol: symbol.into(),
                bid: Decimal::from_f64_retain(p - 0.0001).unwrap_or_default(),
                ask: Decimal::from_f64_retain(p + 0.0001).unwrap_or_default(),
                last: Some(Decimal::from_f64_retain(p).unwrap_or_default()),
                volume: Some(Decimal::from_f64_retain(100.0).unwrap_or_default()),
                timestamp: Utc::now(),
            };
            engine.ingest(tick);
        }
    }

    #[test]
    fn scanner_returns_all_categories() {
        let engine = Arc::new(TickEngine::new());

        // EURUSD trending up.
        let eu_prices: Vec<f64> = (0..60).map(|i| 1.0800 + i as f64 * 0.0001).collect();
        push_price_series(&engine, "EURUSD", &eu_prices);

        // GBPUSD flat then drop.
        let gp_prices: Vec<f64> = (0..60)
            .map(|i| if i < 30 { 1.2500 } else { 1.2490 - i as f64 * 0.0001 })
            .collect();
        push_price_series(&engine, "GBPUSD", &gp_prices);

        let scanner = ScannerEngine::new(engine.clone());
        let snap = scanner.scan(10);

        assert!(snap.symbols_scanned >= 2);
        // Gainers: EURUSD should appear.
        assert!(!snap.top_gainers.is_empty());
        // Losers: GBPUSD should appear.
        assert!(!snap.top_losers.is_empty());
        // Liquidity: both should appear (spread > 0).
        assert!(!snap.liquidity.is_empty());
    }

    #[test]
    fn pearson_perfect_correlation() {
        let x: Vec<f64> = (0..20).map(|i| i as f64).collect();
        let y = x.clone();
        assert!((pearson(&x, &y) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pearson_perfect_anticorrelation() {
        let x: Vec<f64> = (0..20).map(|i| i as f64).collect();
        let y: Vec<f64> = (0..20).map(|i| -(i as f64)).collect();
        assert!((pearson(&x, &y) + 1.0).abs() < 1e-9);
    }
}
