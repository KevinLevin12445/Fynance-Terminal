use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    Forex,
    Commodity,
    Index,
    Cfd,
    Future,
    Equity,
    Crypto,
    Bond,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketSession {
    Sydney,
    Tokyo,
    London,
    NewYork,
    OverlapLondonNy,
    Closed,
}
