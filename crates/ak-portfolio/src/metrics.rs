use serde::{Deserialize, Serialize};

/// Portfolio performance metrics — institutional standard ratios.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioMetrics {
    pub sharpe_ratio: f64,
    pub sortino_ratio: f64,
    pub calmar_ratio: f64,
    pub alpha: f64,
    pub beta: f64,
    pub treynor_ratio: f64,
    pub information_ratio: f64,
    pub total_return: f64,
    pub annualized_return: f64,
    pub max_drawdown: f64,
    pub volatility: f64,
    pub win_rate: f64,
    pub profit_factor: f64,
}

pub struct MetricsCalculator;

impl MetricsCalculator {
    pub fn compute(
        returns: &[f64],
        benchmark_returns: &[f64],
        risk_free_rate: f64,
        periods_per_year: f64,
    ) -> PortfolioMetrics {
        let n = returns.len();
        if n == 0 {
            return Self::empty();
        }

        let mean = returns.iter().sum::<f64>() / n as f64;
        let variance = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / n as f64;
        let volatility = variance.sqrt() * periods_per_year.sqrt();

        let downside: Vec<f64> = returns
            .iter()
            .filter(|&&r| r < 0.0)
            .map(|r| r.powi(2))
            .collect();
        let downside_dev = if downside.is_empty() {
            0.0
        } else {
            (downside.iter().sum::<f64>() / downside.len() as f64).sqrt() * periods_per_year.sqrt()
        };

        let excess_return = mean * periods_per_year - risk_free_rate;
        let sharpe = if volatility > 0.0 {
            excess_return / volatility
        } else {
            0.0
        };

        let sortino = if downside_dev > 0.0 {
            excess_return / downside_dev
        } else {
            0.0
        };

        let cumulative: Vec<f64> = returns
            .iter()
            .scan(1.0_f64, |acc, &r| {
                *acc *= 1.0 + r;
                Some(*acc)
            })
            .collect();

        let max_drawdown = Self::max_drawdown(&cumulative);
        let annualized_return = mean * periods_per_year;
        let calmar = if max_drawdown.abs() > 1e-10 {
            annualized_return / max_drawdown.abs()
        } else {
            0.0
        };

        let (beta, alpha) = Self::capm(returns, benchmark_returns, risk_free_rate, periods_per_year);
        let treynor = if beta.abs() > 1e-10 {
            excess_return / beta
        } else {
            0.0
        };

        let tracking_error = Self::tracking_error(returns, benchmark_returns, periods_per_year);
        let active_return = annualized_return
            - benchmark_returns.iter().sum::<f64>() / benchmark_returns.len().max(1) as f64
                * periods_per_year;
        let information_ratio = if tracking_error > 1e-10 {
            active_return / tracking_error
        } else {
            0.0
        };

        let total_return = cumulative.last().copied().unwrap_or(1.0) - 1.0;
        let wins = returns.iter().filter(|&&r| r > 0.0).count();
        let win_rate = wins as f64 / n as f64;

        let gross_profit: f64 = returns.iter().filter(|&&r| r > 0.0).sum();
        let gross_loss: f64 = returns.iter().filter(|&&r| r < 0.0).map(|r| r.abs()).sum();
        let profit_factor = if gross_loss > 1e-10 {
            gross_profit / gross_loss
        } else {
            f64::INFINITY
        };

        PortfolioMetrics {
            sharpe_ratio: sharpe,
            sortino_ratio: sortino,
            calmar_ratio: calmar,
            alpha,
            beta,
            treynor_ratio: treynor,
            information_ratio,
            total_return,
            annualized_return,
            max_drawdown,
            volatility,
            win_rate,
            profit_factor,
        }
    }

    fn max_drawdown(cumulative: &[f64]) -> f64 {
        let mut peak = cumulative.first().copied().unwrap_or(1.0);
        let mut max_dd = 0.0_f64;
        for &value in cumulative {
            if value > peak {
                peak = value;
            }
            let dd = (peak - value) / peak;
            if dd > max_dd {
                max_dd = dd;
            }
        }
        max_dd
    }

    fn capm(
        returns: &[f64],
        benchmark: &[f64],
        risk_free: f64,
        periods_per_year: f64,
    ) -> (f64, f64) {
        let n = returns.len().min(benchmark.len());
        if n < 2 {
            return (0.0, 0.0);
        }

        let rf_per_period = risk_free / periods_per_year;
        let excess: Vec<(f64, f64)> = returns[..n]
            .iter()
            .zip(&benchmark[..n])
            .map(|(&r, &b)| (r - rf_per_period, b - rf_per_period))
            .collect();

        let mean_excess = excess.iter().map(|(r, _)| r).sum::<f64>() / n as f64;
        let mean_bench = excess.iter().map(|(_, b)| b).sum::<f64>() / n as f64;

        let cov = excess
            .iter()
            .map(|(r, b)| (r - mean_excess) * (b - mean_bench))
            .sum::<f64>()
            / (n - 1) as f64;
        let var_bench = excess
            .iter()
            .map(|(_, b)| (b - mean_bench).powi(2))
            .sum::<f64>()
            / (n - 1) as f64;

        let beta = if var_bench > 1e-10 { cov / var_bench } else { 0.0 };
        let alpha = (mean_excess - beta * mean_bench) * periods_per_year;
        (beta, alpha)
    }

    fn tracking_error(returns: &[f64], benchmark: &[f64], periods_per_year: f64) -> f64 {
        let n = returns.len().min(benchmark.len());
        if n < 2 {
            return 0.0;
        }
        let diffs: Vec<f64> = returns[..n]
            .iter()
            .zip(&benchmark[..n])
            .map(|(r, b)| r - b)
            .collect();
        let mean = diffs.iter().sum::<f64>() / n as f64;
        let var = diffs.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
        var.sqrt() * periods_per_year.sqrt()
    }

    fn empty() -> PortfolioMetrics {
        PortfolioMetrics {
            sharpe_ratio: 0.0,
            sortino_ratio: 0.0,
            calmar_ratio: 0.0,
            alpha: 0.0,
            beta: 0.0,
            treynor_ratio: 0.0,
            information_ratio: 0.0,
            total_return: 0.0,
            annualized_return: 0.0,
            max_drawdown: 0.0,
            volatility: 0.0,
            win_rate: 0.0,
            profit_factor: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_sharpe_for_positive_returns() {
        let returns: Vec<f64> = (0..252).map(|i| 0.001 + (i as f64 * 0.00001)).collect();
        let benchmark = vec![0.0005; 252];
        let metrics = MetricsCalculator::compute(&returns, &benchmark, 0.05, 252.0);
        assert!(metrics.sharpe_ratio > 0.0);
        assert!(metrics.win_rate > 0.5);
    }
}
