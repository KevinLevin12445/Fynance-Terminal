use std::sync::Arc;

use async_trait::async_trait;

use ak_common::instrument::{Bar, Tick};
use ak_common::AkResult;

use crate::adapter::MarketDataAdapter;
use crate::mt5_bridge::{Mt5Bridge, Mt5BridgeConfig};

pub struct Mt5Adapter {
    bridge: Arc<Mt5Bridge>,
}

impl Mt5Adapter {
    pub fn new(host: &str, port: u16) -> Self {
        let bridge = Mt5Bridge::new(Mt5BridgeConfig::from_host_port(host, port));
        Self {
            bridge: bridge.as_arc(),
        }
    }

    pub fn from_bridge(bridge: Arc<Mt5Bridge>) -> Self {
        Self { bridge }
    }

    pub fn bridge(&self) -> &Arc<Mt5Bridge> {
        &self.bridge
    }
}

#[async_trait]
impl MarketDataAdapter for Mt5Adapter {
    async fn connect(&self) -> AkResult<()> {
        self.bridge.connect().await
    }

    async fn disconnect(&self) -> AkResult<()> {
        self.bridge.disconnect().await
    }

    async fn subscribe(&self, symbols: &[String]) -> AkResult<()> {
        self.bridge.subscribe_symbols(symbols).await
    }

    async fn get_tick(&self, symbol: &str) -> AkResult<Tick> {
        self.bridge.get_tick(symbol).await
    }

    async fn get_bars(&self, symbol: &str, timeframe: &str, count: u32) -> AkResult<Vec<Bar>> {
        self.bridge.get_bars(symbol, timeframe, count).await
    }

    fn name(&self) -> &str {
        "mt5"
    }
}
