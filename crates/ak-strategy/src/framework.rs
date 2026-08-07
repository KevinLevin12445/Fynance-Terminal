use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyContext {
    pub strategy_id: Uuid,
    pub symbol: String,
    pub asset_class: AssetClass,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Signal {
    pub strategy_id: Uuid,
    pub symbol: String,
    pub direction: SignalDirection,
    pub strength: f64,
    pub entry_price: Option<f64>,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalDirection {
    Long,
    Short,
    Flat,
}

#[async_trait]
pub trait Strategy: Send + Sync {
    fn id(&self) -> Uuid;
    fn name(&self) -> &str;
    fn supported_asset_classes(&self) -> Vec<AssetClass>;

    async fn on_tick(&mut self, tick: &Tick, ctx: &StrategyContext) -> Option<Signal>;
    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal>;

    fn parameters_schema(&self) -> serde_json::Value;
}

pub struct StrategyRegistry {
    strategies: Vec<Box<dyn Strategy>>,
}

impl StrategyRegistry {
    pub fn new() -> Self {
        Self {
            strategies: Vec::new(),
        }
    }

    pub fn register(&mut self, strategy: Box<dyn Strategy>) {
        self.strategies.push(strategy);
    }

    pub fn get(&self, id: Uuid) -> Option<&dyn Strategy> {
        self.strategies.iter().find(|s| s.id() == id).map(|s| s.as_ref())
    }

    pub fn list(&self) -> Vec<(Uuid, String)> {
        self.strategies.iter().map(|s| (s.id(), s.name().to_string())).collect()
    }

    pub async fn on_market_tick(&mut self, tick: &Tick) -> Vec<Signal> {
        let mut signals = Vec::new();
        for strategy in &mut self.strategies {
            let ctx = StrategyContext {
                strategy_id: strategy.id(),
                symbol: tick.symbol.clone(),
                asset_class: AssetClass::Cfd,
                parameters: strategy.parameters_schema(),
            };
            if let Some(signal) = strategy.on_tick(tick, &ctx).await {
                signals.push(signal);
            }
        }
        signals
    }
}

impl Default for StrategyRegistry {
    fn default() -> Self {
        Self::new()
    }
}
