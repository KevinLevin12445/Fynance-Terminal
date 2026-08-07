use serde::{Deserialize, Serialize};

use crate::metrics::MetricsCalculator;
use crate::metrics::PortfolioMetrics;
use ak_risk::var::VarEngine;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiAssetPortfolioRequest {
    pub symbols: Vec<String>,
    pub weights: Vec<f64>,
    pub returns_by_symbol: Vec<Vec<f64>>,
    pub benchmark_returns: Vec<f64>,
    pub risk_free_rate: f64,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiAssetPortfolioResult {
    pub portfolio_metrics: PortfolioMetrics,
    pub per_symbol_metrics: Vec<SymbolMetrics>,
    pub portfolio_var: f64,
    pub portfolio_cvar: f64,
    pub risk_contributions: Vec<RiskContribution>,
    pub correlation_matrix: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolMetrics {
    pub symbol: String,
    pub weight: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskContribution {
    pub symbol: String,
    pub weight: f64,
    pub contribution_pct: f64,
}

pub struct MultiAssetAnalyzer;

impl MultiAssetAnalyzer {
    pub fn analyze(req: &MultiAssetPortfolioRequest) -> MultiAssetPortfolioResult {
        let n = req.symbols.len();
        let weights: Vec<f64> = if req.weights.len() == n {
            let sum: f64 = req.weights.iter().sum();
            req.weights.iter().map(|w| w / sum.max(1e-10)).collect()
        } else {
            vec![1.0 / n as f64; n]
        };

        let min_len = req
            .returns_by_symbol
            .iter()
            .map(|r| r.len())
            .min()
            .unwrap_or(0);
        let portfolio_returns: Vec<f64> = (0..min_len)
            .map(|i| {
                req.returns_by_symbol
                    .iter()
                    .zip(weights.iter())
                    .map(|(rets, w)| rets.get(i).copied().unwrap_or(0.0) * w)
                    .sum()
            })
            .collect();

        let portfolio_metrics = MetricsCalculator::compute(
            &portfolio_returns,
            &req.benchmark_returns,
            req.risk_free_rate,
            252.0,
        );

        let var_result = VarEngine::historical(&portfolio_returns, req.confidence);
        let cvar = var_result.cvar;

        let correlation_matrix = compute_correlation(&req.returns_by_symbol);
        let risk_contributions =
            compute_risk_contributions(&req.symbols, &weights, &req.returns_by_symbol);

        let per_symbol_metrics: Vec<SymbolMetrics> = req
            .symbols
            .iter()
            .zip(weights.iter())
            .zip(req.returns_by_symbol.iter())
            .map(|((sym, w), rets)| {
                let m = MetricsCalculator::compute(rets, &req.benchmark_returns, req.risk_free_rate, 252.0);
                SymbolMetrics {
                    symbol: sym.clone(),
                    weight: *w,
                    sharpe_ratio: m.sharpe_ratio,
                    max_drawdown: m.max_drawdown,
                }
            })
            .collect();

        MultiAssetPortfolioResult {
            portfolio_metrics,
            per_symbol_metrics,
            portfolio_var: var_result.var,
            portfolio_cvar: cvar,
            risk_contributions,
            correlation_matrix,
        }
    }
}

fn compute_correlation(series: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = series.len();
    let mut matrix = vec![vec![0.0; n]; n];
    for i in 0..n {
        matrix[i][i] = 1.0;
        for j in (i + 1)..n {
            let c = pearson(&series[i], &series[j]);
            matrix[i][j] = c;
            matrix[j][i] = c;
        }
    }
    matrix
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    if n < 2 {
        return 0.0;
    }
    let mean_a: f64 = a.iter().take(n).sum::<f64>() / n as f64;
    let mean_b: f64 = b.iter().take(n).sum::<f64>() / n as f64;
    let mut num = 0.0;
    let mut den_a = 0.0;
    let mut den_b = 0.0;
    for i in 0..n {
        let da = a[i] - mean_a;
        let db = b[i] - mean_b;
        num += da * db;
        den_a += da * da;
        den_b += db * db;
    }
    let den = (den_a * den_b).sqrt();
    if den > 0.0 { num / den } else { 0.0 }
}

fn compute_risk_contributions(
    symbols: &[String],
    weights: &[f64],
    returns: &[Vec<f64>],
) -> Vec<RiskContribution> {
    let n = weights.len();
    let min_len = returns.iter().map(|r| r.len()).min().unwrap_or(0);
    let mut vols = vec![0.0; n];
    for (i, rets) in returns.iter().enumerate() {
        let slice = &rets[..min_len.min(rets.len())];
        let mean: f64 = slice.iter().sum::<f64>() / slice.len().max(1) as f64;
        let var: f64 = slice.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / slice.len().max(1) as f64;
        vols[i] = var.sqrt();
    }
    let total: f64 = weights.iter().zip(vols.iter()).map(|(w, v)| w * v).sum();
    weights
        .iter()
        .zip(vols.iter())
        .enumerate()
        .map(|(i, (w, v))| RiskContribution {
            symbol: symbols.get(i).cloned().unwrap_or_default(),
            weight: *w,
            contribution_pct: if total > 0.0 { w * v / total * 100.0 } else { 0.0 },
        })
        .collect()
}
