use rand::prelude::*;
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonteCarloRiskResult {
    pub simulations: usize,
    pub horizon_days: u32,
    pub percentile_5: f64,
    pub percentile_50: f64,
    pub percentile_95: f64,
    pub expected_return: f64,
    pub worst_case: f64,
    pub best_case: f64,
    pub paths: Vec<Vec<f64>>,
}

pub fn simulate_portfolio_paths(
    mean_return: f64,
    volatility: f64,
    initial_value: f64,
    horizon_days: u32,
    simulations: usize,
    include_paths: bool,
) -> MonteCarloRiskResult {
    let normal = Normal::new(mean_return, volatility.max(1e-10))
        .unwrap_or_else(|_| Normal::new(0.0, 0.01).expect("fallback Normal always valid"));
    let mut rng = thread_rng();
    let mut terminal_values = Vec::with_capacity(simulations);
    let mut paths = if include_paths {
        Vec::with_capacity(simulations.min(100))
    } else {
        vec![]
    };

    for sim in 0..simulations {
        let mut value = initial_value;
        let mut path = if include_paths && sim < 100 {
            vec![value]
        } else {
            vec![]
        };

        for _ in 0..horizon_days {
            let ret = normal.sample(&mut rng);
            value *= 1.0 + ret;
            if !path.is_empty() {
                path.push(value);
            }
        }

        terminal_values.push(value);
        if !path.is_empty() {
            paths.push(path);
        }
    }

    terminal_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = terminal_values.len();

    let pct = |p: f64| -> f64 {
        let idx = (p * n as f64).floor() as usize;
        terminal_values.get(idx.min(n.saturating_sub(1))).copied().unwrap_or(0.0)
    };

    let returns: Vec<f64> = terminal_values.iter().map(|v| v / initial_value - 1.0).collect();

    MonteCarloRiskResult {
        simulations,
        horizon_days,
        percentile_5: pct(0.05),
        percentile_50: pct(0.50),
        percentile_95: pct(0.95),
        expected_return: returns.iter().sum::<f64>() / returns.len() as f64,
        worst_case: *terminal_values.first().unwrap_or(&initial_value),
        best_case: *terminal_values.last().unwrap_or(&initial_value),
        paths,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monte_carlo_produces_percentiles() {
        let result = simulate_portfolio_paths(0.0005, 0.01, 100_000.0, 21, 200, false);
        assert_eq!(result.simulations, 200);
        assert!(result.percentile_50 > 0.0);
        assert!(result.percentile_5 <= result.percentile_95);
    }
}
