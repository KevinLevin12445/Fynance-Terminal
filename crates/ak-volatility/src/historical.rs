use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoricalVol {
    pub symbol: String,
    pub window_days: u32,
    pub annualized_vol: f64,
    pub daily_vols: Vec<f64>,
}

pub fn compute_historical_volatility(prices: &[f64], window: usize, periods_per_year: f64) -> HistoricalVol {
    let returns: Vec<f64> = prices
        .windows(2)
        .map(|w| (w[1] / w[0]).ln())
        .collect();

    let daily_vols: Vec<f64> = returns
        .windows(window)
        .map(|w| {
            let mean = w.iter().sum::<f64>() / w.len() as f64;
            let var = w.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / w.len() as f64;
            var.sqrt()
        })
        .collect();

    let overall = if !returns.is_empty() {
        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / returns.len() as f64;
        var.sqrt() * periods_per_year.sqrt()
    } else {
        0.0
    };

    HistoricalVol {
        symbol: String::new(),
        window_days: window as u32,
        annualized_vol: overall,
        daily_vols,
    }
}
