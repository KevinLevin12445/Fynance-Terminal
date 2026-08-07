use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::backtest::{BacktestConfig, BacktestRunner};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalkForwardConfig {
    pub strategy_id: Uuid,
    pub symbol: String,
    pub in_sample_days: u32,
    pub out_sample_days: u32,
    pub folds: u32,
    pub initial_capital: f64,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalkForwardFold {
    pub fold: u32,
    pub in_sample_metrics: FoldMetrics,
    pub out_sample_metrics: FoldMetrics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoldMetrics {
    pub sharpe_ratio: f64,
    pub win_rate: f64,
    pub max_drawdown: f64,
    pub total_return: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalkForwardResult {
    pub run_id: Uuid,
    pub folds: Vec<WalkForwardFold>,
    pub aggregate_oos_sharpe: f64,
    pub aggregate_oos_win_rate: f64,
}

pub struct WalkForwardValidator;

impl WalkForwardValidator {
    pub fn run(config: &WalkForwardConfig, prices: &[f64], signals: &[i8]) -> WalkForwardResult {
        let window = (config.in_sample_days + config.out_sample_days) as usize;
        let mut folds = Vec::new();

        for fold in 0..config.folds {
            let start = fold as usize * config.out_sample_days as usize;
            if start + window > prices.len() {
                break;
            }

            let is_end = start + config.in_sample_days as usize;
            let oos_end = start + window;

            let is_prices = &prices[start..is_end];
            let is_signals = &signals[start..is_end];
            let oos_prices = &prices[is_end..oos_end];
            let oos_signals = &signals[is_end..oos_end];

            let bt_config = BacktestConfig {
                strategy_id: config.strategy_id,
                symbol: config.symbol.clone(),
                start_date: format!("fold_{}_is", fold),
                end_date: format!("fold_{}_is_end", fold),
                initial_capital: config.initial_capital,
                parameters: config.parameters.clone(),
            };

            let is_result = BacktestRunner::run_local(&bt_config, is_prices, is_signals);

            let oos_config = BacktestConfig {
                start_date: format!("fold_{}_oos", fold),
                end_date: format!("fold_{}_oos_end", fold),
                ..bt_config
            };
            let oos_result = BacktestRunner::run_local(&oos_config, oos_prices, oos_signals);

            folds.push(WalkForwardFold {
                fold,
                in_sample_metrics: FoldMetrics {
                    sharpe_ratio: is_result.metrics.sharpe_ratio,
                    win_rate: is_result.metrics.win_rate,
                    max_drawdown: is_result.metrics.max_drawdown,
                    total_return: is_result.metrics.total_return,
                },
                out_sample_metrics: FoldMetrics {
                    sharpe_ratio: oos_result.metrics.sharpe_ratio,
                    win_rate: oos_result.metrics.win_rate,
                    max_drawdown: oos_result.metrics.max_drawdown,
                    total_return: oos_result.metrics.total_return,
                },
            });
        }

        let n = folds.len().max(1) as f64;
        let agg_sharpe = folds.iter().map(|f| f.out_sample_metrics.sharpe_ratio).sum::<f64>() / n;
        let agg_wr = folds.iter().map(|f| f.out_sample_metrics.win_rate).sum::<f64>() / n;

        WalkForwardResult {
            run_id: Uuid::new_v4(),
            folds,
            aggregate_oos_sharpe: agg_sharpe,
            aggregate_oos_win_rate: agg_wr,
        }
    }
}
