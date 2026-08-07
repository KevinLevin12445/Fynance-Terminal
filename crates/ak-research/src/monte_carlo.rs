/// Monte Carlo simulation engine — institutional grade.
///
/// Supports:
///  - Bootstrapped returns (non-parametric)
///  - Geometric Brownian Motion (parametric)
///  - Percentile bands for equity curves
///  - Drawdown distribution
///  - Ruin probability
use rand::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── Config ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonteCarloConfig {
    pub run_id: Option<Uuid>,
    pub method: MonteCarloMethod,
    pub n_simulations: u32,
    pub n_periods: u32,
    pub initial_capital: f64,
    pub risk_of_ruin_threshold: f64, // e.g. 0.5 = 50% drawdown = ruin
}

impl Default for MonteCarloConfig {
    fn default() -> Self {
        Self {
            run_id: None,
            method: MonteCarloMethod::Bootstrap,
            n_simulations: 1000,
            n_periods: 252,
            initial_capital: 100_000.0,
            risk_of_ruin_threshold: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MonteCarloMethod {
    Bootstrap,
    Gbm,
}

// ── Output ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonteCarloResult {
    pub run_id: Uuid,
    pub n_simulations: u32,
    pub n_periods: u32,
    pub method: String,
    /// Percentile equity paths: p5, p25, p50, p75, p95 (length = n_periods+1 each)
    pub equity_percentiles: EquityPercentiles,
    /// Terminal equity distribution
    pub terminal: TerminalDistribution,
    /// Drawdown statistics across all simulations
    pub drawdown: DrawdownStats,
    pub risk_of_ruin_pct: f64,
    pub sharpe_mean: f64,
    pub sharpe_std: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquityPercentiles {
    pub p5: Vec<f64>,
    pub p25: Vec<f64>,
    pub p50: Vec<f64>,
    pub p75: Vec<f64>,
    pub p95: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalDistribution {
    pub min: f64,
    pub p5: f64,
    pub p25: f64,
    pub median: f64,
    pub mean: f64,
    pub p75: f64,
    pub p95: f64,
    pub max: f64,
    pub std_dev: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawdownStats {
    pub mean_max_dd: f64,
    pub median_max_dd: f64,
    pub p95_max_dd: f64,
    pub worst_dd: f64,
}

// ── Engine ───────────────────────────────────────────────────────────────────

pub struct MonteCarloEngine;

impl MonteCarloEngine {
    /// Run Monte Carlo from a slice of historical period returns.
    pub fn run(config: &MonteCarloConfig, historical_returns: &[f64]) -> MonteCarloResult {
        let mut rng = rand::thread_rng();
        let n = config.n_simulations as usize;
        let t = config.n_periods as usize;
        let init = config.initial_capital;
        let ruin_thresh = config.risk_of_ruin_threshold;

        // Compute GBM parameters from historical returns
        let mean_r = if !historical_returns.is_empty() {
            historical_returns.iter().sum::<f64>() / historical_returns.len() as f64
        } else {
            0.0005
        };
        let std_r = if historical_returns.len() > 1 {
            let var = historical_returns.iter()
                .map(|r| (r - mean_r).powi(2))
                .sum::<f64>() / (historical_returns.len() - 1) as f64;
            var.sqrt().max(1e-10)
        } else {
            0.01
        };

        // Storage: n_simulations × (n_periods+1) equity paths
        // We don't store all paths (memory); instead compute percentiles per-period.
        let mut period_equities: Vec<Vec<f64>> = vec![vec![0.0; n]; t + 1];
        let mut terminal_equities = vec![0.0_f64; n];
        let mut max_drawdowns = vec![0.0_f64; n];
        let mut sharpes = vec![0.0_f64; n];
        let mut ruin_count = 0_u32;

        let normal = rand_distr::Normal::new(mean_r, std_r)
            .unwrap_or_else(|_| rand_distr::Normal::new(0.0, 0.01).unwrap());

        for sim in 0..n {
            let mut equity = init;
            let mut peak = equity;
            let mut max_dd = 0.0_f64;
            let mut sim_returns = Vec::with_capacity(t);
            period_equities[0][sim] = equity;

            for period in 0..t {
                let r = match config.method {
                    MonteCarloMethod::Bootstrap => {
                        if historical_returns.is_empty() {
                            normal.sample(&mut rng)
                        } else {
                            let idx = rng.gen_range(0..historical_returns.len());
                            historical_returns[idx]
                        }
                    }
                    MonteCarloMethod::Gbm => normal.sample(&mut rng),
                };

                equity *= 1.0 + r;
                equity = equity.max(0.0);
                sim_returns.push(r);
                period_equities[period + 1][sim] = equity;

                if equity > peak { peak = equity; }
                let dd = if peak > 0.0 { (peak - equity) / peak } else { 0.0 };
                if dd > max_dd { max_dd = dd; }
            }

            terminal_equities[sim] = equity;
            max_drawdowns[sim] = max_dd;

            if max_dd >= ruin_thresh { ruin_count += 1; }

            // Annualized Sharpe per simulation
            if !sim_returns.is_empty() {
                let mean_s = sim_returns.iter().sum::<f64>() / sim_returns.len() as f64;
                let var_s = sim_returns.iter().map(|r| (r - mean_s).powi(2)).sum::<f64>()
                    / sim_returns.len().max(2) as f64;
                let std_s = var_s.sqrt().max(1e-10);
                sharpes[sim] = mean_s * (252.0_f64).sqrt() / std_s;
            }
        }

        // ── Compute percentile bands ──────────────────────────────────────────

        let p5 = Self::percentile_path(&period_equities, 0.05);
        let p25 = Self::percentile_path(&period_equities, 0.25);
        let p50 = Self::percentile_path(&period_equities, 0.50);
        let p75 = Self::percentile_path(&period_equities, 0.75);
        let p95 = Self::percentile_path(&period_equities, 0.95);

        // ── Terminal distribution ─────────────────────────────────────────────

        let mut sorted_terminal = terminal_equities.clone();
        sorted_terminal.sort_by(|a, b| a.total_cmp(b));

        let terminal_mean = sorted_terminal.iter().sum::<f64>() / n as f64;
        let terminal_var = sorted_terminal.iter()
            .map(|v| (v - terminal_mean).powi(2))
            .sum::<f64>() / n as f64;

        // ── Drawdown distribution ─────────────────────────────────────────────

        let mut sorted_dd = max_drawdowns.clone();
        sorted_dd.sort_by(|a, b| a.total_cmp(b));

        // ── Sharpe statistics ─────────────────────────────────────────────────

        let sharpe_mean = sharpes.iter().sum::<f64>() / n as f64;
        let sharpe_var = sharpes.iter().map(|s| (s - sharpe_mean).powi(2)).sum::<f64>() / n as f64;

        MonteCarloResult {
            run_id: config.run_id.unwrap_or_else(Uuid::new_v4),
            n_simulations: config.n_simulations,
            n_periods: config.n_periods,
            method: match config.method { MonteCarloMethod::Bootstrap => "bootstrap", MonteCarloMethod::Gbm => "gbm" }.into(),
            equity_percentiles: EquityPercentiles { p5, p25, p50, p75, p95 },
            terminal: TerminalDistribution {
                min: sorted_terminal.first().copied().unwrap_or(0.0),
                p5: Self::percentile_sorted(&sorted_terminal, 0.05),
                p25: Self::percentile_sorted(&sorted_terminal, 0.25),
                median: Self::percentile_sorted(&sorted_terminal, 0.50),
                mean: terminal_mean,
                p75: Self::percentile_sorted(&sorted_terminal, 0.75),
                p95: Self::percentile_sorted(&sorted_terminal, 0.95),
                max: sorted_terminal.last().copied().unwrap_or(0.0),
                std_dev: terminal_var.sqrt(),
            },
            drawdown: DrawdownStats {
                mean_max_dd: sorted_dd.iter().sum::<f64>() / n as f64,
                median_max_dd: Self::percentile_sorted(&sorted_dd, 0.50),
                p95_max_dd: Self::percentile_sorted(&sorted_dd, 0.95),
                worst_dd: sorted_dd.last().copied().unwrap_or(0.0),
            },
            risk_of_ruin_pct: ruin_count as f64 / n as f64 * 100.0,
            sharpe_mean,
            sharpe_std: sharpe_var.sqrt(),
        }
    }

    fn percentile_path(all: &[Vec<f64>], p: f64) -> Vec<f64> {
        all.iter()
            .map(|period_vals| {
                let mut v = period_vals.clone();
                v.sort_by(|a, b| a.total_cmp(b));
                Self::percentile_sorted(&v, p)
            })
            .collect()
    }

    fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
        if sorted.is_empty() { return 0.0; }
        let idx = (p * (sorted.len() - 1) as f64).round() as usize;
        sorted[idx.min(sorted.len() - 1)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monte_carlo_bootstrap_produces_valid_result() {
        let returns: Vec<f64> = (0..200).map(|i| if i % 3 == 0 { 0.01 } else { -0.005 }).collect();
        let cfg = MonteCarloConfig {
            n_simulations: 100,
            n_periods: 50,
            initial_capital: 10_000.0,
            risk_of_ruin_threshold: 0.5,
            ..Default::default()
        };
        let result = MonteCarloEngine::run(&cfg, &returns);
        assert_eq!(result.equity_percentiles.p50.len(), 51);
        assert!(result.terminal.median > 0.0);
        assert!(result.risk_of_ruin_pct >= 0.0 && result.risk_of_ruin_pct <= 100.0);
    }

    #[test]
    fn monte_carlo_gbm_produces_valid_result() {
        let returns: Vec<f64> = (0..100).map(|i| 0.001 * i as f64 - 0.05).collect();
        let cfg = MonteCarloConfig {
            method: MonteCarloMethod::Gbm,
            n_simulations: 50,
            n_periods: 30,
            initial_capital: 50_000.0,
            ..Default::default()
        };
        let result = MonteCarloEngine::run(&cfg, &returns);
        assert_eq!(result.method, "gbm");
        assert!(result.drawdown.worst_dd >= 0.0 && result.drawdown.worst_dd <= 1.0);
    }
}
