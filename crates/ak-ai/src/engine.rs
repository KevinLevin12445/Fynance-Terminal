use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;

use crate::prompts::{RISK_EXPLAIN, STRATEGY_EXPLAIN, TRADE_REVIEW};

pub struct AiService {
    python_url: String,
    client: Client,
}

impl AiService {
    pub fn new(python_url: &str) -> Self {
        Self {
            python_url: python_url.to_string(),
            client: Client::new(),
        }
    }

    pub async fn explain(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: ExplainRequest = serde_json::from_value(body)?;

        let url = format!("{}/api/v1/ai/explain", self.python_url);
        if let Ok(resp) = self
            .client
            .post(&url)
            .json(&serde_json::json!({
                "type": req.explanation_type,
                "context": req.context,
                "system_prompt": self.system_prompt(&req.explanation_type),
            }))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(result) = resp.json::<Value>().await {
                    return Ok(result);
                }
            }
        }

        Ok(serde_json::json!({
            "explanation": self.fallback_explanation(&req),
            "source": "local_template",
            "disclaimer": "AI explanations are analytical aids, not investment advice. Past performance does not guarantee future results."
        }))
    }

    fn system_prompt(&self, explanation_type: &str) -> &str {
        match explanation_type {
            "strategy" => STRATEGY_EXPLAIN,
            "risk" => RISK_EXPLAIN,
            "trade_review" => TRADE_REVIEW,
            _ => STRATEGY_EXPLAIN,
        }
    }

    fn fallback_explanation(&self, req: &ExplainRequest) -> String {
        match req.explanation_type.as_str() {
            "strategy" => format!(
                "Strategy Analysis: The configured strategy operates on signal-based entries with defined risk parameters. \
                 Context: {}. Validation metrics should be reviewed via the walk-forward and Monte Carlo validation modules \
                 before live deployment. Target metrics (Sharpe > 1.5, Win Rate >= 56%, Max DD < 2%) are measurement \
                 targets, not guarantees.",
                req.context
            ),
            "risk" => format!(
                "Risk Assessment: Current portfolio risk metrics indicate exposure levels that should be monitored against \
                 configured limits. Context: {}. Review VaR, CVaR, and drawdown analysis panels. Consider reducing position \
                 sizes if Risk of Ruin exceeds 1%.",
                req.context
            ),
            "trade_review" => format!(
                "Trade Review: Execution quality and slippage should be compared against VWAP/TWAP benchmarks. \
                 Context: {}. Verify alignment with strategy entry rules and risk management parameters.",
                req.context
            ),
            _ => "Analysis unavailable. Connect Python analytics service for full AI explanations.".into(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ExplainRequest {
    pub explanation_type: String,
    pub context: String,
}
