use serde::Deserialize;
use serde_json::Value;

use crate::correlation::compute_correlation_matrix;
use crate::dynamic::DynamicCorrelationEngine;
use crate::macro_overlay::{MacroOverlayEngine, MacroOverlayRequest};
use crate::ml_regime::{FeatureEngineering, RegimeClassifier};
use crate::regime::CorrelationRegimeDetector;

pub struct IntelligenceEngine;

impl Default for IntelligenceEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl IntelligenceEngine {
    pub fn new() -> Self {
        Self
    }

    pub async fn correlation_matrix(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: CorrelationRequest = serde_json::from_value(body)?;

        let matrix = compute_correlation_matrix(
            &req.symbols,
            &req.returns,
            &req.method.unwrap_or_else(|| "pearson".into()),
            req.window_days.unwrap_or(60),
        );

        let mut response = serde_json::to_value(&matrix)?;
        response["heatmap"] = serde_json::to_value(matrix.to_heatmap())?;

        if req.symbols.len() >= 2 && !req.returns.is_empty() {
            let timestamps: Vec<String> = (0..req.returns[0].len())
                .map(|i| format!("t_{}", i))
                .collect();
            let dynamic = DynamicCorrelationEngine::compute(
                &req.symbols[0],
                &req.symbols[1],
                &req.returns[0],
                &req.returns[1],
                req.window_days.unwrap_or(60) as usize,
                &timestamps,
            );
            response["dynamic"] = serde_json::to_value(&dynamic)?;

            let corrs: Vec<f64> = dynamic.series.iter().map(|p| p.correlation).collect();
            let regime = CorrelationRegimeDetector::detect(
                &corrs,
                req.window_days.unwrap_or(60) as usize,
            );
            response["regime"] = serde_json::to_value(&regime)?;
        }

        Ok(response)
    }

    pub async fn macro_overlay(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: MacroOverlayRequest = serde_json::from_value(body)?;
        let result = MacroOverlayEngine::compute(&req);
        Ok(serde_json::to_value(&result)?)
    }

    pub async fn regime_classification(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let prices: Vec<f64> = serde_json::from_value(
            body.get("prices").cloned().unwrap_or(serde_json::json!([]))
        )?;
        let timestamps: Vec<String> = body
            .get("timestamps")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_else(|| (0..prices.len()).map(|i| format!("t_{}", i)).collect());

        if prices.len() < 62 {
            return Err(format!(
                "At least 62 prices required for regime classification (received {})",
                prices.len()
            ).into());
        }

        let symbol = body.get("symbol").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let timeframe = body.get("timeframe").and_then(|v| v.as_str()).unwrap_or("H1").to_string();

        let features = FeatureEngineering::compute(&prices, &timestamps);
        let classification = RegimeClassifier::classify(&features);

        Ok(serde_json::json!({
            "symbol": symbol,
            "timeframe": timeframe,
            "n_bars": prices.len(),
            "features": features,
            "classification": classification,
        }))
    }
}

#[derive(Debug, Deserialize)]
pub struct CorrelationRequest {
    pub symbols: Vec<String>,
    pub returns: Vec<Vec<f64>>,
    pub method: Option<String>,
    pub window_days: Option<u32>,
}
