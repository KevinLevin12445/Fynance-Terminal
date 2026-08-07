/// Parameter sensitivity analysis — generates heatmaps of metric vs param pairs.
///
/// Supports 1-D and 2-D sensitivity (parameter sweep).
/// Output is a dense grid suitable for Plotly heatmap visualization.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::backtest::{BacktestConfig, BacktestRunner};

// ── Request ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamSensitivityConfig {
    pub base_config: BacktestConfig,
    pub param_a: ParamRange,
    pub param_b: Option<ParamRange>,
    /// Which metric to optimize: sharpe | win_rate | profit_factor | total_return | max_drawdown
    pub target_metric: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamRange {
    pub name: String,
    pub values: Vec<f64>,
}

// ── Output ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamSensitivityResult {
    pub run_id: Uuid,
    pub target_metric: String,
    pub param_a_name: String,
    pub param_a_values: Vec<f64>,
    pub param_b_name: Option<String>,
    pub param_b_values: Option<Vec<f64>>,
    /// 1-D: values[i] = metric at param_a[i]
    /// 2-D: values[i][j] = metric at param_a[i], param_b[j]
    pub metric_grid: Vec<Vec<f64>>,
    pub best_params: BestParams,
    pub robustness_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BestParams {
    pub param_a: f64,
    pub param_b: Option<f64>,
    pub metric_value: f64,
}

// ── Engine ────────────────────────────────────────────────────────────────────

pub struct ParamSensitivityEngine;

impl ParamSensitivityEngine {
    /// Run a 1-D or 2-D parameter sweep.
    ///
    /// `prices` and `base_signals_fn` allow caller to inject data + signal logic.
    pub fn run<F>(
        config: &ParamSensitivityConfig,
        prices: &[f64],
        signals_fn: &F,
    ) -> ParamSensitivityResult
    where
        F: Fn(&[f64], f64, Option<f64>) -> Vec<i8>,
    {
        let a_vals = &config.param_a.values;
        let b_vals = config.param_b.as_ref().map(|p| &p.values);

        let mut grid: Vec<Vec<f64>> = Vec::new();
        let mut best_value = f64::NEG_INFINITY;
        let mut best_a = a_vals.first().copied().unwrap_or(1.0);
        let mut best_b: Option<f64> = None;

        for &a in a_vals.iter() {
            let mut row = Vec::new();
            match b_vals {
                Some(bv) => {
                    for &b in bv.iter() {
                        let signals = signals_fn(prices, a, Some(b));
                        let metric = Self::evaluate(config, prices, &signals);
                        row.push(metric);
                        if metric > best_value {
                            best_value = metric;
                            best_a = a;
                            best_b = Some(b);
                        }
                    }
                }
                None => {
                    let signals = signals_fn(prices, a, None);
                    let metric = Self::evaluate(config, prices, &signals);
                    row.push(metric);
                    if metric > best_value {
                        best_value = metric;
                        best_a = a;
                    }
                }
            }
            grid.push(row);
        }

        let robustness = Self::robustness_score(&grid);

        ParamSensitivityResult {
            run_id: Uuid::new_v4(),
            target_metric: config.target_metric.clone(),
            param_a_name: config.param_a.name.clone(),
            param_a_values: a_vals.clone(),
            param_b_name: config.param_b.as_ref().map(|p| p.name.clone()),
            param_b_values: b_vals.cloned(),
            metric_grid: grid,
            best_params: BestParams {
                param_a: best_a,
                param_b: best_b,
                metric_value: best_value,
            },
            robustness_score: robustness,
        }
    }

    fn evaluate(config: &ParamSensitivityConfig, prices: &[f64], signals: &[i8]) -> f64 {
        let result = BacktestRunner::run_local(&config.base_config, prices, signals);
        match config.target_metric.as_str() {
            "sharpe" | "sharpe_ratio"    => result.metrics.sharpe_ratio,
            "win_rate"                   => result.metrics.win_rate,
            "profit_factor"              => result.metrics.profit_factor,
            "total_return"               => result.metrics.total_return,
            "max_drawdown"               => -result.metrics.max_drawdown, // negate: lower is better
            _                            => result.metrics.sharpe_ratio,
        }
    }

    /// Robustness: fraction of parameter combinations with metric > 0
    fn robustness_score(grid: &[Vec<f64>]) -> f64 {
        let all: Vec<f64> = grid.iter().flat_map(|r| r.iter().copied()).collect();
        if all.is_empty() { return 0.0; }
        let above_zero = all.iter().filter(|&&v| v > 0.0).count();
        above_zero as f64 / all.len() as f64
    }
}

/// Default momentum signal generator for parameter sweeps.
///
/// param_a = fast_window, param_b = slow_window (optional).
pub fn momentum_signals_parametric(prices: &[f64], fast: f64, slow: Option<f64>) -> Vec<i8> {
    let fast_w = (fast.round() as usize).max(2).min(prices.len().saturating_sub(1));
    let slow_w = slow
        .map(|s| (s.round() as usize).max(fast_w + 1).min(prices.len().saturating_sub(1)))
        .unwrap_or(fast_w);

    prices
        .iter()
        .enumerate()
        .map(|(i, _)| {
            if i < slow_w { return 0; }
            let fast_sma: f64 = prices[i.saturating_sub(fast_w)..=i].iter().sum::<f64>()
                / (fast_w + 1) as f64;
            let slow_sma: f64 = prices[i.saturating_sub(slow_w)..=i].iter().sum::<f64>()
                / (slow_w + 1) as f64;
            if fast_sma > slow_sma * 1.001 { 1 }
            else if fast_sma < slow_sma * 0.999 { -1 }
            else { 0 }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn param_sensitivity_1d_runs() {
        let prices: Vec<f64> = (0..200).map(|i| 100.0 + i as f64 * 0.1).collect();
        let cfg = ParamSensitivityConfig {
            base_config: BacktestConfig {
                strategy_id: Uuid::new_v4(),
                symbol: "TEST".into(),
                start_date: "2024-01-01".into(),
                end_date: "2024-12-31".into(),
                initial_capital: 10_000.0,
                parameters: serde_json::json!({}),
            },
            param_a: ParamRange {
                name: "fast_window".into(),
                values: vec![5.0, 10.0, 20.0, 40.0],
            },
            param_b: None,
            target_metric: "sharpe".into(),
        };
        let result = ParamSensitivityEngine::run(&cfg, &prices, &momentum_signals_parametric);
        assert_eq!(result.metric_grid.len(), 4);
        assert_eq!(result.metric_grid[0].len(), 1);
    }

    #[test]
    fn param_sensitivity_2d_runs() {
        let prices: Vec<f64> = (0..300).map(|i| 100.0 + (i as f64 * 0.05).sin() * 5.0).collect();
        let cfg = ParamSensitivityConfig {
            base_config: BacktestConfig {
                strategy_id: Uuid::new_v4(),
                symbol: "TEST".into(),
                start_date: "2024-01-01".into(),
                end_date: "2024-12-31".into(),
                initial_capital: 10_000.0,
                parameters: serde_json::json!({}),
            },
            param_a: ParamRange {
                name: "fast_window".into(),
                values: vec![5.0, 10.0, 20.0],
            },
            param_b: Some(ParamRange {
                name: "slow_window".into(),
                values: vec![30.0, 50.0, 100.0],
            }),
            target_metric: "sharpe".into(),
        };
        let result = ParamSensitivityEngine::run(&cfg, &prices, &momentum_signals_parametric);
        assert_eq!(result.metric_grid.len(), 3);
        assert_eq!(result.metric_grid[0].len(), 3);
        assert!(result.robustness_score >= 0.0 && result.robustness_score <= 1.0);
    }
}
