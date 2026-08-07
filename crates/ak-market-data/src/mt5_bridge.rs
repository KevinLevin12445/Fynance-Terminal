use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use reqwest::Client;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use uuid::Uuid;

use ak_common::instrument::{Bar, Tick, Timeframe};
use ak_common::{AkError, AkResult};

/// Institutional MT5 bridge client — communicates with the Python MetaTrader5 sidecar.
/// Requires MT5 terminal running and `bridge/mt5/server.py` on the configured port.
#[derive(Debug, Clone)]
pub struct Mt5BridgeConfig {
    pub base_url: String,
    pub default_account: Option<String>,
    pub timeout_secs: u64,
}

impl Mt5BridgeConfig {
    pub fn from_host_port(host: &str, port: u16) -> Self {
        Self {
            base_url: format!("http://{host}:{port}"),
            default_account: None,
            timeout_secs: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5AccountInfo {
    pub login: i64,
    pub name: String,
    pub server: String,
    pub currency: String,
    pub balance: f64,
    pub equity: f64,
    pub margin: f64,
    pub free_margin: f64,
    pub leverage: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5Position {
    pub ticket: i64,
    pub symbol: String,
    pub side: String,
    pub volume: f64,
    pub price_open: f64,
    pub price_current: f64,
    pub profit: f64,
    pub swap: f64,
    pub time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5Order {
    pub ticket: i64,
    pub symbol: String,
    pub order_type: String,
    pub volume: f64,
    pub price_open: f64,
    pub sl: f64,
    pub tp: f64,
    pub state: String,
    pub time_setup: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5Deal {
    pub ticket: i64,
    pub order: i64,
    pub symbol: String,
    pub side: String,
    pub volume: f64,
    pub price: f64,
    pub profit: f64,
    pub commission: f64,
    pub time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomLevel {
    pub price: f64,
    pub volume: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepthOfMarket {
    pub symbol: String,
    pub bids: Vec<DomLevel>,
    pub asks: Vec<DomLevel>,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5OhlcBar {
    pub time: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub spread: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaceOrderRequest {
    pub account_id: Option<String>,
    pub symbol: String,
    pub side: String,
    pub volume: f64,
    pub order_type: String,
    pub price: Option<f64>,
    pub sl: Option<f64>,
    pub tp: Option<f64>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaceOrderResponse {
    pub ticket: i64,
    pub retcode: i32,
    pub message: String,
}

pub struct Mt5Bridge {
    config: Mt5BridgeConfig,
    client: Client,
    connected: RwLock<bool>,
    accounts: RwLock<HashMap<String, Mt5AccountInfo>>,
    symbol_ids: RwLock<HashMap<String, Uuid>>,
}

impl Mt5Bridge {
    pub fn new(config: Mt5BridgeConfig) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(config.timeout_secs))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            config,
            client,
            connected: RwLock::new(false),
            accounts: RwLock::new(HashMap::new()),
            symbol_ids: RwLock::new(HashMap::new()),
        }
    }

    pub async fn connect(&self) -> AkResult<()> {
        let url = format!("{}/health", self.config.base_url);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| AkError::MarketData(format!("MT5 bridge unreachable: {e}")))?;

        if !resp.status().is_success() {
            return Err(AkError::MarketData(format!(
                "MT5 bridge health check failed: {}",
                resp.status()
            )));
        }

        let health: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AkError::MarketData(format!("MT5 bridge invalid response: {e}")))?;

        if health.get("mt5_connected").and_then(|v| v.as_bool()) != Some(true) {
            return Err(AkError::MarketData(
                "MT5 terminal not connected — start MetaTrader 5 and bridge server".into(),
            ));
        }

        *self.connected.write().await = true;
        tracing::info!(url = %self.config.base_url, "MT5 bridge connected");
        Ok(())
    }

    pub async fn disconnect(&self) -> AkResult<()> {
        let _ = self
            .client
            .post(format!("{}/disconnect", self.config.base_url))
            .send()
            .await;
        *self.connected.write().await = false;
        Ok(())
    }

    pub async fn subscribe_symbols(&self, symbols: &[String]) -> AkResult<()> {
        let _: serde_json::Value = self
            .post_json("/subscribe", &serde_json::json!({ "symbols": symbols }))
            .await?;
        Ok(())
    }

    pub async fn get_tick(&self, symbol: &str) -> AkResult<Tick> {
        let data: serde_json::Value = self
            .get_json(&format!("/tick/{symbol}"))
            .await?;

        let instrument_id = self.instrument_id(symbol).await;
        Ok(Tick {
            instrument_id,
            symbol: symbol.into(),
            bid: decimal_from_f64(data["bid"].as_f64().unwrap_or(0.0)),
            ask: decimal_from_f64(data["ask"].as_f64().unwrap_or(0.0)),
            last: data["last"].as_f64().map(decimal_from_f64),
            volume: data["volume"].as_f64().map(decimal_from_f64),
            timestamp: parse_timestamp(&data["time"]),
        })
    }

    pub async fn get_bars(
        &self,
        symbol: &str,
        timeframe: &str,
        count: u32,
    ) -> AkResult<Vec<Bar>> {
        let data: Vec<Mt5OhlcBar> = self
            .get_json(&format!(
                "/ohlc/{symbol}?timeframe={timeframe}&count={count}"
            ))
            .await?;

        let instrument_id = self.instrument_id(symbol).await;
        let tf = parse_timeframe(timeframe);

        Ok(data
            .into_iter()
            .map(|b| Bar {
                instrument_id,
                symbol: symbol.into(),
                open: decimal_from_f64(b.open),
                high: decimal_from_f64(b.high),
                low: decimal_from_f64(b.low),
                close: decimal_from_f64(b.close),
                volume: decimal_from_f64(b.volume),
                timeframe: tf,
                timestamp: parse_timestamp_str(&b.time),
            })
            .collect())
    }

    pub async fn get_depth(&self, symbol: &str) -> AkResult<DepthOfMarket> {
        self.get_json(&format!("/dom/{symbol}")).await
    }

    pub async fn get_account_info(&self, account_id: Option<&str>) -> AkResult<Mt5AccountInfo> {
        let path = match account_id {
            Some(id) => format!("/account/{id}"),
            None => "/account".into(),
        };
        let info: Mt5AccountInfo = self.get_json(&path).await?;
        self.accounts
            .write()
            .await
            .insert(info.login.to_string(), info.clone());
        Ok(info)
    }

    pub async fn list_accounts(&self) -> AkResult<Vec<Mt5AccountInfo>> {
        self.get_json("/accounts").await
    }

    pub async fn get_positions(&self, account_id: Option<&str>) -> AkResult<Vec<Mt5Position>> {
        let path = match account_id {
            Some(id) => format!("/positions/{id}"),
            None => "/positions".into(),
        };
        self.get_json(&path).await
    }

    pub async fn get_orders(&self, account_id: Option<&str>) -> AkResult<Vec<Mt5Order>> {
        let path = match account_id {
            Some(id) => format!("/orders/{id}"),
            None => "/orders".into(),
        };
        self.get_json(&path).await
    }

    pub async fn get_history(
        &self,
        account_id: Option<&str>,
        from: &str,
        to: &str,
    ) -> AkResult<Vec<Mt5Deal>> {
        let account = account_id.unwrap_or("default");
        self.get_json(&format!(
            "/history/{account}?from_date={from}&to={to}"
        ))
        .await
    }

    pub async fn place_order(&self, req: PlaceOrderRequest) -> AkResult<PlaceOrderResponse> {
        self.post_json("/order", &req).await
    }

    pub async fn close_position(&self, ticket: i64) -> AkResult<PlaceOrderResponse> {
        self.post_json(
            "/close",
            &serde_json::json!({ "ticket": ticket }),
        )
        .await
    }

    pub async fn list_symbols(&self) -> AkResult<serde_json::Value> {
        self.get_json("/symbols?visible_only=true").await
    }

    pub async fn get_symbol_metadata(&self, symbol: &str) -> AkResult<serde_json::Value> {
        self.get_json(&format!("/symbols/{symbol}")).await
    }

    pub async fn sync_symbols(&self) -> AkResult<serde_json::Value> {
        self.post_json("/symbols/sync", &serde_json::json!({})).await
    }

    pub async fn get_tick_history(&self, symbol: &str, count: u32) -> AkResult<Vec<serde_json::Value>> {
        self.get_json(&format!("/ticks/{symbol}/history?count={count}"))
            .await
    }

    pub fn as_arc(self) -> Arc<Self> {
        Arc::new(self)
    }

    async fn instrument_id(&self, symbol: &str) -> Uuid {
        let mut ids = self.symbol_ids.write().await;
        *ids
            .entry(symbol.to_string())
            .or_insert_with(Uuid::new_v4)
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> AkResult<T> {
        let url = format!("{}{}", self.config.base_url, path);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| AkError::MarketData(format!("MT5 GET {path}: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AkError::MarketData(format!(
                "MT5 GET {path} failed ({status}): {body}"
            )));
        }

        resp.json()
            .await
            .map_err(|e| AkError::MarketData(format!("MT5 parse {path}: {e}")))
    }

    async fn post_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> AkResult<T> {
        let url = format!("{}{}", self.config.base_url, path);
        let resp = self
            .client
            .post(&url)
            .json(body)
            .send()
            .await
            .map_err(|e| AkError::MarketData(format!("MT5 POST {path}: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AkError::MarketData(format!(
                "MT5 POST {path} failed ({status}): {text}"
            )));
        }

        resp.json()
            .await
            .map_err(|e| AkError::MarketData(format!("MT5 parse {path}: {e}")))
    }
}

fn decimal_from_f64(v: f64) -> Decimal {
    Decimal::from_f64_retain(v).unwrap_or_default()
}

fn parse_timeframe(tf: &str) -> Timeframe {
    match tf.to_uppercase().as_str() {
        "M5" => Timeframe::M5,
        "M15" => Timeframe::M15,
        "M30" => Timeframe::M30,
        "H1" => Timeframe::H1,
        "H4" => Timeframe::H4,
        "D1" => Timeframe::D1,
        "W1" => Timeframe::W1,
        "MN1" => Timeframe::Mn1,
        _ => Timeframe::M1,
    }
}

fn parse_timestamp(value: &serde_json::Value) -> DateTime<Utc> {
    value
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(Utc::now)
}

fn parse_timestamp_str(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timeframes() {
        assert_eq!(parse_timeframe("H1"), Timeframe::H1);
        assert_eq!(parse_timeframe("d1"), Timeframe::D1);
    }

    #[test]
    fn bridge_config_from_host_port() {
        let cfg = Mt5BridgeConfig::from_host_port("127.0.0.1", 8228);
        assert_eq!(cfg.base_url, "http://127.0.0.1:8228");
    }
}
