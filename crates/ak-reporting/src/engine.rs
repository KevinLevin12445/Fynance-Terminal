use serde::Deserialize;
use serde_json::Value;

use crate::mt5_report::{generate_mt5_report, TradeLine};

pub struct ReportingEngine;

impl Default for ReportingEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ReportingEngine {
    pub fn new() -> Self {
        Self
    }

    pub async fn generate(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: ReportRequest = serde_json::from_value(body)?;

        let trades: Vec<TradeLine> = req
            .trades
            .into_iter()
            .enumerate()
            .map(|(i, t)| TradeLine {
                ticket: i as u64 + 1,
                open_time: t.open_time,
                close_time: t.close_time,
                symbol: t.symbol,
                order_type: t.order_type,
                volume: t.volume,
                open_price: t.open_price,
                close_price: t.close_price,
                sl: t.sl,
                tp: t.tp,
                commission: t.commission.unwrap_or(0.0),
                swap: t.swap.unwrap_or(0.0),
                profit: t.profit,
            })
            .collect();

        let report = generate_mt5_report(
            &req.account_name,
            &req.period_start,
            &req.period_end,
            &trades,
            req.initial_deposit,
        );

        Ok(serde_json::to_value(&report)?)
    }
}

#[derive(Debug, Deserialize)]
pub struct ReportRequest {
    pub account_name: String,
    pub period_start: String,
    pub period_end: String,
    pub initial_deposit: f64,
    pub trades: Vec<TradeInput>,
}

#[derive(Debug, Deserialize)]
pub struct TradeInput {
    pub open_time: String,
    pub close_time: String,
    pub symbol: String,
    pub order_type: String,
    pub volume: f64,
    pub open_price: f64,
    pub close_price: f64,
    pub sl: Option<f64>,
    pub tp: Option<f64>,
    pub commission: Option<f64>,
    pub swap: Option<f64>,
    pub profit: f64,
}
