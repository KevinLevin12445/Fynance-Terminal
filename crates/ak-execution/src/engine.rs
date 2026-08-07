use std::sync::Arc;

use ak_common::order::{ExecutionAlgo, Order, OrderSide, OrderStatus, OrderType};
use ak_events::bus::{EventBus, InMemoryEventBus};
use ak_events::envelope::EventEnvelope;
use ak_events::topic::EventTopic;
use ak_market_data::mt5_bridge::{Mt5Bridge, PlaceOrderRequest};
use chrono::Utc;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::{info, warn};
use uuid::Uuid;

use crate::position_sizing::PositionSizer;
use crate::slippage::SlippageModel;
use crate::twap::TwapExecutor;
use crate::vwap::VwapExecutor;

pub struct ExecutionEngine {
    event_bus: Arc<InMemoryEventBus>,
    slippage_model: SlippageModel,
    mt5_bridge: Option<Arc<Mt5Bridge>>,
}

impl ExecutionEngine {
    pub fn new(event_bus: Arc<InMemoryEventBus>, mt5_bridge: Option<Arc<Mt5Bridge>>) -> Self {
        Self {
            event_bus,
            slippage_model: SlippageModel::default(),
            mt5_bridge,
        }
    }

    pub async fn submit_order(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: OrderRequest = serde_json::from_value(body)?;

        let order_id = Uuid::new_v4();
        let now = Utc::now();

        let algo = req.algo.as_deref().map(|a| match a {
            "VWAP" => ExecutionAlgo::Vwap,
            "TWAP" => ExecutionAlgo::Twap,
            _ => ExecutionAlgo::Market,
        });

        let order = Order {
            id: order_id,
            account_id: req.account_id,
            instrument_id: req.instrument_id,
            symbol: req.symbol.clone(),
            side: if req.side == "buy" { OrderSide::Buy } else { OrderSide::Sell },
            order_type: match req.order_type.as_str() {
                "limit" => OrderType::Limit,
                "stop" => OrderType::Stop,
                _ => OrderType::Market,
            },
            quantity: Decimal::from_f64_retain(req.quantity).unwrap_or(dec!(0)),
            filled_quantity: dec!(0),
            limit_price: req.limit_price.map(|p| Decimal::from_f64_retain(p).unwrap_or(dec!(0))),
            stop_price: req.stop_price.map(|p| Decimal::from_f64_retain(p).unwrap_or(dec!(0))),
            status: OrderStatus::Submitted,
            algo,
            created_at: now,
            updated_at: now,
        };

        let slippage = self.slippage_model.estimate(
            order.quantity,
            Decimal::from_f64_retain(req.avg_daily_volume.unwrap_or(1_000_000.0)).unwrap_or(dec!(1000000)),
            Decimal::from_f64_retain(req.spread_bps.unwrap_or(1.0)).unwrap_or(dec!(1)),
        );

        let mut response = serde_json::json!({
            "order": order,
            "slippage_estimate": slippage,
        });

        if let Some(algo_str) = &req.algo {
            match algo_str.as_str() {
                "VWAP" => {
                    let schedule = VwapExecutor::create_schedule(
                        order.quantity,
                        req.duration_minutes.unwrap_or(60),
                        req.num_slices.unwrap_or(12),
                    );
                    response["execution_schedule"] = serde_json::to_value(&schedule)?;
                }
                "TWAP" => {
                    let schedule = TwapExecutor::create_schedule(
                        order.quantity,
                        req.duration_secs.unwrap_or(3600),
                        req.num_slices.unwrap_or(12),
                    );
                    response["execution_schedule"] = serde_json::to_value(&schedule)?;
                }
                _ => {}
            }
        }

        if let (Some(equity), Some(risk_pct), Some(entry), Some(stop)) = (
            req.account_equity,
            req.risk_pct,
            req.entry_price,
            req.stop_loss,
        ) {
            let sizing = PositionSizer::fixed_fractional(
                Decimal::from_f64_retain(equity).unwrap_or(dec!(0)),
                Decimal::from_f64_retain(risk_pct).unwrap_or(dec!(1)),
                Decimal::from_f64_retain(entry).unwrap_or(dec!(0)),
                Decimal::from_f64_retain(stop).unwrap_or(dec!(0)),
            );
            response["position_sizing"] = serde_json::to_value(&sizing)?;
        }

        if let Some(bridge) = &self.mt5_bridge {
            let mt5_req = PlaceOrderRequest {
                account_id: None,
                symbol: req.symbol.clone(),
                side: req.side.clone(),
                volume: req.quantity,
                order_type: req.order_type.clone(),
                price: req.limit_price,
                sl: req.stop_loss,
                tp: None,
                comment: Some("ak-terminal".into()),
            };
            match bridge.place_order(mt5_req).await {
                Ok(mt5_resp) => {
                    info!(
                        ticket = mt5_resp.ticket,
                        symbol = %req.symbol,
                        "order routed to MT5"
                    );
                    response["mt5_execution"] = serde_json::to_value(&mt5_resp)?;
                    response["broker_status"] = json!("submitted");
                    let fill_event = EventEnvelope::new(
                        EventTopic::OrderFill,
                        "ak-execution",
                        json!({
                            "order_id": order_id,
                            "mt5_ticket": mt5_resp.ticket,
                            "symbol": req.symbol,
                            "side": req.side,
                            "quantity": req.quantity,
                            "retcode": mt5_resp.retcode,
                        }),
                    );
                    let _ = self.event_bus.publish(fill_event).await;
                }
                Err(e) => {
                    warn!(error = %e, symbol = %req.symbol, "MT5 order routing failed");
                    response["mt5_error"] = json!(e.to_string());
                    response["broker_status"] = json!("failed");
                }
            }
        }

        let event = EventEnvelope::new(
            EventTopic::OrderNew,
            "ak-execution",
            response.clone(),
        );
        let _ = self.event_bus.publish(event).await;

        Ok(response)
    }
}

#[derive(Debug, Deserialize)]
pub struct OrderRequest {
    pub account_id: Uuid,
    pub instrument_id: Uuid,
    pub symbol: String,
    pub side: String,
    pub order_type: String,
    pub quantity: f64,
    pub limit_price: Option<f64>,
    pub stop_price: Option<f64>,
    pub algo: Option<String>,
    pub duration_minutes: Option<u32>,
    pub duration_secs: Option<u64>,
    pub num_slices: Option<u32>,
    pub avg_daily_volume: Option<f64>,
    pub spread_bps: Option<f64>,
    pub account_equity: Option<f64>,
    pub risk_pct: Option<f64>,
    pub entry_price: Option<f64>,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
}
