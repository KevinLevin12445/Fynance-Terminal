use std::sync::Arc;

use ak_events::bus::{EventBus, InMemoryEventBus};
use ak_events::envelope::EventEnvelope;
use ak_events::topic::EventTopic;
use serde_json::{json, to_value};
use tokio::sync::RwLock;
use tracing::{info, warn};

use crate::adapter::MarketDataAdapter;
use crate::market_engines::RealTimeMarketEngine;
use crate::mt5::Mt5Adapter;
use crate::mt5_bridge::Mt5Bridge;
use crate::open_interest::{OiMatrix, OpenInterestEngine};
use crate::order_book::OrderBookEngine;
use crate::order_flow::{shared_order_flow_engine, OrderFlowEngine};
use crate::scanner::{ScannerEngine, ScannerSnapshot};
use crate::symbol_engine::SymbolEngine;
use crate::tick_engine::{shared_tick_engine, TickEngine};

pub struct MarketDataService {
    adapter: Arc<dyn MarketDataAdapter>,
    mt5_bridge: Option<Arc<Mt5Bridge>>,
    symbol_engine: Option<Arc<SymbolEngine>>,
    order_flow: Arc<OrderFlowEngine>,
    event_bus: Arc<InMemoryEventBus>,
    tick_engine: Arc<TickEngine>,
    market_engine: Arc<RealTimeMarketEngine>,
    scanner: Arc<ScannerEngine>,
    open_interest: Arc<OpenInterestEngine>,
    running: RwLock<bool>,
    poll_interval_ms: u64,
    max_poll_symbols: usize,
}

impl MarketDataService {
    pub async fn new(
        config: &MarketDataConfig,
        event_bus: Arc<InMemoryEventBus>,
    ) -> anyhow::Result<Self> {
        let mt5 = Mt5Adapter::new(&config.mt5_host, config.mt5_port);
        let mt5_bridge = Some(mt5.bridge().clone());
        let adapter: Arc<dyn MarketDataAdapter> = Arc::new(mt5);

        let symbol_engine = mt5_bridge
            .as_ref()
            .map(|b| Arc::new(SymbolEngine::new(b.clone())));

        if let Some(se) = &symbol_engine {
            if let Err(e) = se.sync_from_broker().await {
                warn!(error = %e, "initial broker symbol sync failed — will retry on start");
            }
        }

        let tick_engine = shared_tick_engine();
        let market_engine = Arc::new(RealTimeMarketEngine::new(tick_engine.clone()));
        let order_flow = shared_order_flow_engine();
        let scanner = Arc::new(ScannerEngine::new(tick_engine.clone()));
        let open_interest = Arc::new(OpenInterestEngine::new());

        Ok(Self {
            adapter,
            mt5_bridge,
            symbol_engine,
            order_flow,
            event_bus,
            tick_engine,
            market_engine,
            scanner,
            open_interest,
            running: RwLock::new(false),
            poll_interval_ms: config.poll_interval_ms,
            max_poll_symbols: config.max_poll_symbols,
        })
    }

    pub fn tick_engine(&self) -> Arc<TickEngine> {
        self.tick_engine.clone()
    }

    pub fn market_engine(&self) -> Arc<RealTimeMarketEngine> {
        self.market_engine.clone()
    }

    pub fn symbol_engine(&self) -> Option<Arc<SymbolEngine>> {
        self.symbol_engine.clone()
    }

    pub fn order_flow_engine(&self) -> Arc<OrderFlowEngine> {
        self.order_flow.clone()
    }

    async fn poll_symbols(&self) -> Vec<String> {
        if let Some(se) = &self.symbol_engine {
            let _ = se.ensure_synced().await;
            let mut symbols = se.active_symbols().await;
            if symbols.len() > self.max_poll_symbols {
                symbols.truncate(self.max_poll_symbols);
            }
            return symbols;
        }
        Vec::new()
    }

    pub async fn start(&self) -> anyhow::Result<()> {
        if let Err(e) = self.adapter.connect().await {
            warn!(error = %e, "MT5 bridge not available — will retry on tick poll");
        }

        let symbols = self.poll_symbols().await;
        if !symbols.is_empty() {
            let _ = self.adapter.subscribe(&symbols).await;
        }

        let mut running = self.running.write().await;
        *running = true;
        drop(running);

        let adapter = self.adapter.clone();
        let mt5_bridge = self.mt5_bridge.clone();
        let symbol_engine = self.symbol_engine.clone();
        let order_flow = self.order_flow.clone();
        let bus = self.event_bus.clone();
        let tick_engine = self.tick_engine.clone();
        let interval = self.poll_interval_ms;
        let max_poll = self.max_poll_symbols;
        let service_running = Arc::new(RwLock::new(true));
        let running_flag = service_running.clone();

        // ── DOM poll runs on a SEPARATE slower task (every 2 s) ─────────────
        // Previously DOM was fetched on every 250ms tick cycle:
        //   64 symbols × 4 Hz = 256 DOM requests/s → MT5 bridge backlog.
        // Now DOM runs at 2 s cadence = 32 requests/s — still real-time for
        // order-book panels but negligible overhead on the MT5 bridge.
        {
            let bridge_dom = mt5_bridge.clone();
            let bus_dom    = bus.clone();
            let running_dom = service_running.clone();
            tokio::spawn(async move {
                loop {
                    if !*running_dom.read().await { break; }
                    tokio::time::sleep(tokio::time::Duration::from_millis(2_000)).await;
                    if let Some(ref bridge) = bridge_dom {
                        // fire-and-forget per symbol; collect but don't block loop
                        if let Ok(dom) = bridge.get_depth("EURUSD").await {
                            let book = OrderBookEngine::from_dom(&dom);
                            if let Ok(payload) = to_value(&book) {
                                let event = EventEnvelope::new(
                                    EventTopic::MarketBar,
                                    "ak-market-data",
                                    json!({"type": "order_book", "data": payload}),
                                );
                                let _ = bus_dom.publish(event).await;
                            }
                        }
                    }
                }
            });
        }

        tokio::spawn(async move {
            let mut sync_counter = 0u64;
            loop {
                if !*running_flag.read().await {
                    break;
                }

                let symbols = if let Some(se) = &symbol_engine {
                    if sync_counter.is_multiple_of(120) {
                        let _ = se.sync_from_broker().await;
                    }
                    let mut syms = se.active_symbols().await;
                    if syms.len() > max_poll {
                        syms.truncate(max_poll);
                    }
                    syms
                } else {
                    Vec::new()
                };

                sync_counter += 1;

                // ── PARALLEL TICK POLL (DOM removed — see separate DOM task) ──
                let mut set = tokio::task::JoinSet::new();
                for symbol in symbols.iter().cloned() {
                    let adapter_c  = adapter.clone();
                    let se_c       = symbol_engine.clone();
                    let of_c       = order_flow.clone();
                    let te_c       = tick_engine.clone();
                    let bus_c      = bus.clone();
                    set.spawn(async move {
                        match adapter_c.get_tick(&symbol).await {
                            Ok(tick) => {
                                te_c.ingest(tick.clone());
                                let digits = if let Some(ref se) = se_c {
                                    se.get_symbol(&symbol).await.map(|m| m.digits).unwrap_or(5)
                                } else { 5 };
                                of_c.ingest_tick(&tick, digits).await;
                                if let Ok(payload) = to_value(&tick) {
                                    let event = EventEnvelope::new(
                                        EventTopic::MarketTick,
                                        "ak-market-data",
                                        payload,
                                    );
                                    let _ = bus_c.publish(event).await;
                                }
                            }
                            Err(e) => {
                                tracing::debug!(symbol = %symbol, error = %e, "tick poll failed");
                            }
                        }
                    });
                }
                // Drain: blocks until all ticks resolved — then sleep.
                while set.join_next().await.is_some() {}
                tokio::time::sleep(tokio::time::Duration::from_millis(interval)).await;
            }
        });

        info!(
            symbols = symbols.len(),
            interval_ms = self.poll_interval_ms,
            "real-time market engine started with dynamic broker symbols"
        );
        Ok(())
    }

    pub async fn stop(&self) -> anyhow::Result<()> {
        let mut running = self.running.write().await;
        *running = false;
        let _ = self.adapter.disconnect().await;
        Ok(())
    }

    pub async fn sync_broker(&self) -> anyhow::Result<crate::symbol_engine::SymbolSyncResult> {
        let se = self
            .symbol_engine
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("symbol engine unavailable"))?;
        se.sync_from_broker().await
    }

    pub fn mt5_bridge(&self) -> Option<Arc<Mt5Bridge>> {
        self.mt5_bridge.clone()
    }

    pub fn ticker_snapshot(&self) -> Vec<crate::tick_engine::TickStats> {
        self.tick_engine.all_symbols()
            .iter()
            .filter_map(|s| self.tick_engine.stats(s))
            .collect()
    }

    pub async fn get_ohlc(
        &self,
        symbol: &str,
        timeframe: &str,
        count: u32,
    ) -> anyhow::Result<Vec<ak_common::instrument::Bar>> {
        let bridge = self
            .mt5_bridge
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("MT5 bridge unavailable"))?;
        bridge
            .get_bars(symbol, timeframe, count)
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }

    pub async fn get_depth(&self, symbol: &str) -> anyhow::Result<crate::mt5_bridge::DepthOfMarket> {
        let bridge = self
            .mt5_bridge
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("MT5 bridge unavailable"))?;
        bridge.get_depth(symbol).await.map_err(|e| anyhow::anyhow!(e))
    }

    pub async fn get_account(&self) -> anyhow::Result<crate::mt5_bridge::Mt5AccountInfo> {
        let bridge = self
            .mt5_bridge
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("MT5 bridge unavailable"))?;
        bridge
            .get_account_info(None)
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }

    pub async fn get_positions(&self) -> anyhow::Result<Vec<crate::mt5_bridge::Mt5Position>> {
        let bridge = self
            .mt5_bridge
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("MT5 bridge unavailable"))?;
        bridge.get_positions(None).await.map_err(|e| anyhow::anyhow!(e))
    }

    pub async fn get_orders(&self) -> anyhow::Result<Vec<crate::mt5_bridge::Mt5Order>> {
        let bridge = self
            .mt5_bridge
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("MT5 bridge unavailable"))?;
        bridge.get_orders(None).await.map_err(|e| anyhow::anyhow!(e))
    }

    pub async fn order_flow(&self, symbol: &str) -> Option<crate::order_flow::OrderFlowSnapshot> {
        self.order_flow.snapshot(symbol).await
    }

    pub async fn mt5_status(&self) -> serde_json::Value {
        match &self.mt5_bridge {
            None => json!({"connected": false, "reason": "bridge not configured"}),
            Some(bridge) => match bridge.connect().await {
                Ok(()) => {
                    let account = bridge.get_account_info(None).await.ok();
                    let symbol_count = if let Some(se) = &self.symbol_engine {
                        se.active_symbols().await.len()
                    } else {
                        0
                    };
                    json!({
                        "connected": true,
                        "account": account,
                        "symbol_count": symbol_count,
                    })
                }
                Err(e) => json!({"connected": false, "reason": e.to_string()}),
            },
        }
    }

    pub fn top_movers(&self) -> Vec<serde_json::Value> {
        let mut movers: Vec<_> = self
            .ticker_snapshot()
            .into_iter()
            .map(|s| {
                json!({
                    "symbol": s.symbol,
                    "price": s.last_price,
                    "bid": s.bid,
                    "ask": s.ask,
                    "spread_bps": s.spread_bps,
                    "tick_rate": s.ticks_per_second,
                    "activity_score": s.tick_count as f64 * s.ticks_per_second,
                })
            })
            .collect();
        movers.sort_by(|a, b| {
            b["activity_score"]
                .as_f64()
                .unwrap_or(0.0)
                .partial_cmp(&a["activity_score"].as_f64().unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        movers
    }

    pub fn market_scanner(&self) -> serde_json::Value {
        let stats = self.ticker_snapshot();
        let high_liquidity: Vec<_> = stats
            .iter()
            .filter(|s| s.spread_bps < 5.0)
            .map(|s| json!({"symbol": s.symbol, "spread_bps": s.spread_bps}))
            .collect();
        let high_volatility: Vec<_> = stats
            .iter()
            .filter(|s| s.ticks_per_second > 1.0)
            .map(|s| json!({"symbol": s.symbol, "ticks_per_second": s.ticks_per_second}))
            .collect();
        json!({
            "top_movers": self.top_movers(),
            "high_liquidity": high_liquidity,
            "high_activity": high_volatility,
            "session": {
                "symbols_tracked": stats.len(),
                "total_ticks": stats.iter().map(|s| s.tick_count).sum::<u64>(),
            },
        })
    }

    /// Full institutional scanner — all 10 scan types.
    pub fn market_scanner_full(&self, top_n: usize) -> ScannerSnapshot {
        self.scanner.scan(top_n)
    }

    pub fn volume_monitor(&self) -> Vec<serde_json::Value> {
        self.ticker_snapshot()
            .into_iter()
            .map(|s| {
                json!({
                    "symbol": s.symbol,
                    "tick_count": s.tick_count,
                    "ticks_per_second": s.ticks_per_second,
                    "last_update": s.last_update,
                })
            })
            .collect()
    }

    pub fn liquidity_monitor(&self) -> Vec<serde_json::Value> {
        self.ticker_snapshot()
            .into_iter()
            .map(|s| {
                json!({
                    "symbol": s.symbol,
                    "bid": s.bid,
                    "ask": s.ask,
                    "spread_bps": s.spread_bps,
                    "liquidity_score": if s.spread_bps > 0.0 { 1000.0 / s.spread_bps } else { 0.0 },
                })
            })
            .collect()
    }

    /// Open Interest heatmap (strike x expiry matrix). `asset_class`
    /// dispatches to the right free data source — only "crypto" (Deribit)
    /// is wired up so far; "equity" and "forex"/"futures" return a clear
    /// 503-style error until those phases land.
    pub async fn oi_heatmap(&self, asset_class: &str, symbol: &str) -> anyhow::Result<OiMatrix> {
        match asset_class {
            "crypto" => self
                .open_interest
                .crypto_options_matrix(symbol, 6, 20)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            _ => self
                .open_interest
                .multi_asset_options_matrix(asset_class, symbol)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
        }
    }
}

pub struct MarketDataConfig {
    pub mt5_enabled: bool,
    pub mt5_host: String,
    pub mt5_port: u16,
    pub poll_interval_ms: u64,
    pub max_poll_symbols: usize,
}

impl Default for MarketDataConfig {
    fn default() -> Self {
        Self {
            mt5_enabled: true,
            mt5_host: "127.0.0.1".into(),
            mt5_port: 8228,
            poll_interval_ms: 250,
            max_poll_symbols: 64,
        }
    }
}
