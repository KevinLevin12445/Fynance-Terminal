use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolatilityConePoint {
    pub window_days: u32,
    pub min_vol: f64,
    pub p25: f64,
    pub median: f64,
    pub p75: f64,
    pub max_vol: f64,
    pub current_vol: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolatilityCone {
    pub symbol: String,
    pub points: Vec<VolatilityConePoint>,
}

pub fn build_volatility_cone(prices: &[f64], windows: &[u32]) -> VolatilityCone {
    let returns: Vec<f64> = prices.windows(2).map(|w| (w[1] / w[0]).ln()).collect();

    let points: Vec<VolatilityConePoint> = windows
        .iter()
        .map(|&window| {
            let w = window as usize;
            let vols: Vec<f64> = returns
                .windows(w)
                .map(|chunk| {
                    let mean = chunk.iter().sum::<f64>() / chunk.len() as f64;
                    let var =
                        chunk.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / chunk.len() as f64;
                    var.sqrt() * 252.0_f64.sqrt()
                })
                .collect();

            if vols.is_empty() {
                return VolatilityConePoint {
                    window_days: window,
                    min_vol: 0.0,
                    p25: 0.0,
                    median: 0.0,
                    p75: 0.0,
                    max_vol: 0.0,
                    current_vol: 0.0,
                };
            }

            let mut sorted = vols.clone();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let n = sorted.len();
            let pct = |p: f64| sorted[((p * n as f64).floor() as usize).min(n - 1)];

            VolatilityConePoint {
                window_days: window,
                min_vol: sorted[0],
                p25: pct(0.25),
                median: pct(0.50),
                p75: pct(0.75),
                max_vol: sorted[n - 1],
                current_vol: *vols.last().unwrap_or(&0.0),
            }
        })
        .collect();

    VolatilityCone {
        symbol: String::new(),
        points,
    }
}
