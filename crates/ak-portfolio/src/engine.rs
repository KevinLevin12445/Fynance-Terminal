use std::sync::Arc;

use ak_events::bus::{EventBus, InMemoryEventBus};
use ak_events::envelope::EventEnvelope;
use ak_events::topic::EventTopic;
use serde::Deserialize;
use serde_json::Value;
use tracing::info;

use crate::metrics::{MetricsCalculator, PortfolioMetrics};
use crate::multi_asset::{MultiAssetAnalyzer, MultiAssetPortfolioRequest};

pub struct PortfolioEngine {
    event_bus: Arc<InMemoryEventBus>,
}

impl PortfolioEngine {
    pub fn new(event_bus: Arc<InMemoryEventBus>) -> Self {
        Self { event_bus }
    }

    pub async fn compute_metrics(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: MetricsRequest = serde_json::from_value(body)?;

        let metrics = MetricsCalculator::compute(
            &req.returns,
            &req.benchmark_returns,
            req.risk_free_rate,
            req.periods_per_year,
        );

        let payload = serde_json::to_value(&metrics)?;
        let event = EventEnvelope::new(
            EventTopic::PortfolioUpdate,
            "ak-portfolio",
            payload.clone(),
        );
        let _ = self.event_bus.publish(event).await;

        info!(sharpe = metrics.sharpe_ratio, "portfolio metrics computed");
        Ok(payload)
    }

    pub async fn compute_multi_asset(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: MultiAssetPortfolioRequest = serde_json::from_value(body)?;
        let result = MultiAssetAnalyzer::analyze(&req);
        let payload = serde_json::to_value(&result)?;
        let event = EventEnvelope::new(
            EventTopic::PortfolioUpdate,
            "ak-portfolio",
            payload.clone(),
        );
        let _ = self.event_bus.publish(event).await;
        Ok(payload)
    }
}

#[derive(Debug, Deserialize)]
pub struct MetricsRequest {
    pub returns: Vec<f64>,
    pub benchmark_returns: Vec<f64>,
    #[serde(default = "default_rf")]
    pub risk_free_rate: f64,
    #[serde(default = "default_periods")]
    pub periods_per_year: f64,
}

fn default_rf() -> f64 {
    0.05
}

fn default_periods() -> f64 {
    252.0
}

pub type PortfolioMetricsResult = PortfolioMetrics;
