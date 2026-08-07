use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::execution_sim::{ExecutionModel, ExecutionSimulator};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayTick {
    pub timestamp: DateTime<Utc>,
    pub bid: f64,
    pub ask: f64,
    pub last: Option<f64>,
    pub volume: f64,
    pub flags: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickReplayBar {
    pub timestamp: DateTime<Utc>,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub spread_bps: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickReplayResult {
    pub bars: Vec<TickReplayBar>,
    pub tick_count: usize,
    pub avg_spread_bps: f64,
}

pub struct TickReplayer;

impl TickReplayer {
    pub fn from_mt5_json(raw: &[serde_json::Value]) -> Vec<ReplayTick> {
        raw.iter()
            .filter_map(|t| {
                let bid = t["bid"].as_f64()?;
                let ask = t["ask"].as_f64()?;
                let ts = t["time"]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(Utc::now);
                Some(ReplayTick {
                    timestamp: ts,
                    bid,
                    ask,
                    last: t["last"].as_f64(),
                    volume: t["volume"].as_f64().unwrap_or(1.0),
                    flags: t["flags"].as_u64().unwrap_or(0) as u32,
                })
            })
            .collect()
    }

    pub fn aggregate_bars(ticks: &[ReplayTick], ticks_per_bar: usize) -> TickReplayResult {
        if ticks.is_empty() {
            return TickReplayResult {
                bars: vec![],
                tick_count: 0,
                avg_spread_bps: 0.0,
            };
        }

        let mut bars = Vec::new();
        let mut spread_sum = 0.0;

        for chunk in ticks.chunks(ticks_per_bar.max(1)) {
            let first = &chunk[0];
            let last = chunk.last().unwrap();
            let mid_first = (first.bid + first.ask) / 2.0;
            let mut high = mid_first;
            let mut low = mid_first;
            let mut vol = 0.0;

            for t in chunk {
                let mid = (t.bid + t.ask) / 2.0;
                high = high.max(mid);
                low = low.min(mid);
                vol += t.volume;
                let spread_bps = if mid > 0.0 { (t.ask - t.bid) / mid * 10_000.0 } else { 0.0 };
                spread_sum += spread_bps;
            }

            let close_mid = (last.bid + last.ask) / 2.0;
            let avg_mid = (mid_first + close_mid) / 2.0;
            let spread_bps = if avg_mid > 0.0 {
                (last.ask - last.bid) / avg_mid * 10_000.0
            } else {
                0.0
            };

            bars.push(TickReplayBar {
                timestamp: last.timestamp,
                open: mid_first,
                high,
                low,
                close: close_mid,
                volume: vol,
                spread_bps,
            });
        }

        TickReplayResult {
            tick_count: ticks.len(),
            avg_spread_bps: spread_sum / ticks.len() as f64,
            bars,
        }
    }

    pub fn replay_signals(
        bars: &[TickReplayBar],
        signals: &[i8],
        initial_capital: f64,
        model: &ExecutionModel,
        risk_pct: f64,
    ) -> crate::backtest::BacktestResult {
        use crate::backtest::{BacktestMetrics, BacktestResult, EquityPoint, TradeRecord};
        use uuid::Uuid;

        let mut equity = initial_capital;
        let mut peak = equity;
        let mut max_dd = 0.0_f64;
        let mut trades = Vec::new();
        let mut equity_curve = Vec::new();
        let mut position: Option<(f64, f64, usize)> = None;
        let mut wins = 0_u32;
        let mut total_trades = 0_u32;
        let mut gross_profit = 0.0_f64;
        let mut gross_loss = 0.0_f64;

        for (i, bar) in bars.iter().enumerate() {
            let signal = signals.get(i).copied().unwrap_or(0);
            let mid = bar.close;

            if signal == 1 && position.is_none() {
                let risk_amount = equity * risk_pct / 100.0;
                let qty = risk_amount / mid;
                let fill = ExecutionSimulator::simulate_entry(
                    model,
                    1,
                    mid,
                    qty,
                    Some(bar.spread_bps),
                );
                position = Some((fill.price, fill.quantity, i));
                equity -= fill.commission + fill.spread_cost + fill.slippage_cost;
            } else if signal == -1 {
                if let Some((entry, qty, entry_idx)) = position.take() {
                    let fill = ExecutionSimulator::simulate_exit(
                        model,
                        1,
                        mid,
                        qty,
                        1.0,
                        Some(bar.spread_bps),
                    );
                    let pnl = (fill.price - entry) * qty
                        - fill.commission
                        - fill.spread_cost
                        - fill.slippage_cost
                        - fill.swap_cost;
                    equity += pnl;
                    total_trades += 1;
                    if pnl > 0.0 {
                        wins += 1;
                        gross_profit += pnl;
                    } else {
                        gross_loss += pnl.abs();
                    }
                    trades.push(TradeRecord {
                        entry_date: format!("bar_{entry_idx}"),
                        exit_date: format!("bar_{i}"),
                        side: "long".into(),
                        entry_price: entry,
                        exit_price: fill.price,
                        quantity: qty,
                        pnl,
                    });
                }
            }

            if equity > peak {
                peak = equity;
            }
            let dd = if peak > 0.0 { (peak - equity) / peak } else { 0.0 };
            if dd > max_dd {
                max_dd = dd;
            }
            equity_curve.push(EquityPoint {
                date: bar.timestamp.to_rfc3339(),
                equity,
            });
        }

        let returns: Vec<f64> = equity_curve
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

        BacktestResult {
            run_id: Uuid::new_v4(),
            strategy_id: Uuid::nil(),
            metrics: BacktestMetrics {
                total_return: equity / initial_capital - 1.0,
                sharpe_ratio: sharpe,
                max_drawdown: max_dd,
                win_rate: if total_trades > 0 {
                    wins as f64 / total_trades as f64
                } else {
                    0.0
                },
                profit_factor: if gross_loss > 0.0 {
                    gross_profit / gross_loss
                } else {
                    0.0
                },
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
