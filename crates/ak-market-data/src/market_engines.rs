use std::sync::Arc;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::tick_engine::TickEngine;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VwapSlice {
    pub slice_index: u32,
    pub target_volume: f64,
    pub price: f64,
    pub cumulative_vwap: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VwapSchedule {
    pub symbol: String,
    pub total_volume: f64,
    pub slices: Vec<VwapSlice>,
    pub expected_vwap: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwapSlice {
    pub slice_index: u32,
    pub quantity: f64,
    pub execute_at_offset_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwapSchedule {
    pub symbol: String,
    pub total_quantity: f64,
    pub slices: Vec<TwapSlice>,
    pub duration_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlippageEstimate {
    pub symbol: String,
    pub order_size: f64,
    pub expected_slippage_bps: f64,
    pub market_impact_bps: f64,
    pub spread_cost_bps: f64,
    pub total_cost_bps: f64,
}

pub struct VwapEngine;

impl VwapEngine {
    pub fn build_schedule(
        symbol: &str,
        total_volume: f64,
        volume_profile: &[f64],
        prices: &[f64],
    ) -> VwapSchedule {
        let n = volume_profile.len().min(prices.len()).max(1);
        let profile_sum: f64 = volume_profile.iter().take(n).sum();
        let mut cumulative_vol = 0.0;
        let mut cumulative_pv = 0.0;
        let mut slices = Vec::new();

        for i in 0..n {
            let weight = if profile_sum > 0.0 {
                volume_profile[i] / profile_sum
            } else {
                1.0 / n as f64
            };
            let target_vol = total_volume * weight;
            let price = prices[i];
            cumulative_vol += target_vol;
            cumulative_pv += target_vol * price;
            let vwap = if cumulative_vol > 0.0 {
                cumulative_pv / cumulative_vol
            } else {
                price
            };
            slices.push(VwapSlice {
                slice_index: i as u32,
                target_volume: target_vol,
                price,
                cumulative_vwap: vwap,
            });
        }

        let expected_vwap = if cumulative_vol > 0.0 {
            cumulative_pv / cumulative_vol
        } else {
            0.0
        };

        VwapSchedule {
            symbol: symbol.into(),
            total_volume,
            slices,
            expected_vwap,
        }
    }
}

pub struct TwapEngine;

impl TwapEngine {
    pub fn build_schedule(
        symbol: &str,
        total_quantity: f64,
        duration_secs: u64,
        num_slices: u32,
    ) -> TwapSchedule {
        let n = num_slices.max(1);
        let qty_per_slice = total_quantity / n as f64;
        let interval = duration_secs / n as u64;

        let slices: Vec<TwapSlice> = (0..n)
            .map(|i| TwapSlice {
                slice_index: i,
                quantity: qty_per_slice,
                execute_at_offset_secs: i as u64 * interval,
            })
            .collect();

        TwapSchedule {
            symbol: symbol.into(),
            total_quantity,
            slices,
            duration_secs,
        }
    }
}

pub struct SlippageEngine {
    pub base_slippage_bps: f64,
    pub impact_coefficient: f64,
}

impl Default for SlippageEngine {
    fn default() -> Self {
        Self {
            base_slippage_bps: 0.5,
            impact_coefficient: 0.1,
        }
    }
}

impl SlippageEngine {
    pub fn estimate(
        &self,
        symbol: &str,
        order_size: f64,
        avg_daily_volume: f64,
        spread_bps: f64,
        book_imbalance: f64,
    ) -> SlippageEstimate {
        let participation = if avg_daily_volume > 0.0 {
            order_size / avg_daily_volume
        } else {
            0.01
        };
        let market_impact = self.impact_coefficient * participation.sqrt() * 10_000.0;
        let spread_cost = spread_bps / 2.0;
        let imbalance_penalty = book_imbalance.abs() * 2.0;
        let total = self.base_slippage_bps + market_impact + spread_cost + imbalance_penalty;

        SlippageEstimate {
            symbol: symbol.into(),
            order_size,
            expected_slippage_bps: self.base_slippage_bps,
            market_impact_bps: market_impact,
            spread_cost_bps: spread_cost,
            total_cost_bps: total,
        }
    }
}

pub struct RealTimeMarketEngine {
    pub tick_engine: Arc<TickEngine>,
    pub slippage: SlippageEngine,
}

impl RealTimeMarketEngine {
    pub fn new(tick_engine: Arc<TickEngine>) -> Self {
        Self {
            tick_engine,
            slippage: SlippageEngine::default(),
        }
    }

    pub fn vwap_from_ticks(&self, symbol: &str, total_volume: f64, slices: u32) -> Option<VwapSchedule> {
        let tick = self.tick_engine.get(symbol)?;
        let price = decimal_to_f64(tick.last.unwrap_or(tick.ask));
        let profile: Vec<f64> = (0..slices).map(|i| 1.0 + (i as f64 * 0.1).sin().abs()).collect();
        let prices: Vec<f64> = (0..slices).map(|i| price * (1.0 + i as f64 * 0.0001)).collect();
        Some(VwapEngine::build_schedule(symbol, total_volume, &profile, &prices))
    }

    pub fn twap_schedule(
        &self,
        symbol: &str,
        total_quantity: f64,
        duration_secs: u64,
        num_slices: u32,
    ) -> TwapSchedule {
        TwapEngine::build_schedule(symbol, total_quantity, duration_secs, num_slices)
    }

    pub fn slippage_for_symbol(&self, symbol: &str, order_size: f64) -> SlippageEstimate {
        let spread_bps = self
            .tick_engine
            .stats(symbol)
            .map(|s| s.spread_bps)
            .unwrap_or(1.0);
        self.slippage
            .estimate(symbol, order_size, 1_000_000.0, spread_bps, 0.0)
    }
}

fn decimal_to_f64(d: Decimal) -> f64 {
    d.to_string().parse().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_twap_schedule() {
        let schedule = TwapEngine::build_schedule("EURUSD", 100.0, 3600, 12);
        assert_eq!(schedule.slices.len(), 12);
        assert_eq!(schedule.duration_secs, 3600);
    }

    #[test]
    fn estimates_slippage() {
        let engine = SlippageEngine::default();
        let est = engine.estimate("XAUUSD", 10.0, 500_000.0, 2.0, 0.1);
        assert!(est.total_cost_bps > 0.0);
    }
}
