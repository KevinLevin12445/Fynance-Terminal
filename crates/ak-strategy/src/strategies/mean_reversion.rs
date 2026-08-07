use async_trait::async_trait;
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};
use ak_common::time::now;

use crate::framework::{Signal, SignalDirection, Strategy, StrategyContext};
use crate::signals::{bollinger_bands, rsi};

pub struct MeanReversionStrategy {
    id: Uuid,
    prices: Vec<f64>,
    bb_period: usize,
    rsi_period: usize,
}

impl Default for MeanReversionStrategy {
    fn default() -> Self {
        Self::new()
    }
}

impl MeanReversionStrategy {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            prices: Vec::new(),
            bb_period: 20,
            rsi_period: 14,
        }
    }
}

#[async_trait]
impl Strategy for MeanReversionStrategy {
    fn id(&self) -> Uuid {
        self.id
    }

    fn name(&self) -> &str {
        "Bollinger RSI Mean Reversion"
    }

    fn supported_asset_classes(&self) -> Vec<AssetClass> {
        vec![AssetClass::Forex, AssetClass::Index, AssetClass::Cfd]
    }

    async fn on_tick(&mut self, tick: &Tick, ctx: &StrategyContext) -> Option<Signal> {
        let price: f64 = tick.bid.to_string().parse().unwrap_or(0.0);
        self.prices.push(price);
        if self.prices.len() > 200 {
            self.prices.remove(0);
        }
        self.evaluate(ctx)
    }

    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal> {
        let price: f64 = bar.close.to_string().parse().unwrap_or(0.0);
        self.prices.push(price);
        if self.prices.len() > 200 {
            self.prices.remove(0);
        }
        self.evaluate(ctx)
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({"bb_period": self.bb_period, "rsi_period": self.rsi_period})
    }
}

impl MeanReversionStrategy {
    fn evaluate(&self, ctx: &StrategyContext) -> Option<Signal> {
        let (upper, _mid, lower) = bollinger_bands(&self.prices, self.bb_period, 2.0)?;
        let rsi_val = rsi(&self.prices, self.rsi_period)?;
        let current = *self.prices.last()?;

        let direction = if current < lower && rsi_val < 30.0 {
            SignalDirection::Long
        } else if current > upper && rsi_val > 70.0 {
            SignalDirection::Short
        } else {
            return None;
        };

        Some(Signal {
            strategy_id: ctx.strategy_id,
            symbol: ctx.symbol.clone(),
            direction,
            strength: (50.0 - (rsi_val - 50.0).abs()) / 50.0,
            entry_price: Some(current),
            stop_loss: Some(if direction == SignalDirection::Long {
                current * 0.99
            } else {
                current * 1.01
            }),
            take_profit: Some(_mid),
            timestamp: now(),
        })
    }
}
