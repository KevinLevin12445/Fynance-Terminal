use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

// ── Trade Line ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeLine {
    pub ticket: u64,
    pub open_time: String,
    pub close_time: String,
    pub symbol: String,
    pub order_type: String,
    pub volume: f64,
    pub open_price: f64,
    pub close_price: f64,
    pub sl: Option<f64>,
    pub tp: Option<f64>,
    pub commission: f64,
    pub swap: f64,
    pub profit: f64,
}

// ── Report Structs ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5StyleReport {
    pub report_id: Uuid,
    pub account_name: String,
    pub period_start: String,
    pub period_end: String,
    pub generated_at: String,
    pub summary: ReportSummary,
    pub trades: Vec<TradeLine>,
    pub daily_pnl: Vec<DailyPnlLine>,
    pub monthly_analytics: Vec<MonthlyAnalytics>,
    pub annual_analytics: Vec<AnnualAnalytics>,
    pub metrics: ReportMetrics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportSummary {
    pub initial_deposit: f64,
    pub balance: f64,
    pub equity: f64,
    pub total_net_profit: f64,
    pub gross_profit: f64,
    pub gross_loss: f64,
    pub profit_factor: f64,
    pub expected_payoff: f64,
    pub absolute_drawdown: f64,
    pub maximal_drawdown: f64,
    pub maximal_drawdown_pct: f64,
    pub relative_drawdown_pct: f64,
    pub total_trades: u32,
    pub sharpe_ratio: f64,
    pub sortino_ratio: f64,
    pub calmar_ratio: f64,
    pub recovery_factor: f64,
    pub net_return_pct: f64,
    pub expectancy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportMetrics {
    pub short_positions_win_pct: f64,
    pub long_positions_win_pct: f64,
    pub profit_trades_pct: f64,
    pub loss_trades_pct: f64,
    pub largest_profit_trade: f64,
    pub largest_loss_trade: f64,
    pub average_profit_trade: f64,
    pub average_loss_trade: f64,
    pub max_consecutive_wins: u32,
    pub max_consecutive_losses: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyPnlLine {
    pub date: String,
    pub trades: u32,
    pub profit: f64,
    pub balance: f64,
}

// ── Monthly / Annual Analytics ────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyAnalytics {
    pub year: i32,
    pub month: u32,
    pub label: String,
    pub net_profit: f64,
    pub trades: u32,
    pub win_rate: f64,
    pub max_drawdown_pct: f64,
    pub return_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnnualAnalytics {
    pub year: i32,
    pub net_profit: f64,
    pub trades: u32,
    pub win_rate: f64,
    pub max_drawdown_pct: f64,
    pub return_pct: f64,
    pub sharpe: f64,
    pub best_month: f64,
    pub worst_month: f64,
}

// ── Main Generator ────────────────────────────────────────────────────────────

pub fn generate_mt5_report(
    account_name: &str,
    period_start: &str,
    period_end: &str,
    trades: &[TradeLine],
    initial_deposit: f64,
) -> Mt5StyleReport {
    if trades.is_empty() {
        return Mt5StyleReport {
            report_id: Uuid::new_v4(),
            account_name: account_name.into(),
            period_start: period_start.into(),
            period_end: period_end.into(),
            generated_at: Utc::now().to_rfc3339(),
            summary: ReportSummary {
                initial_deposit, balance: initial_deposit, equity: initial_deposit,
                total_net_profit: 0.0, gross_profit: 0.0, gross_loss: 0.0,
                profit_factor: 0.0, expected_payoff: 0.0,
                absolute_drawdown: 0.0, maximal_drawdown: 0.0,
                maximal_drawdown_pct: 0.0, relative_drawdown_pct: 0.0,
                total_trades: 0, sharpe_ratio: 0.0, sortino_ratio: 0.0,
                calmar_ratio: 0.0, recovery_factor: 0.0, net_return_pct: 0.0, expectancy: 0.0,
            },
            trades: vec![],
            daily_pnl: vec![],
            monthly_analytics: vec![],
            annual_analytics: vec![],
            metrics: ReportMetrics {
                short_positions_win_pct: 0.0, long_positions_win_pct: 0.0,
                profit_trades_pct: 0.0, loss_trades_pct: 0.0,
                largest_profit_trade: 0.0, largest_loss_trade: 0.0,
                average_profit_trade: 0.0, average_loss_trade: 0.0,
                max_consecutive_wins: 0, max_consecutive_losses: 0,
            },
        };
    }

    // Sort by close time
    let mut sorted: Vec<&TradeLine> = trades.iter().collect();
    sorted.sort_by(|a, b| a.close_time.cmp(&b.close_time));

    // P&L arrays
    let profits: Vec<f64> = sorted.iter().map(|t| t.profit + t.commission + t.swap).collect();
    let gross_profit: f64 = profits.iter().filter(|&&p| p > 0.0).sum();
    let gross_loss: f64 = profits.iter().filter(|&&p| p < 0.0).map(|p| p.abs()).sum();
    let total_net: f64 = profits.iter().sum();
    let wins = profits.iter().filter(|&&p| p > 0.0).count() as u32;
    let losses = profits.iter().filter(|&&p| p < 0.0).count() as u32;
    let n = profits.len();

    let balance = initial_deposit + total_net;

    // ── Equity Curve & Drawdown ───────────────────────────────────────────────
    let mut equity_curve = vec![initial_deposit];
    let mut running = initial_deposit;
    for &p in &profits {
        running += p;
        equity_curve.push(running);
    }

    let absolute_drawdown = {
        let mut min_from_start = f64::MAX;
        let mut running2 = initial_deposit;
        for &p in &profits {
            running2 += p;
            let dd = initial_deposit - running2;
            if dd > 0.0 && dd < min_from_start { min_from_start = dd; }
        }
        if min_from_start == f64::MAX { 0.0 } else { min_from_start }
    };

    let (maximal_drawdown, maximal_drawdown_pct) = {
        let mut peak = equity_curve[0];
        let mut max_dd = 0.0_f64;
        let mut max_dd_pct = 0.0_f64;
        for &e in &equity_curve[1..] {
            if e > peak { peak = e; }
            let dd = peak - e;
            let dd_pct = if peak > 0.0 { dd / peak * 100.0 } else { 0.0 };
            if dd > max_dd { max_dd = dd; }
            if dd_pct > max_dd_pct { max_dd_pct = dd_pct; }
        }
        (max_dd, max_dd_pct)
    };

    let net_return_pct = if initial_deposit > 0.0 {
        total_net / initial_deposit * 100.0
    } else {
        0.0
    };

    // ── Sharpe Ratio (annualised, assuming daily returns from trade P&L) ──────
    let (sharpe_ratio, sortino_ratio) = compute_risk_ratios(&profits, initial_deposit);

    // ── Calmar Ratio ──────────────────────────────────────────────────────────
    let calmar_ratio = if maximal_drawdown_pct > 0.0 {
        net_return_pct / maximal_drawdown_pct
    } else {
        0.0
    };

    // ── Recovery Factor: net_profit / max_drawdown ────────────────────────────
    let recovery_factor = if maximal_drawdown > 0.0 {
        total_net / maximal_drawdown
    } else if total_net > 0.0 {
        999.0
    } else {
        0.0
    };

    // ── Expectancy: (win_rate * avg_win) - (loss_rate * avg_loss) ─────────────
    let expectancy = {
        let win_rate_f = wins as f64 / n as f64;
        let loss_rate_f = (n - wins as usize) as f64 / n as f64;
        let avg_win = if wins > 0 { gross_profit / wins as f64 } else { 0.0 };
        let avg_loss = if losses > 0 { gross_loss / losses as f64 } else { 0.0 };
        win_rate_f * avg_win - loss_rate_f * avg_loss
    };

    // ── Long / Short win rates ────────────────────────────────────────────────
    let long_trades: Vec<f64> = sorted.iter()
        .filter(|t| t.order_type == "buy" || t.order_type == "long")
        .map(|t| t.profit)
        .collect();
    let short_trades: Vec<f64> = sorted.iter()
        .filter(|t| t.order_type == "sell" || t.order_type == "short")
        .map(|t| t.profit)
        .collect();
    let long_wins = long_trades.iter().filter(|&&p| p > 0.0).count() as f64;
    let short_wins = short_trades.iter().filter(|&&p| p > 0.0).count() as f64;
    let long_win_pct = if !long_trades.is_empty() { long_wins / long_trades.len() as f64 * 100.0 } else { 0.0 };
    let short_win_pct = if !short_trades.is_empty() { short_wins / short_trades.len() as f64 * 100.0 } else { 0.0 };

    // ── Consecutive wins / losses ─────────────────────────────────────────────
    let (max_consec_wins, max_consec_losses) = {
        let mut max_w = 0u32;
        let mut max_l = 0u32;
        let mut cur_w = 0u32;
        let mut cur_l = 0u32;
        for &p in &profits {
            if p > 0.0 {
                cur_w += 1;
                cur_l = 0;
                if cur_w > max_w { max_w = cur_w; }
            } else if p < 0.0 {
                cur_l += 1;
                cur_w = 0;
                if cur_l > max_l { max_l = cur_l; }
            }
        }
        (max_w, max_l)
    };

    // ── Daily P&L ─────────────────────────────────────────────────────────────
    let daily_pnl = build_daily_pnl(&sorted, initial_deposit);

    // ── Monthly / Annual Analytics ────────────────────────────────────────────
    let monthly_analytics = build_monthly_analytics(&sorted, initial_deposit);
    let annual_analytics  = build_annual_analytics(&monthly_analytics);

    Mt5StyleReport {
        report_id: Uuid::new_v4(),
        account_name: account_name.into(),
        period_start: period_start.into(),
        period_end: period_end.into(),
        generated_at: Utc::now().to_rfc3339(),
        summary: ReportSummary {
            initial_deposit,
            balance,
            equity: balance,
            total_net_profit: total_net,
            gross_profit,
            gross_loss,
            profit_factor: if gross_loss > 0.0 { gross_profit / gross_loss } else { 0.0 },
            expected_payoff: if n > 0 { total_net / n as f64 } else { 0.0 },
            absolute_drawdown,
            maximal_drawdown,
            maximal_drawdown_pct,
            relative_drawdown_pct: maximal_drawdown_pct,
            total_trades: n as u32,
            sharpe_ratio,
            sortino_ratio,
            calmar_ratio,
            recovery_factor,
            net_return_pct,
            expectancy,
        },
        trades: trades.to_vec(),
        daily_pnl,
        monthly_analytics,
        annual_analytics,
        metrics: ReportMetrics {
            short_positions_win_pct: short_win_pct,
            long_positions_win_pct: long_win_pct,
            profit_trades_pct: if n > 0 { wins as f64 / n as f64 * 100.0 } else { 0.0 },
            loss_trades_pct: if n > 0 { losses as f64 / n as f64 * 100.0 } else { 0.0 },
            largest_profit_trade: profits.iter().cloned().fold(0.0_f64, f64::max),
            largest_loss_trade: profits.iter().cloned().fold(0.0_f64, f64::min),
            average_profit_trade: if wins > 0 { gross_profit / wins as f64 } else { 0.0 },
            average_loss_trade: if losses > 0 { -gross_loss / losses as f64 } else { 0.0 },
            max_consecutive_wins: max_consec_wins,
            max_consecutive_losses: max_consec_losses,
        },
    }
}

// ── Risk Ratios ───────────────────────────────────────────────────────────────

/// Compute annualised Sharpe and Sortino from per-trade P&L.
/// Uses daily aggregation when possible; falls back to per-trade returns.
fn compute_risk_ratios(profits: &[f64], initial_capital: f64) -> (f64, f64) {
    if profits.len() < 3 || initial_capital <= 0.0 {
        return (0.0, 0.0);
    }

    // Compute per-trade returns on running equity
    let mut equity = initial_capital;
    let mut returns: Vec<f64> = Vec::with_capacity(profits.len());
    for &p in profits {
        let ret = p / equity.max(1.0);
        equity += p;
        returns.push(ret);
    }

    let n = returns.len() as f64;
    let mean_ret = returns.iter().sum::<f64>() / n;
    let variance = returns.iter().map(|r| (r - mean_ret).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    let std_dev = variance.sqrt();

    // Annualise assuming ~252 trades/year as a proxy
    let sqrt_n = (252.0_f64).sqrt();
    let risk_free_daily = 0.05 / 252.0; // 5% annual risk-free

    let sharpe = if std_dev > 1e-10 {
        (mean_ret - risk_free_daily) / std_dev * sqrt_n
    } else {
        0.0
    };

    // Sortino: only downside deviation
    let downside_sq: f64 = returns.iter()
        .filter(|&&r| r < risk_free_daily)
        .map(|r| (r - risk_free_daily).powi(2))
        .sum();
    let downside_n = returns.iter().filter(|&&r| r < risk_free_daily).count().max(1) as f64;
    let downside_dev = (downside_sq / downside_n).sqrt();

    let sortino = if downside_dev > 1e-10 {
        (mean_ret - risk_free_daily) / downside_dev * sqrt_n
    } else if mean_ret > risk_free_daily {
        999.0
    } else {
        0.0
    };

    (sharpe, sortino)
}

// ── Daily P&L Builder ─────────────────────────────────────────────────────────

fn build_daily_pnl(sorted: &[&TradeLine], initial_deposit: f64) -> Vec<DailyPnlLine> {
    let mut by_date: BTreeMap<String, (u32, f64)> = BTreeMap::new();
    for t in sorted {
        let date = t.close_time.get(..10).unwrap_or(&t.close_time).to_string();
        let entry = by_date.entry(date).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += t.profit + t.commission + t.swap;
    }
    let mut running = initial_deposit;
    by_date.into_iter().map(|(date, (trades, profit))| {
        running += profit;
        DailyPnlLine { date, trades, profit, balance: running }
    }).collect()
}

// ── Monthly Analytics Builder ─────────────────────────────────────────────────

fn build_monthly_analytics(sorted: &[&TradeLine], initial_deposit: f64) -> Vec<MonthlyAnalytics> {
    let mut by_month: BTreeMap<(i32, u32), Vec<f64>> = BTreeMap::new();
    for t in sorted {
        if let Some(date_str) = t.close_time.get(..10) {
            let parts: Vec<&str> = date_str.split('-').collect();
            if parts.len() >= 2 {
                if let (Ok(y), Ok(m)) = (parts[0].parse::<i32>(), parts[1].parse::<u32>()) {
                    by_month.entry((y, m)).or_default()
                        .push(t.profit + t.commission + t.swap);
                }
            }
        }
    }
    let mut running = initial_deposit;
    by_month.into_iter().map(|((year, month), profits)| {
        let net_profit: f64 = profits.iter().sum();
        let trades = profits.len() as u32;
        let wins = profits.iter().filter(|&&p| p > 0.0).count() as f64;
        let win_rate = if trades > 0 { wins / trades as f64 * 100.0 } else { 0.0 };
        let return_pct = if running > 0.0 { net_profit / running * 100.0 } else { 0.0 };
        let mut peak = running;
        let mut max_dd_pct = 0.0_f64;
        let mut eq = running;
        for &p in &profits {
            eq += p;
            if eq > peak { peak = eq; }
            let dd = if peak > 0.0 { (peak - eq) / peak * 100.0 } else { 0.0 };
            if dd > max_dd_pct { max_dd_pct = dd; }
        }
        running += net_profit;
        MonthlyAnalytics { year, month, label: format!("{year:04}-{month:02}"),
            net_profit, trades, win_rate, max_drawdown_pct: max_dd_pct, return_pct }
    }).collect()
}

// ── Annual Analytics Builder ──────────────────────────────────────────────────

fn build_annual_analytics(monthly: &[MonthlyAnalytics]) -> Vec<AnnualAnalytics> {
    let mut by_year: BTreeMap<i32, Vec<&MonthlyAnalytics>> = BTreeMap::new();
    for m in monthly { by_year.entry(m.year).or_default().push(m); }
    by_year.into_iter().map(|(year, months)| {
        let net_profit: f64 = months.iter().map(|m| m.net_profit).sum();
        let trades: u32     = months.iter().map(|m| m.trades).sum();
        let total_f = trades as f64;
        let win_rate = if total_f > 0.0 {
            months.iter().map(|m| m.win_rate * m.trades as f64).sum::<f64>() / total_f
        } else { 0.0 };
        let max_drawdown_pct = months.iter().map(|m| m.max_drawdown_pct).fold(0.0_f64, f64::max);
        let return_pct: f64  = months.iter().map(|m| m.return_pct).sum();
        let monthly_profits: Vec<f64> = months.iter().map(|m| m.net_profit).collect();
        let best_month  = monthly_profits.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let worst_month = monthly_profits.iter().cloned().fold(f64::INFINITY, f64::min);
        let mean_m = monthly_profits.iter().sum::<f64>() / monthly_profits.len() as f64;
        let std_m  = {
            let v = monthly_profits.iter().map(|p| (p - mean_m).powi(2)).sum::<f64>()
                / (monthly_profits.len() as f64).max(1.0);
            v.sqrt()
        };
        let sharpe = if std_m > 1e-10 { mean_m / std_m * (12.0_f64).sqrt() } else { 0.0 };
        AnnualAnalytics {
            year, net_profit, trades, win_rate, max_drawdown_pct, return_pct, sharpe,
            best_month:  if best_month  == f64::NEG_INFINITY { 0.0 } else { best_month },
            worst_month: if worst_month == f64::INFINITY     { 0.0 } else { worst_month },
        }
    }).collect()
}
