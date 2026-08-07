use serde::Deserialize;
use serde_json::Value;

use crate::anomaly::detect_anomalies;
use crate::curve::bootstrap_curve;
use crate::regime::detect_regime;

pub struct YieldAnalytics;

impl Default for YieldAnalytics {
    fn default() -> Self {
        Self::new()
    }
}

impl YieldAnalytics {
    pub fn new() -> Self {
        Self
    }

    pub async fn curve_snapshot(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: YieldRequest = serde_json::from_value(body)?;

        let curve = bootstrap_curve(&req.tenors, &req.yields, &req.currency);
        let anomalies = detect_anomalies(&curve, &req.historical.unwrap_or_default());
        let regime = detect_regime(&curve, None);

        Ok(serde_json::json!({
            "curve": curve,
            "anomalies": anomalies,
            "regime": regime,
        }))
    }
}

#[derive(Debug, Deserialize)]
pub struct YieldRequest {
    pub currency: String,
    pub tenors: Vec<f64>,
    pub yields: Vec<f64>,
    pub historical: Option<Vec<Vec<f64>>>,
}
