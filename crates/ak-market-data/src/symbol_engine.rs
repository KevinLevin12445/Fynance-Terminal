use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ak_common::asset::AssetClass;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use tracing::{info, warn};

use crate::mt5_bridge::Mt5Bridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolMetadata {
    pub symbol: String,
    pub description: String,
    pub asset_class: AssetClass,
    pub base_currency: String,
    pub quote_currency: String,
    pub digits: u32,
    pub point: f64,
    pub tick_size: f64,
    pub lot_min: f64,
    pub lot_max: f64,
    pub lot_step: f64,
    pub contract_size: f64,
    pub spread: i32,
    pub swap_long: f64,
    pub swap_short: f64,
    pub path: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Watchlist {
    pub id: String,
    pub name: String,
    pub symbols: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolSyncResult {
    pub synced_count: usize,
    pub new_symbols: Vec<String>,
    pub removed_symbols: Vec<String>,
    pub synced_at: DateTime<Utc>,
}

pub struct SymbolEngine {
    bridge: Arc<Mt5Bridge>,
    catalog: RwLock<HashMap<String, SymbolMetadata>>,
    watchlists: RwLock<HashMap<String, Watchlist>>,
    active_symbols: RwLock<Vec<String>>,
    last_sync: RwLock<Option<DateTime<Utc>>>,
}

impl SymbolEngine {
    pub fn new(bridge: Arc<Mt5Bridge>) -> Self {
        Self {
            bridge,
            catalog: RwLock::new(HashMap::new()),
            watchlists: RwLock::new(HashMap::new()),
            active_symbols: RwLock::new(Vec::new()),
            last_sync: RwLock::new(None),
        }
    }

    pub async fn sync_from_broker(&self) -> anyhow::Result<SymbolSyncResult> {
        let response = self.bridge.list_symbols().await?;
        let symbols = response["symbols"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("invalid symbols response"))?;

        let mut new_catalog = HashMap::new();
        let mut tradeable = Vec::new();

        for entry in symbols {
            let meta = parse_symbol_metadata(entry)?;
            tradeable.push(meta.symbol.clone());
            new_catalog.insert(meta.symbol.clone(), meta);
        }

        let old: HashSet<String> = self.catalog.read().await.keys().cloned().collect();
        let new_set: HashSet<String> = tradeable.iter().cloned().collect();
        let added: Vec<String> = new_set.difference(&old).cloned().collect();
        let removed: Vec<String> = old.difference(&new_set).cloned().collect();

        if !tradeable.is_empty() {
            self.bridge.subscribe_symbols(&tradeable).await.ok();
        }

        *self.catalog.write().await = new_catalog;
        *self.active_symbols.write().await = tradeable.clone();
        *self.last_sync.write().await = Some(Utc::now());

        info!(
            count = tradeable.len(),
            new = added.len(),
            removed = removed.len(),
            "broker symbol catalog synchronized"
        );

        Ok(SymbolSyncResult {
            synced_count: tradeable.len(),
            new_symbols: added,
            removed_symbols: removed,
            synced_at: Utc::now(),
        })
    }

    pub async fn ensure_synced(&self) -> anyhow::Result<()> {
        let needs = self.catalog.read().await.is_empty();
        if needs {
            self.sync_from_broker().await?;
        }
        Ok(())
    }

    pub async fn list_symbols(&self) -> Vec<SymbolMetadata> {
        self.catalog.read().await.values().cloned().collect()
    }

    pub async fn get_symbol(&self, symbol: &str) -> Option<SymbolMetadata> {
        self.catalog.read().await.get(symbol).cloned()
    }

    pub async fn active_symbols(&self) -> Vec<String> {
        self.active_symbols.read().await.clone()
    }

    pub async fn symbols_by_class(&self, class: AssetClass) -> Vec<SymbolMetadata> {
        self.catalog
            .read()
            .await
            .values()
            .filter(|m| m.asset_class == class)
            .cloned()
            .collect()
    }

    pub async fn create_watchlist(&self, id: &str, name: &str, symbols: Vec<String>) -> Watchlist {
        let catalog = self.catalog.read().await;
        let valid: Vec<String> = symbols
            .into_iter()
            .filter(|s| catalog.contains_key(s))
            .collect();
        drop(catalog);

        let wl = Watchlist {
            id: id.into(),
            name: name.into(),
            symbols: valid,
            created_at: Utc::now(),
        };
        self.watchlists.write().await.insert(id.into(), wl.clone());
        wl
    }

    pub async fn list_watchlists(&self) -> Vec<Watchlist> {
        self.watchlists.read().await.values().cloned().collect()
    }

    pub async fn default_watchlist_symbols(&self) -> Vec<String> {
        let active = self.active_symbols.read().await;
        if active.is_empty() {
            warn!("no symbols synced — attempting broker sync");
            return Vec::new();
        }
        active.iter().take(24).cloned().collect()
    }

    pub async fn scanner_candidates(&self) -> Vec<String> {
        self.active_symbols.read().await.clone()
    }
}

fn parse_symbol_metadata(v: &serde_json::Value) -> anyhow::Result<SymbolMetadata> {
    let class_str = v["asset_class"].as_str().unwrap_or("cfd");
    Ok(SymbolMetadata {
        symbol: v["symbol"].as_str().unwrap_or("").to_string(),
        description: v["description"].as_str().unwrap_or("").to_string(),
        asset_class: parse_asset_class(class_str),
        base_currency: v["base_currency"].as_str().unwrap_or("").to_string(),
        quote_currency: v["quote_currency"].as_str().unwrap_or("").to_string(),
        digits: v["digits"].as_u64().unwrap_or(5) as u32,
        point: v["point"].as_f64().unwrap_or(0.00001),
        tick_size: v["tick_size"].as_f64().unwrap_or(0.00001),
        lot_min: v["lot_min"].as_f64().unwrap_or(0.01),
        lot_max: v["lot_max"].as_f64().unwrap_or(100.0),
        lot_step: v["lot_step"].as_f64().unwrap_or(0.01),
        contract_size: v["contract_size"].as_f64().unwrap_or(1.0),
        spread: v["spread"].as_i64().unwrap_or(0) as i32,
        swap_long: v["swap_long"].as_f64().unwrap_or(0.0),
        swap_short: v["swap_short"].as_f64().unwrap_or(0.0),
        path: v["path"].as_str().unwrap_or("").to_string(),
        category: v["category"].as_str().unwrap_or("").to_string(),
    })
}

fn parse_asset_class(s: &str) -> AssetClass {
    match s {
        "forex" => AssetClass::Forex,
        "metal" => AssetClass::Commodity,
        "energy" => AssetClass::Commodity,
        "index" => AssetClass::Index,
        "equity" => AssetClass::Equity,
        "future" => AssetClass::Future,
        "crypto" => AssetClass::Crypto,
        _ => AssetClass::Cfd,
    }
}
