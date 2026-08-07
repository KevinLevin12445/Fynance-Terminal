use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestConfig {
    pub strategy_id: Uuid,
    pub symbol: String,
    pub start_date: String,
    pub end_date: String,
    pub initial_capital: f64,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestResult {
    pub run_id: Uuid,
    pub strategy_id: Uuid,
    pub metrics: BacktestMetrics,
    pub equity_curve: Vec<EquityPoint>,
    pub trades: Vec<TradeRecord>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestMetrics {
    pub total_return: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown: f64,
    pub win_rate: f64,
    pub profit_factor: f64,
    pub total_trades: u32,
    pub avg_trade_pnl: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquityPoint {
    pub date: String,
    pub equity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeRecord {
    pub entry_date: String,
    pub exit_date: String,
    pub side: String,
    pub entry_price: f64,
    pub exit_price: f64,
    pub quantity: f64,
    pub pnl: f64,
}

pub struct BacktestRunner;

impl BacktestRunner {
    pub fn run_local(config: &BacktestConfig, prices: &[f64], signals: &[i8]) -> BacktestResult {
        let mut equity = config.initial_capital;
        let mut peak = equity;
        let mut max_dd = 0.0_f64;
        let mut trades = Vec::new();
        let mut equity_curve = Vec::new();
        let mut position: Option<(f64, usize)> = None;
        let mut wins = 0_u32;
        let mut total_trades = 0_u32;
        let mut gross_profit = 0.0_f64;
        let mut gross_loss = 0.0_f64;

        for (i, &signal) in signals.iter().enumerate() {
            let price = prices.get(i).copied().unwrap_or(0.0);

            if signal == 1 && position.is_none() {
                position = Some((price, i));
            } else if signal == -1 {
                if let Some((entry, entry_idx)) = position.take() {
                    let pnl = price - entry;
                    equity += pnl * (equity * 0.01 / entry);
                    total_trades += 1;
                    if pnl > 0.0 {
                        wins += 1;
                        gross_profit += pnl;
                    } else {
                        gross_loss += pnl.abs();
                    }
                    trades.push(TradeRecord {
                        entry_date: format!("bar_{}", entry_idx),
                        exit_date: format!("bar_{}", i),
                        side: "long".into(),
                        entry_price: entry,
                        exit_price: price,
                        quantity: equity * 0.01 / entry,
                        pnl,
                    });
                }
            }

            if equity > peak {
                peak = equity;
            }
            let dd = (peak - equity) / peak;
            if dd > max_dd {
                max_dd = dd;
            }

            equity_curve.push(EquityPoint {
                date: format!("bar_{}", i),
                equity,
            });
        }

        let returns: Vec<f64> = equity_curve
            .windows(2)
            .map(|w| (w[1].equity - w[0].equity) / w[0].equity)
            .collect();
        let mean = if !returns.is_empty() {
            returns.iter().sum::<f64>() / returns.len() as f64
        } else {
            0.0
        };
        let std = if returns.len() > 1 {
            let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (returns.len() - 1) as f64;
            var.sqrt() * 252.0_f64.sqrt()
        } else {
            1.0
        };
        let sharpe = if std > 0.0 { mean * 252.0 / std } else { 0.0 };

        BacktestResult {
            run_id: Uuid::new_v4(),
            strategy_id: config.strategy_id,
            metrics: BacktestMetrics {
                total_return: equity / config.initial_capital - 1.0,
                sharpe_ratio: sharpe,
                max_drawdown: max_dd,
                win_rate: if total_trades > 0 { wins as f64 / total_trades as f64 } else { 0.0 },
                profit_factor: if gross_loss > 0.0 { gross_profit / gross_loss } else { 0.0 },
                total_trades,
                avg_trade_pnl: if total_trades > 0 {
                    trades.iter().map(|t| t.pnl).sum::<f64>() / total_trades as f64
                } else {
                    0.0
                },
            },
            equity_curve,
            trades,
            status: "completed".into(),
        }
    }
}
