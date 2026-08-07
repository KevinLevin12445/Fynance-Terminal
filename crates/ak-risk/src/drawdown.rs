use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawdownAnalysis {
    pub max_drawdown: f64,
    pub max_drawdown_duration_days: u32,
    pub current_drawdown: f64,
    pub avg_drawdown: f64,
    pub recovery_factor: f64,
    pub drawdown_series: Vec<DrawdownPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawdownPoint {
    pub timestamp: String,
    pub equity: f64,
    pub drawdown: f64,
}

pub fn analyze_drawdown(equity_curve: &[(String, f64)]) -> DrawdownAnalysis {
    if equity_curve.is_empty() {
        return DrawdownAnalysis {
            max_drawdown: 0.0,
            max_drawdown_duration_days: 0,
            current_drawdown: 0.0,
            avg_drawdown: 0.0,
            recovery_factor: 0.0,
            drawdown_series: vec![],
        };
    }

    let mut peak = equity_curve[0].1;
    let mut max_dd = 0.0_f64;
    let mut current_dd = 0.0_f64;
    let mut dd_sum = 0.0_f64;
    let mut dd_count = 0_usize;
    let mut max_duration = 0_u32;
    let mut duration_start: Option<usize> = None;
    let mut series = Vec::with_capacity(equity_curve.len());

    for (i, (ts, equity)) in equity_curve.iter().enumerate() {
        if *equity > peak {
            peak = *equity;
            if let Some(start) = duration_start {
                let dur = (i - start) as u32;
                if dur > max_duration {
                    max_duration = dur;
                }
            }
            duration_start = None;
        }

        let dd = if peak > 0.0 { (peak - equity) / peak } else { 0.0 };
        if dd > 0.0 {
            dd_sum += dd;
            dd_count += 1;
            if duration_start.is_none() {
                duration_start = Some(i);
            }
        }
        if dd > max_dd {
            max_dd = dd;
        }
        current_dd = dd;

        series.push(DrawdownPoint {
            timestamp: ts.clone(),
            equity: *equity,
            drawdown: dd,
        });
    }

    let total_return = equity_curve.last().map(|(_, e)| *e).unwrap_or(0.0)
        / equity_curve.first().map(|(_, e)| *e).unwrap_or(1.0)
        - 1.0;
    let recovery_factor = if max_dd > 1e-10 {
        total_return / max_dd
    } else {
        0.0
    };

    DrawdownAnalysis {
        max_drawdown: max_dd,
        max_drawdown_duration_days: max_duration,
        current_drawdown: current_dd,
        avg_drawdown: if dd_count > 0 { dd_sum / dd_count as f64 } else { 0.0 },
        recovery_factor,
        drawdown_series: series,
    }
}
