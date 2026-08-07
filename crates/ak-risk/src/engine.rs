use std::sync::Arc;

use ak_events::bus::{EventBus, InMemoryEventBus};
use ak_events::envelope::EventEnvelope;
use ak_events::topic::EventTopic;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::warn;

use crate::drawdown::analyze_drawdown;
use crate::monte_carlo::simulate_portfolio_paths;
use crate::stress::{run_stress_test, StressScenario};
use crate::var::{compute_risk_of_ruin, VarEngine};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskLimitsConfig {
    pub max_position_size_pct: f64,
    pub max_daily_drawdown_pct: f64,
    pub max_var_pct: f64,
    pub max_leverage: f64,
}

pub struct RiskEngine {
    limits: RiskLimitsConfig,
    event_bus: Arc<InMemoryEventBus>,
}

impl RiskEngine {
    pub fn new(limits: &RiskLimitsConfig, event_bus: Arc<InMemoryEventBus>) -> Self {
        Self {
            limits: limits.clone(),
            event_bus,
        }
    }

    pub async fn compute_var(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: VarRequest = serde_json::from_value(body)?;

        let var_result = match req.method.as_str() {
            "parametric" => VarEngine::parametric(&req.returns, req.confidence),
            "monte_carlo" => VarEngine::monte_carlo(
                &req.returns,
                req.confidence,
                req.simulations.unwrap_or(10_000),
                req.horizon_days.unwrap_or(1),
            ),
            _ => VarEngine::historical(&req.returns, req.confidence),
        };

        if var_result.var > self.limits.max_var_pct {
            let alert = EventEnvelope::new(
                EventTopic::RiskAlert,
                "ak-risk",
                serde_json::json!({
                    "type": "var_breach",
                    "var": var_result.var,
                    "limit": self.limits.max_var_pct
                }),
            );
            let _ = self.event_bus.publish(alert).await;
            warn!(var = var_result.var, "VaR limit breached");
        }

        let mut response = serde_json::to_value(&var_result)?;

        if let Some(equity) = &req.equity_curve {
            let dd = analyze_drawdown(equity);
            response["drawdown"] = serde_json::to_value(&dd)?;
        }

        if let (Some(wr), Some(aw), Some(al), Some(cap)) = (
            req.win_rate,
            req.avg_win,
            req.avg_loss,
            req.initial_capital,
        ) {
            let ror = compute_risk_of_ruin(wr, aw, al, cap, cap * 0.5, 10_000);
            response["risk_of_ruin"] = serde_json::to_value(&ror)?;
        }

        if let Some(mc) = req.monte_carlo {
            let mc_result = simulate_portfolio_paths(
                mc.mean_return,
                mc.volatility,
                mc.initial_value,
                mc.horizon_days,
                mc.simulations,
                false,
            );
            response["monte_carlo"] = serde_json::to_value(&mc_result)?;
        }

        if let Some(stress) = req.stress_test {
            if let Some(positions) = req.positions {
                let result = run_stress_test(&positions, &stress);
                response["stress_test"] = serde_json::to_value(&result)?;
            }
        }

        Ok(response)
    }
}

#[derive(Debug, Deserialize)]
pub struct VarRequest {
    pub returns: Vec<f64>,
    #[serde(default = "default_confidence")]
    pub confidence: f64,
    #[serde(default = "default_method")]
    pub method: String,
    pub simulations: Option<usize>,
    pub horizon_days: Option<u32>,
    pub equity_curve: Option<Vec<(String, f64)>>,
    pub win_rate: Option<f64>,
    pub avg_win: Option<f64>,
    pub avg_loss: Option<f64>,
    pub initial_capital: Option<f64>,
    pub monte_carlo: Option<MonteCarloRequest>,
    pub stress_test: Option<StressScenario>,
    pub positions: Option<Vec<(String, f64, f64)>>,
}

#[derive(Debug, Deserialize)]
pub struct MonteCarloRequest {
    pub mean_return: f64,
    pub volatility: f64,
    pub initial_value: f64,
    pub horizon_days: u32,
    pub simulations: usize,
}

fn default_confidence() -> f64 {
    0.99
}

fn default_method() -> String {
    "historical".into()
}
