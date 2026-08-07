use async_trait::async_trait;
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};
use ak_common::time::now;

use crate::framework::{Signal, SignalDirection, Strategy, StrategyContext};
use crate::signals::{ema, sma};

pub struct MomentumStrategy {
    id: Uuid,
    price_history: Vec<f64>,
    fast_period: usize,
    slow_period: usize,
}

impl MomentumStrategy {
    pub fn new(fast_period: usize, slow_period: usize) -> Self {
        Self {
            id: Uuid::new_v4(),
            price_history: Vec::new(),
            fast_period,
            slow_period,
        }
    }
}

#[async_trait]
impl Strategy for MomentumStrategy {
    fn id(&self) -> Uuid {
        self.id
    }

    fn name(&self) -> &str {
        "Momentum SMA Crossover"
    }

    fn supported_asset_classes(&self) -> Vec<AssetClass> {
        vec![
            AssetClass::Forex,
            AssetClass::Commodity,
            AssetClass::Index,
            AssetClass::Cfd,
            AssetClass::Future,
        ]
    }

    async fn on_tick(&mut self, tick: &Tick, ctx: &StrategyContext) -> Option<Signal> {
        let mid = (tick.bid + tick.ask) / rust_decimal::Decimal::from(2);
        let price: f64 = tick
            .last
            .unwrap_or(mid)
            .to_string()
            .parse()
            .unwrap_or(0.0);
        self.price_history.push(price);
        if self.price_history.len() > 500 {
            self.price_history.remove(0);
        }
        self.evaluate(ctx)
    }

    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal> {
        let price: f64 = bar.close.to_string().parse().unwrap_or(0.0);
        self.price_history.push(price);
        if self.price_history.len() > 500 {
            self.price_history.remove(0);
        }
        self.evaluate(ctx)
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "fast_period": self.fast_period,
            "slow_period": self.slow_period
        })
    }
}

impl MomentumStrategy {
    fn evaluate(&self, ctx: &StrategyContext) -> Option<Signal> {
        let fast = sma(&self.price_history, self.fast_period)?;
        let slow = sma(&self.price_history, self.slow_period)?;
        let ema_fast = ema(&self.price_history, self.fast_period)?;
        let current = *self.price_history.last()?;

        let direction = if fast > slow && ema_fast > slow {
            SignalDirection::Long
        } else if fast < slow && ema_fast < slow {
            SignalDirection::Short
        } else {
            SignalDirection::Flat
        };

        if direction == SignalDirection::Flat {
            return None;
        }

        let atr_est = current * 0.01;
        Some(Signal {
            strategy_id: ctx.strategy_id,
            symbol: ctx.symbol.clone(),
            direction,
            strength: ((fast - slow) / slow).abs().min(1.0),
            entry_price: Some(current),
            stop_loss: Some(current - atr_est * 2.0),
            take_profit: Some(current + atr_est * 3.0),
            timestamp: now(),
        })
    }
}
