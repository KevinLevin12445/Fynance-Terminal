use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroOverlayRequest {
    pub primary_symbol: String,
    pub overlay_symbols: Vec<String>,
    pub prices_primary: Vec<f64>,
    pub prices_overlays: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroOverlayResult {
    pub primary_symbol: String,
    pub overlays: Vec<OverlaySeries>,
    pub regime: MacroRegime,
    pub correlations: Vec<OverlayCorrelation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlaySeries {
    pub symbol: String,
    pub normalized: Vec<f64>,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayCorrelation {
    pub symbol: String,
    pub correlation: f64,
    pub rolling_20d: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroRegime {
    pub regime: String,
    pub confidence: f64,
    pub risk_on: bool,
}

pub struct MacroOverlayEngine;

impl MacroOverlayEngine {
    pub fn compute(req: &MacroOverlayRequest) -> MacroOverlayResult {
        let overlays: Vec<OverlaySeries> = req
            .overlay_symbols
            .iter()
            .zip(req.prices_overlays.iter())
            .map(|(sym, prices)| {
                let normalized = normalize_series(prices);
                OverlaySeries {
                    symbol: sym.clone(),
                    label: detect_overlay_label(sym),
                    normalized,
                }
            })
            .collect();

        let correlations: Vec<OverlayCorrelation> = req
            .overlay_symbols
            .iter()
            .zip(req.prices_overlays.iter())
            .map(|(sym, prices)| {
                let c = pearson(&req.prices_primary, prices);
                let rolling = rolling_correlation(&req.prices_primary, prices, 20);
                OverlayCorrelation {
                    symbol: sym.clone(),
                    correlation: c,
                    rolling_20d: rolling,
                }
            })
            .collect();

        let avg_corr: f64 = if correlations.is_empty() {
            0.0
        } else {
            correlations.iter().map(|c| c.correlation).sum::<f64>() / correlations.len() as f64
        };
        let primary_vol = volatility(&req.prices_primary);
        let regime = if avg_corr > 0.5 && primary_vol < 0.15 {
            MacroRegime {
                regime: "risk_on".into(),
                confidence: 0.75,
                risk_on: true,
            }
        } else if avg_corr < -0.2 {
            MacroRegime {
                regime: "flight_to_safety".into(),
                confidence: 0.7,
                risk_on: false,
            }
        } else if primary_vol > 0.25 {
            MacroRegime {
                regime: "high_volatility".into(),
                confidence: 0.8,
                risk_on: false,
            }
        } else {
            MacroRegime {
                regime: "neutral".into(),
                confidence: 0.6,
                risk_on: true,
            }
        };

        MacroOverlayResult {
            primary_symbol: req.primary_symbol.clone(),
            overlays,
            regime,
            correlations,
        }
    }

    pub fn find_macro_symbols(available: &[String]) -> Vec<String> {
        let candidates = ["DXY", "USDX", "USDIndex", "US10Y", "UST10Y", "GOLD", "XAUUSD", "US500"];
        available
            .iter()
            .filter(|s| {
                let upper = s.to_uppercase();
                candidates.iter().any(|c| upper.contains(c))
            })
            .cloned()
            .collect()
    }
}

fn detect_overlay_label(sym: &str) -> String {
    let u = sym.to_uppercase();
    if u.contains("DXY") || u.contains("USDX") {
        "DXY".into()
    } else if u.contains("10Y") || u.contains("UST") {
        "US10Y".into()
    } else {
        sym.to_string()
    }
}

fn normalize_series(prices: &[f64]) -> Vec<f64> {
    if prices.is_empty() {
        return vec![];
    }
    let base = prices[0].max(1e-10);
    prices.iter().map(|p| p / base).collect()
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    if n < 2 {
        return 0.0;
    }
    let mean_a: f64 = a.iter().take(n).sum::<f64>() / n as f64;
    let mean_b: f64 = b.iter().take(n).sum::<f64>() / n as f64;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for i in 0..n {
        let xa = a[i] - mean_a;
        let xb = b[i] - mean_b;
        num += xa * xb;
        da += xa * xa;
        db += xb * xb;
    }
    let den = (da * db).sqrt();
    if den > 0.0 { num / den } else { 0.0 }
}

fn rolling_correlation(a: &[f64], b: &[f64], window: usize) -> f64 {
    let n = a.len().min(b.len());
    if n < window {
        return pearson(a, b);
    }
    pearson(&a[n - window..n], &b[n - window..n])
}

fn volatility(prices: &[f64]) -> f64 {
    if prices.len() < 2 {
        return 0.0;
    }
    let rets: Vec<f64> = prices.windows(2).map(|w| (w[1] - w[0]) / w[0].max(1e-10)).collect();
    let mean: f64 = rets.iter().sum::<f64>() / rets.len() as f64;
    let var: f64 = rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rets.len() as f64;
    var.sqrt() * (252.0_f64).sqrt()
}
