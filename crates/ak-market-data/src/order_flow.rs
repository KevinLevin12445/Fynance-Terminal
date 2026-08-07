use std::collections::HashMap;
use std::sync::Arc;

use ak_common::instrument::Tick;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootprintBar {
    pub price_level: f64,
    pub bid_volume: f64,
    pub ask_volume: f64,
    pub delta: f64,
    pub trades: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderFlowSnapshot {
    pub symbol: String,
    pub timestamp: DateTime<Utc>,
    pub footprint: Vec<FootprintBar>,
    pub volume_delta: f64,
    pub cumulative_delta: f64,
    pub aggressive_buy_volume: f64,
    pub aggressive_sell_volume: f64,
    pub liquidity_heatmap: Vec<LiquidityLevel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidityLevel {
    pub price: f64,
    pub bid_depth: f64,
    pub ask_depth: f64,
    pub imbalance: f64,
}

struct TickFlowState {
    last_mid: f64,
    cumulative_delta: f64,
    footprint: HashMap<i64, FootprintBar>,
    aggressive_buy: f64,
    aggressive_sell: f64,
}

pub struct OrderFlowEngine {
    states: RwLock<HashMap<String, TickFlowState>>,
    price_bucket_size: f64,
}

impl Default for OrderFlowEngine {
    fn default() -> Self {
        Self::new(0.0001)
    }
}

impl OrderFlowEngine {
    pub fn new(price_bucket_size: f64) -> Self {
        Self {
            states: RwLock::new(HashMap::new()),
            price_bucket_size,
        }
    }

    pub async fn ingest_tick(&self, tick: &Tick, digits: u32) {
        let bid = decimal_to_f64(tick.bid);
        let ask = decimal_to_f64(tick.ask);
        let mid = (bid + ask) / 2.0;
        let vol = tick.volume.map(decimal_to_f64).unwrap_or(1.0);
        let bucket = price_bucket(&mid, digits);

        let mut states = self.states.write().await;
        let state = states
            .entry(tick.symbol.clone())
            .or_insert_with(|| TickFlowState {
                last_mid: mid,
                cumulative_delta: 0.0,
                footprint: HashMap::new(),
                aggressive_buy: 0.0,
                aggressive_sell: 0.0,
            });

        let delta_sign = if mid > state.last_mid {
            1.0
        } else if mid < state.last_mid {
            -1.0
        } else {
            0.0
        };

        let bar = state.footprint.entry(bucket).or_insert_with(|| FootprintBar {
            price_level: bucket as f64 * self.price_bucket_size,
            bid_volume: 0.0,
            ask_volume: 0.0,
            delta: 0.0,
            trades: 0,
        });

        if delta_sign >= 0.0 {
            bar.ask_volume += vol;
            state.aggressive_buy += vol;
        } else {
            bar.bid_volume += vol;
            state.aggressive_sell += vol;
        }
        bar.delta = bar.ask_volume - bar.bid_volume;
        bar.trades += 1;
        state.cumulative_delta += delta_sign * vol;
        state.last_mid = mid;
    }

    pub async fn snapshot(&self, symbol: &str) -> Option<OrderFlowSnapshot> {
        let states = self.states.read().await;
        let state = states.get(symbol)?;
        let mut footprint: Vec<FootprintBar> = state.footprint.values().cloned().collect();
        footprint.sort_by(|a, b| a.price_level.total_cmp(&b.price_level));

        let volume_delta = state.aggressive_buy - state.aggressive_sell;
        let liquidity_heatmap: Vec<LiquidityLevel> = footprint
            .iter()
            .map(|f| {
                let total = f.bid_volume + f.ask_volume;
                let imbalance = if total > 0.0 {
                    (f.ask_volume - f.bid_volume) / total
                } else {
                    0.0
                };
                LiquidityLevel {
                    price: f.price_level,
                    bid_depth: f.bid_volume,
                    ask_depth: f.ask_volume,
                    imbalance,
                }
            })
            .collect();

        Some(OrderFlowSnapshot {
            symbol: symbol.to_string(),
            timestamp: Utc::now(),
            footprint,
            volume_delta,
            cumulative_delta: state.cumulative_delta,
            aggressive_buy_volume: state.aggressive_buy,
            aggressive_sell_volume: state.aggressive_sell,
            liquidity_heatmap,
        })
    }
}

pub fn shared_order_flow_engine() -> Arc<OrderFlowEngine> {
    Arc::new(OrderFlowEngine::default())
}

fn decimal_to_f64(d: rust_decimal::Decimal) -> f64 {
    d.to_string().parse().unwrap_or(0.0)
}

fn price_bucket(mid: &f64, digits: u32) -> i64 {
    let factor = 10_f64.powi(digits as i32);
    (mid * factor).round() as i64
}
