use serde::Deserialize;
use serde_json::Value;

use crate::cone::build_volatility_cone;
use crate::historical::compute_historical_volatility;
use crate::realized::compute_realized_vol;
use crate::surface::build_iv_surface;

pub struct VolatilityLab;

impl Default for VolatilityLab {
    fn default() -> Self {
        Self::new()
    }
}

impl VolatilityLab {
    pub fn new() -> Self {
        Self
    }

    pub async fn compute_surface(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: VolRequest = serde_json::from_value(body)?;

        let hv = compute_historical_volatility(&req.prices, req.window.unwrap_or(20) as usize, 252.0);
        let rv = compute_realized_vol(
            &req.prices,
            &req.highs.unwrap_or_else(|| req.prices.clone()),
            &req.lows.unwrap_or_else(|| req.prices.clone()),
            &req.opens.unwrap_or_else(|| req.prices.clone()),
        );

        let mut response = serde_json::json!({
            "historical_vol": hv,
            "realized_vol": rv,
        });

        if let (Some(strikes), Some(expiries), Some(ivs)) = (req.strikes, req.expiries, req.iv_matrix) {
            let surface = build_iv_surface(
                &req.symbol.unwrap_or_else(|| "UNKNOWN".into()),
                req.spot.unwrap_or(req.prices.last().copied().unwrap_or(100.0)),
                &strikes,
                &expiries,
                &ivs,
            );
            response["iv_surface"] = serde_json::to_value(&surface)?;
        }

        let cone = build_volatility_cone(&req.prices, &[10, 20, 30, 60, 90, 120]);
        response["volatility_cone"] = serde_json::to_value(&cone)?;
        response["volatility_regime"] = serde_json::json!(detect_vol_regime(hv.annualized_vol, rv.realized_vol));

        Ok(response)
    }
}

fn detect_vol_regime(historical: f64, realized: f64) -> serde_json::Value {
    let ratio = if historical > 1e-10 { realized / historical } else { 1.0 };
    let (regime, confidence) = if realized > historical * 1.3 {
        ("expanding", 0.8)
    } else if realized < historical * 0.7 {
        ("contracting", 0.75)
    } else if realized > 0.25 {
        ("high_vol", 0.85)
    } else if realized < 0.08 {
        ("low_vol", 0.7)
    } else {
        ("normal", 0.65)
    };
    serde_json::json!({
        "regime": regime,
        "confidence": confidence,
        "hv_rv_ratio": ratio,
        "historical": historical,
        "realized": realized,
    })
}

#[derive(Debug, Deserialize)]
pub struct VolRequest {
    pub prices: Vec<f64>,
    pub highs: Option<Vec<f64>>,
    pub lows: Option<Vec<f64>>,
    pub opens: Option<Vec<f64>>,
    pub window: Option<u32>,
    pub symbol: Option<String>,
    pub spot: Option<f64>,
    pub strikes: Option<Vec<f64>>,
    pub expiries: Option<Vec<u32>>,
    pub iv_matrix: Option<Vec<Vec<f64>>>,
}
