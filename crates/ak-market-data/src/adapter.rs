use async_trait::async_trait;

use ak_common::instrument::{Bar, Tick};
use ak_common::AkResult;

#[async_trait]
pub trait MarketDataAdapter: Send + Sync {
    async fn connect(&self) -> AkResult<()>;
    async fn disconnect(&self) -> AkResult<()>;
    async fn subscribe(&self, symbols: &[String]) -> AkResult<()>;
    async fn get_tick(&self, symbol: &str) -> AkResult<Tick>;
    async fn get_bars(&self, symbol: &str, timeframe: &str, count: u32) -> AkResult<Vec<Bar>>;
    fn name(&self) -> &str;
}
