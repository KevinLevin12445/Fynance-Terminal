use rand::prelude::*;
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};
use statrs::distribution::{Continuous, ContinuousCDF, Normal as StatNormal};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarResult {
    pub var: f64,
    pub cvar: f64,
    pub confidence: f64,
    pub method: String,
    pub horizon_days: u32,
}

pub struct VarEngine;

impl VarEngine {
    /// Historical VaR — non-parametric percentile method.
    pub fn historical(returns: &[f64], confidence: f64) -> VarResult {
        let mut sorted = returns.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let n = sorted.len();
        let idx = ((1.0 - confidence) * n as f64).floor() as usize;
        let var = -sorted.get(idx.min(n.saturating_sub(1))).copied().unwrap_or(0.0);

        let tail_count = ((1.0 - confidence) * n as f64).ceil() as usize;
        let cvar = if tail_count > 0 {
            -sorted[..tail_count].iter().sum::<f64>() / tail_count as f64
        } else {
            var
        };

        VarResult {
            var,
            cvar,
            confidence,
            method: "historical".into(),
            horizon_days: 1,
        }
    }

    /// Parametric VaR assuming normal distribution.
    pub fn parametric(returns: &[f64], confidence: f64) -> VarResult {
        let (mean, std) = mean_std(returns);

        let normal = StatNormal::new(0.0, 1.0)
            .expect("constant StatNormal(0,1) is always valid");
        let z = -normal.inverse_cdf(1.0 - confidence);
        let var = -(mean - z * std);

        let pdf = normal.pdf(z);
        let cvar = -(mean - std * pdf / (1.0 - confidence));

        VarResult {
            var,
            cvar,
            confidence,
            method: "parametric".into(),
            horizon_days: 1,
        }
    }

    /// Monte Carlo VaR simulation.
    pub fn monte_carlo(
        returns: &[f64],
        confidence: f64,
        simulations: usize,
        horizon_days: u32,
    ) -> VarResult {
        let (mean, std) = mean_std(returns);
        // Guard: Normal requires std > 0; clamp to a floor to avoid panic on
        // flat/constant return series.
        let safe_std = std.max(1e-10);
        let normal = Normal::new(mean, safe_std)
            .unwrap_or_else(|_| Normal::new(0.0, 0.01).expect("fallback Normal always valid"));

        let mut rng = thread_rng();
        let mut simulated: Vec<f64> = (0..simulations)
            .map(|_| {
                let mut cumulative = 0.0_f64;
                for _ in 0..horizon_days {
                    cumulative += normal.sample(&mut rng);
                }
                cumulative
            })
            .collect();

        simulated.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let idx = ((1.0 - confidence) * simulations as f64).floor() as usize;
        let var = -simulated.get(idx.min(simulations.saturating_sub(1))).copied().unwrap_or(0.0);

        let tail_count = ((1.0 - confidence) * simulations as f64).ceil() as usize;
        let cvar = if tail_count > 0 {
            -simulated[..tail_count].iter().sum::<f64>() / tail_count as f64
        } else {
            var
        };

        VarResult {
            var,
            cvar,
            confidence,
            method: "monte_carlo".into(),
            horizon_days,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskOfRuinResult {
    pub risk_of_ruin: f64,
    pub win_rate: f64,
    pub avg_win: f64,
    pub avg_loss: f64,
    pub simulations: usize,
}

fn mean_std(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
    (mean, var.sqrt())
}

pub fn compute_risk_of_ruin(
    win_rate: f64,
    avg_win: f64,
    avg_loss: f64,
    initial_capital: f64,
    ruin_threshold: f64,
    simulations: usize,
) -> RiskOfRuinResult {
    let mut rng = thread_rng();
    let mut ruin_count = 0_usize;

    for _ in 0..simulations {
        let mut capital = initial_capital;
        while capital > ruin_threshold && capital < initial_capital * 10.0 {
            if rng.gen::<f64>() < win_rate {
                capital += avg_win;
            } else {
                capital -= avg_loss;
            }
            if capital <= ruin_threshold {
                ruin_count += 1;
                break;
            }
        }
    }

    RiskOfRuinResult {
        risk_of_ruin: ruin_count as f64 / simulations as f64,
        win_rate,
        avg_win,
        avg_loss,
        simulations,
    }
}
