use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::backtest::{BacktestConfig, BacktestResult};
use crate::tick_replay::{TickReplayer, ReplayTick};
use crate::execution_sim::ExecutionModel;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiAssetBacktestRequest {
    pub strategy_id: Uuid,
    pub symbols: Vec<String>,
    pub weights: Vec<f64>,
    pub initial_capital: f64,
    pub risk_pct: f64,
    pub ticks_per_bar: usize,
    pub execution: ExecutionModel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioBacktestResult {
    pub per_symbol: Vec<SymbolBacktestResult>,
    pub combined_equity: Vec<crate::backtest::EquityPoint>,
    pub portfolio_return: f64,
    pub portfolio_sharpe: f64,
    pub portfolio_max_drawdown: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolBacktestResult {
    pub symbol: String,
    pub weight: f64,
    pub result: BacktestResult,
}

pub struct PortfolioBacktester;

impl PortfolioBacktester {
    pub fn run(
        request: &MultiAssetBacktestRequest,
        tick_data: &[(String, Vec<ReplayTick>)],
        signal_fn: impl Fn(&str, &[crate::tick_replay::TickReplayBar]) -> Vec<i8>,
    ) -> PortfolioBacktestResult {
        let n = request.symbols.len();
        let weights: Vec<f64> = if request.weights.len() == n {
            let sum: f64 = request.weights.iter().sum();
            request.weights.iter().map(|w| w / sum.max(1e-10)).collect()
        } else {
            vec![1.0 / n as f64; n]
        };

        let mut per_symbol = Vec::new();
        let mut combined_equity: Vec<f64> = Vec::new();

        for (i, (symbol, ticks)) in tick_data.iter().enumerate() {
            let weight = weights.get(i).copied().unwrap_or(1.0 / n as f64);
            let replay = TickReplayer::aggregate_bars(ticks, request.ticks_per_bar);
            let signals = signal_fn(symbol, &replay.bars);
            let capital = request.initial_capital * weight;
            let config = BacktestConfig {
                strategy_id: request.strategy_id,
                symbol: symbol.clone(),
                start_date: String::new(),
                end_date: String::new(),
                initial_capital: capital,
                parameters: serde_json::json!({}),
            };
            let _ = config;
            let result = TickReplayer::replay_signals(
                &replay.bars,
                &signals,
                capital,
                &request.execution,
                request.risk_pct,
            );
            for (j, pt) in result.equity_curve.iter().enumerate() {
                if combined_equity.len() <= j {
                    combined_equity.push(0.0);
                }
                combined_equity[j] += pt.equity;
            }
            per_symbol.push(SymbolBacktestResult {
                symbol: symbol.clone(),
                weight,
                result,
            });
        }

        let combined_curve: Vec<crate::backtest::EquityPoint> = combined_equity
            .iter()
            .enumerate()
            .map(|(i, &eq)| crate::backtest::EquityPoint {
                date: format!("bar_{i}"),
                equity: eq,
            })
            .collect();

        let returns: Vec<f64> = combined_curve
            .windows(2)
            .map(|w| (w[1].equity - w[0].equity) / w[0].equity.max(1e-10))
            .collect();
        let mean = if !returns.is_empty() {
            returns.iter().sum::<f64>() / returns.len() as f64
        } else {
            0.0
        };
        let std = if returns.len() > 1 {
            let var =
                returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (returns.len() - 1) as f64;
            var.sqrt() * 252.0_f64.sqrt()
        } else {
            1.0
        };
        let sharpe = if std > 0.0 { mean * 252.0 / std } else { 0.0 };
        let initial = request.initial_capital;
        let final_eq = combined_equity.last().copied().unwrap_or(initial);
        let mut peak = initial;
        let mut max_dd = 0.0;
        for &eq in &combined_equity {
            if eq > peak {
                peak = eq;
            }
            let dd = if peak > 0.0 { (peak - eq) / peak } else { 0.0 };
            if dd > max_dd {
                max_dd = dd;
            }
        }

        PortfolioBacktestResult {
            per_symbol,
            combined_equity: combined_curve,
            portfolio_return: final_eq / initial - 1.0,
            portfolio_sharpe: sharpe,
            portfolio_max_drawdown: max_dd,
        }
    }
}
