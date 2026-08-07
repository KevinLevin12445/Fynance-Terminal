use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealizedVol {
    pub symbol: String,
    pub period: String,
    pub realized_vol: f64,
    pub parkinson_vol: f64,
    pub garman_klass_vol: f64,
}

pub fn compute_realized_vol(closes: &[f64], highs: &[f64], lows: &[f64], opens: &[f64]) -> RealizedVol {
    let n = closes.len();
    let returns: Vec<f64> = closes.windows(2).map(|w| (w[1] / w[0]).ln()).collect();

    let rv = if !returns.is_empty() {
        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / returns.len() as f64;
        var.sqrt() * 252.0_f64.sqrt()
    } else {
        0.0
    };

    let parkinson: f64 = (0..n)
        .map(|i| {
            let h = highs.get(i).copied().unwrap_or(0.0);
            let l = lows.get(i).copied().unwrap_or(0.0);
            if l > 0.0 && h > 0.0 {
                ((h / l).ln()).powi(2)
            } else {
                0.0
            }
        })
        .sum::<f64>()
        / n.max(1) as f64;
    let parkinson_vol = (parkinson / (4.0 * (2.0_f64).ln())).sqrt() * 252.0_f64.sqrt();

    let gk: f64 = (0..n)
        .map(|i| {
            let h = highs.get(i).copied().unwrap_or(0.0);
            let l = lows.get(i).copied().unwrap_or(0.0);
            let o = opens.get(i).copied().unwrap_or(0.0);
            let c = closes.get(i).copied().unwrap_or(0.0);
            if o > 0.0 && l > 0.0 && h > 0.0 && c > 0.0 {
                0.5 * ((h / l).ln()).powi(2) - (2.0 * (2.0_f64).ln() - 1.0) * ((c / o).ln()).powi(2)
            } else {
                0.0
            }
        })
        .sum::<f64>()
        / n.max(1) as f64;
    let garman_klass_vol = gk.max(0.0).sqrt() * 252.0_f64.sqrt();

    RealizedVol {
        symbol: String::new(),
        period: "daily".into(),
        realized_vol: rv,
        parkinson_vol,
        garman_klass_vol,
    }
}
