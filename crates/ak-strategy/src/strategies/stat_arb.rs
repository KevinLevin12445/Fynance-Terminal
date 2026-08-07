use async_trait::async_trait;
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};
use ak_common::time::now;

use crate::framework::{Signal, SignalDirection, Strategy, StrategyContext};

pub struct StatArbStrategy {
    id: Uuid,
    spread_history: Vec<f64>,
    lookback: usize,
    entry_z: f64,
    exit_z: f64,
}

impl StatArbStrategy {
    pub fn new(lookback: usize, entry_z: f64, exit_z: f64) -> Self {
        Self {
            id: Uuid::new_v4(),
            spread_history: Vec::new(),
            lookback,
            entry_z,
            exit_z,
        }
    }

    pub fn update_spread(&mut self, price_a: f64, price_b: f64) {
        let spread = price_a.ln() - price_b.ln();
        self.spread_history.push(spread);
        if self.spread_history.len() > self.lookback * 2 {
            self.spread_history.remove(0);
        }
    }
}

#[async_trait]
impl Strategy for StatArbStrategy {
    fn id(&self) -> Uuid {
        self.id
    }

    fn name(&self) -> &str {
        "Pairs Statistical Arbitrage"
    }

    fn supported_asset_classes(&self) -> Vec<AssetClass> {
        vec![AssetClass::Forex, AssetClass::Equity, AssetClass::Index]
    }

    async fn on_tick(&mut self, _tick: &Tick, _ctx: &StrategyContext) -> Option<Signal> {
        None
    }

    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal> {
        let price: f64 = bar.close.to_string().parse().unwrap_or(0.0);
        self.spread_history.push(price.ln());
        self.evaluate(ctx)
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "lookback": self.lookback,
            "entry_z": self.entry_z,
            "exit_z": self.exit_z
        })
    }
}

impl StatArbStrategy {
    fn evaluate(&self, ctx: &StrategyContext) -> Option<Signal> {
        if self.spread_history.len() < self.lookback {
            return None;
        }

        let slice = &self.spread_history[self.spread_history.len() - self.lookback..];
        let mean = slice.iter().sum::<f64>() / slice.len() as f64;
        let std = {
            let var = slice.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / slice.len() as f64;
            var.sqrt()
        };

        if std < 1e-10 {
            return None;
        }

        let current = *self.spread_history.last()?;
        let z = (current - mean) / std;

        let direction = if z > self.entry_z {
            SignalDirection::Short
        } else if z < -self.entry_z {
            SignalDirection::Long
        } else if z.abs() < self.exit_z {
            SignalDirection::Flat
        } else {
            return None;
        };

        if direction == SignalDirection::Flat {
            return None;
        }

        Some(Signal {
            strategy_id: ctx.strategy_id,
            symbol: ctx.symbol.clone(),
            direction,
            strength: (z.abs() / self.entry_z).min(1.0),
            entry_price: None,
            stop_loss: None,
            take_profit: None,
            timestamp: now(),
        })
    }
}
