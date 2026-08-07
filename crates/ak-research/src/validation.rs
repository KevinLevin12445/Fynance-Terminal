use rand::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationTargets {
    pub min_win_rate: f64,
    pub min_sharpe: f64,
    pub max_drawdown: f64,
    pub max_risk_of_ruin: f64,
}

impl Default for ValidationTargets {
    fn default() -> Self {
        Self {
            min_win_rate: 0.56,
            min_sharpe: 1.5,
            max_drawdown: 0.02,
            max_risk_of_ruin: 0.01,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationResult {
    pub passed: bool,
    pub targets: ValidationTargets,
    pub measured: MeasuredMetrics,
    pub failures: Vec<String>,
    pub monte_carlo_confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeasuredMetrics {
    pub win_rate: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown: f64,
    pub risk_of_ruin: f64,
}

pub struct StrategyValidator;

impl StrategyValidator {
    pub fn validate(
        win_rate: f64,
        sharpe: f64,
        max_dd: f64,
        risk_of_ruin: f64,
        targets: &ValidationTargets,
    ) -> ValidationResult {
        let measured = MeasuredMetrics {
            win_rate,
            sharpe_ratio: sharpe,
            max_drawdown: max_dd,
            risk_of_ruin,
        };

        let mut failures = Vec::new();
        if win_rate < targets.min_win_rate {
            failures.push(format!(
                "win_rate {:.2}% < target {:.2}%",
                win_rate * 100.0,
                targets.min_win_rate * 100.0
            ));
        }
        if sharpe < targets.min_sharpe {
            failures.push(format!("sharpe {:.2} < target {:.2}", sharpe, targets.min_sharpe));
        }
        if max_dd > targets.max_drawdown {
            failures.push(format!(
                "max_drawdown {:.2}% > target {:.2}%",
                max_dd * 100.0,
                targets.max_drawdown * 100.0
            ));
        }
        if risk_of_ruin > targets.max_risk_of_ruin {
            failures.push(format!(
                "risk_of_ruin {:.2}% > target {:.2}%",
                risk_of_ruin * 100.0,
                targets.max_risk_of_ruin * 100.0
            ));
        }

        ValidationResult {
            passed: failures.is_empty(),
            targets: targets.clone(),
            measured,
            failures,
            monte_carlo_confidence: 0.0,
        }
    }

    pub fn monte_carlo_validate(
        returns: &[f64],
        targets: &ValidationTargets,
        simulations: usize,
    ) -> ValidationResult {
        let mut rng = thread_rng();
        let n = returns.len();
        let mut pass_count = 0_usize;

        for _ in 0..simulations {
            let sample: Vec<f64> = (0..n).map(|_| returns[rng.gen_range(0..n)]).collect();
            let mean = sample.iter().sum::<f64>() / n as f64;
            let std = {
                let var = sample.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / n as f64;
                var.sqrt() * 252.0_f64.sqrt()
            };
            let sharpe = if std > 0.0 { mean * 252.0 / std } else { 0.0 };
            let wins = sample.iter().filter(|&&r| r > 0.0).count();
            let wr = wins as f64 / n as f64;

            let mut peak = 1.0_f64;
            let mut max_dd = 0.0_f64;
            let mut eq = 1.0_f64;
            for &r in &sample {
                eq *= 1.0 + r;
                if eq > peak {
                    peak = eq;
                }
                let dd = (peak - eq) / peak;
                if dd > max_dd {
                    max_dd = dd;
                }
            }

            if wr >= targets.min_win_rate
                && sharpe >= targets.min_sharpe
                && max_dd <= targets.max_drawdown
            {
                pass_count += 1;
            }
        }

        let confidence = pass_count as f64 / simulations as f64;
        let base = Self::validate(
            returns.iter().filter(|&&r| r > 0.0).count() as f64 / returns.len().max(1) as f64,
            {
                let mean = returns.iter().sum::<f64>() / returns.len().max(1) as f64;
                let std = {
                    let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>()
                        / returns.len().max(1) as f64;
                    var.sqrt() * 252.0_f64.sqrt()
                };
                if std > 0.0 { mean * 252.0 / std } else { 0.0 }
            },
            0.0,
            0.0,
            targets,
        );

        ValidationResult {
            monte_carlo_confidence: confidence,
            passed: base.passed && confidence > 0.5,
            ..base
        }
    }
}
