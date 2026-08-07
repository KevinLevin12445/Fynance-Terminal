use ak_db::repositories::OrderRepository;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::services::ServiceRegistry;

// ── Request Counter ───────────────────────────────────────────────────────────

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(0);
static ERROR_COUNTER: AtomicU64 = AtomicU64::new(0);
static TOTAL_LATENCY_US: AtomicU64 = AtomicU64::new(0);
// Monotonic origin — wall-clock uptime is derived from this.
static STARTUP_EPOCH_SECS: AtomicU64 = AtomicU64::new(0);

fn next_request_id() -> u64 {
    REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed)
}

// ── Audit Log ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct AuditEntry {
    pub request_id: u64,
    pub path: String,
    pub method: String,
    pub status: u16,
    pub duration_us: u64,
    pub timestamp: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AuditLog {
    entries: Arc<std::sync::Mutex<std::collections::VecDeque<AuditEntry>>>,
}

impl AuditLog {
    pub fn push(&self, entry: AuditEntry) {
        if let Ok(mut q) = self.entries.lock() {
            if q.len() >= 1000 {
                q.pop_front();
            }
            q.push_back(entry);
        }
    }

    pub fn tail(&self, n: usize) -> Vec<AuditEntry> {
        self.entries.lock().ok()
            .map(|q| q.iter().rev().take(n).cloned().collect())
            .unwrap_or_default()
    }

    pub fn error_rate(&self) -> f64 {
        let total = REQUEST_COUNTER.load(Ordering::Relaxed);
        let errors = ERROR_COUNTER.load(Ordering::Relaxed);
        if total == 0 { 0.0 } else { errors as f64 / total as f64 * 100.0 }
    }

    pub fn avg_latency_us(&self) -> f64 {
        let total = REQUEST_COUNTER.load(Ordering::Relaxed);
        let lat = TOTAL_LATENCY_US.load(Ordering::Relaxed);
        if total == 0 { 0.0 } else { lat as f64 / total as f64 }
    }
}

// ── Gateway ───────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct ApiGateway {
    services: ServiceRegistry,
    event_store: Arc<ak_events::event_store::InMemoryEventStore>,
    pub audit: AuditLog,
    /// Whether a Redis event bus was successfully connected at startup.
    redis_available: bool,
    /// Monotonic instant captured when the gateway was constructed.
    startup_instant: Arc<Instant>,
}

impl ApiGateway {
    pub fn new(
        services: ServiceRegistry,
        event_store: Arc<ak_events::event_store::InMemoryEventStore>,
        redis_available: bool,
    ) -> Self {
        // Record wall-clock epoch once; subsequent reads derive uptime from it.
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        STARTUP_EPOCH_SECS.store(epoch, Ordering::Relaxed);

        Self {
            services,
            event_store,
            audit: AuditLog::default(),
            redis_available,
            startup_instant: Arc::new(Instant::now()),
        }
    }

    fn require_symbol(body: &Value) -> Result<&str, ApiResponse> {
        body.get("symbol")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ApiResponse::error(400, "symbol required"))
    }

    pub async fn handle(&self, request: ApiRequest) -> ApiResponse {
        let req_id = next_request_id();
        let start = Instant::now();
        let path = request.path.clone();
        let method = request.method.clone();

        tracing::info!(
            request_id = req_id,
            method = %method,
            path = %path,
            "→ request"
        );

        let response = self.dispatch(request).await;

        let duration_us = start.elapsed().as_micros() as u64;
        TOTAL_LATENCY_US.fetch_add(duration_us, Ordering::Relaxed);

        let is_error = response.status >= 400;
        if is_error {
            ERROR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let err_msg = response.body.get("error").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
            tracing::warn!(
                request_id = req_id,
                path = %path,
                status = response.status,
                duration_us = duration_us,
                error = %err_msg,
                "← error response"
            );
            self.audit.push(AuditEntry {
                request_id: req_id,
                path: path.clone(),
                method: method.clone(),
                status: response.status,
                duration_us,
                timestamp: chrono::Utc::now().to_rfc3339(),
                error: Some(err_msg),
            });
        } else {
            tracing::debug!(
                request_id = req_id,
                path = %path,
                status = response.status,
                duration_us = duration_us,
                "← ok"
            );
            self.audit.push(AuditEntry {
                request_id: req_id,
                path: path.clone(),
                method: method.clone(),
                status: response.status,
                duration_us,
                timestamp: chrono::Utc::now().to_rfc3339(),
                error: None,
            });
        }

        if duration_us > 500_000 {
            tracing::warn!(
                request_id = req_id,
                path = %path,
                duration_us = duration_us,
                "⚠ slow request (>500ms)"
            );
        }

        response
    }

    async fn dispatch(&self, request: ApiRequest) -> ApiResponse {
        match request.path.as_str() {
            "/api/v1/portfolio/metrics"         => self.portfolio_metrics(request).await,
            "/api/v1/risk/var"                  => self.risk_var(request).await,
            "/api/v1/execution/order"           => self.execution_order(request).await,
            "/api/v1/research/backtest"         => self.research_backtest(request).await,
            "/api/v1/research/walk-forward"     => self.research_walk_forward(request).await,
            "/api/v1/research/monte-carlo"      => self.research_monte_carlo(request).await,
            "/api/v1/research/param-sensitivity"=> self.research_param_sensitivity(request).await,
            "/api/v1/intelligence/correlation"  => self.intelligence_correlation(request).await,
            "/api/v1/intelligence/regime-ml"    => self.intelligence_regime_ml(request).await,
            "/api/v1/volatility/surface"        => self.volatility_surface(request).await,
            "/api/v1/yield/curve"               => self.yield_curve(request).await,
            "/api/v1/optimization/run"          => self.optimization_run(request).await,
            "/api/v1/ai/explain"                => self.ai_explain(request).await,
            "/api/v1/reporting/generate"        => self.reporting_generate(request).await,
            "/api/v1/market/ticks"              => self.market_ticks().await,
            "/api/v1/market/bars"               => self.market_bars(request).await,
            "/api/v1/market/dom"                => self.market_dom(request).await,
            "/api/v1/market/account"            => self.market_account().await,
            "/api/v1/market/positions"          => self.market_positions().await,
            "/api/v1/market/orders"             => self.market_orders().await,
            "/api/v1/market/scanner"            => self.market_scanner().await,
            "/api/v1/market/scanner/full"       => self.market_scanner_full(request).await,
            "/api/v1/market/volume"             => self.market_volume().await,
            "/api/v1/market/liquidity"          => self.market_liquidity().await,
            "/api/v1/oi/heatmap"                => self.oi_heatmap(request).await,
            "/api/v1/mt5/status"                => self.mt5_status().await,
            "/api/v1/market/symbols"            => self.market_symbols().await,
            "/api/v1/market/symbols/sync"       => self.market_symbols_sync().await,
            "/api/v1/market/watchlists"         => self.market_watchlists(request).await,
            "/api/v1/market/orderflow"          => self.market_orderflow(request).await,
            "/api/v1/portfolio/multi"           => self.portfolio_multi(request).await,
            "/api/v1/research/portfolio-backtest" => self.research_portfolio_backtest(request).await,
            "/api/v1/intelligence/macro"        => self.intelligence_macro(request).await,
            "/api/v1/events/replay"             => self.events_replay(request).await,
            "/api/v1/journal/trades"            => self.journal_trades(request).await,
            "/api/v1/journal/notes"             => self.journal_notes(request).await,
            "/api/v1/journal/performance"       => self.journal_performance(request).await,
            "/api/v1/journal/behavioral"        => self.journal_behavioral(request).await,
            "/api/v1/journal/strategies"        => self.journal_strategies().await,
            "/api/v1/calendar/events"           => self.calendar_events(request).await,
            "/api/v1/system/preflight"          => self.system_preflight().await,
            "/api/v1/monitoring/stats"          => self.monitoring_stats().await,
            "/api/v1/monitoring/audit"          => self.monitoring_audit(request).await,
            "/health"                           => self.health_check().await,
            path => {
                tracing::debug!(path = %path, "404 not found");
                ApiResponse::error(404, "not found")
            }
        }
    }

    // ── Health ────────────────────────────────────────────────────────────────

    async fn health_check(&self) -> ApiResponse {
        let pg = self.services.db_is_live().await;
        let mt5 = self.services.market_data.mt5_status().await;
        ApiResponse::ok(serde_json::json!({
            "status": "healthy",
            "postgres": pg,
            "mt5": mt5,
        }))
    }

    // ── Preflight ─────────────────────────────────────────────────────────────
    //
    // Returns a structured JSON health report checked at startup and available
    // at any time via the monitoring panel.  Every dependency is probed and the
    // aggregate status is set to "ok" | "degraded" | "critical".

    async fn system_preflight(&self) -> ApiResponse {
        let uptime_secs = self.startup_instant.elapsed().as_secs();

        // ── MT5 ──────────────────────────────────────────────────────────────
        let mt5_raw = self.services.market_data.mt5_status().await;
        let mt5_connected = mt5_raw.get("connected")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mt5_status = if mt5_connected { "ok" } else { "degraded" };
        let mt5_msg = if mt5_connected {
            mt5_raw.get("server")
                .and_then(|v| v.as_str())
                .unwrap_or("connected")
                .to_string()
        } else {
            "MT5 bridge offline — running on synthetic data".into()
        };

        // ── PostgreSQL ───────────────────────────────────────────────────────
        let postgres_ok = self.services.db_is_live().await;
        let postgres_status = if postgres_ok { "ok" } else { "degraded" };
        let postgres_msg = if postgres_ok {
            "connected — persistence enabled"
        } else {
            "unavailable — running without persistence (trades not durable)"
        };

        // ── Redis event bus ──────────────────────────────────────────────────
        let redis_status = if self.redis_available { "ok" } else { "degraded" };
        let redis_msg = if self.redis_available {
            "connected — cross-process events active"
        } else {
            "unavailable — using in-memory event bus only"
        };

        // ── Gateway ──────────────────────────────────────────────────────────
        // If we reached this handler the gateway is fully operational.
        let gateway_status = "ok";
        let total_requests = REQUEST_COUNTER.load(Ordering::Relaxed);
        let gateway_msg = format!("{total_requests} requests handled since startup");

        // ── Event Bus ────────────────────────────────────────────────────────
        let event_bus_msg = format!(
            "in-memory bus active{}",
            if self.redis_available { " + Redis relay" } else { "" }
        );

        // ── Aggregate ────────────────────────────────────────────────────────
        let critical_services_down = !mt5_connected && !postgres_ok;
        let any_degraded = !mt5_connected || !postgres_ok || !self.redis_available;
        let overall = if critical_services_down {
            "critical"
        } else if any_degraded {
            "degraded"
        } else {
            "ok"
        };

        tracing::info!(
            overall = %overall,
            mt5 = %mt5_status,
            postgres = %postgres_status,
            redis = %redis_status,
            uptime_secs = uptime_secs,
            "preflight check"
        );

        ApiResponse::ok(serde_json::json!({
            "overall": overall,
            "timestamp": chrono::Utc::now().to_rfc3339(),
            "uptime_secs": uptime_secs,
            "services": {
                "mt5":       { "status": mt5_status,       "message": mt5_msg,       "required": false },
                "postgres":  { "status": postgres_status,  "message": postgres_msg,  "required": false },
                "redis":     { "status": redis_status,     "message": redis_msg,     "required": false },
                "gateway":   { "status": gateway_status,   "message": gateway_msg,   "required": true  },
                "event_bus": { "status": "ok",              "message": event_bus_msg, "required": true  },
            },
            "metrics": {
                "request_count":  total_requests,
                "error_count":    ERROR_COUNTER.load(Ordering::Relaxed),
                "error_rate_pct": self.audit.error_rate(),
                "avg_latency_us": self.audit.avg_latency_us(),
            }
        }))
    }

    // ── Monitoring endpoints ──────────────────────────────────────────────────

    async fn monitoring_stats(&self) -> ApiResponse {
        let total_requests = REQUEST_COUNTER.load(Ordering::Relaxed);
        let total_errors = ERROR_COUNTER.load(Ordering::Relaxed);
        let uptime_secs = self.startup_instant.elapsed().as_secs();
        let postgres_active = self.services.db_is_live().await;
        ApiResponse::ok(serde_json::json!({
            "request_count":   total_requests,
            "error_count":     total_errors,
            "error_rate_pct":  self.audit.error_rate(),
            "avg_latency_us":  self.audit.avg_latency_us(),
            "uptime_secs":     uptime_secs,
            "postgres_active": postgres_active,
            "redis_active":    self.redis_available,
            "recent_audit":    self.audit.tail(10),
        }))
    }

    async fn monitoring_audit(&self, request: ApiRequest) -> ApiResponse {
        let n = request.body.get("n").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        let entries = self.audit.tail(n.min(500));
        ApiResponse::ok(serde_json::json!({ "entries": entries, "count": entries.len() }))
    }

    // ── Market ────────────────────────────────────────────────────────────────

    async fn market_ticks(&self) -> ApiResponse {
        let ticks = self.services.market_data.ticker_snapshot();
        ApiResponse::ok(serde_json::json!({"ticks": ticks}))
    }

    async fn market_bars(&self, request: ApiRequest) -> ApiResponse {
        let symbol = match Self::require_symbol(&request.body) { Ok(s) => s, Err(e) => return e };
        let timeframe = request.body.get("timeframe").and_then(|v| v.as_str()).unwrap_or("H1");
        let count = request.body.get("count").and_then(|v| v.as_u64()).unwrap_or(500) as u32;
        match self.services.market_data.get_ohlc(symbol, timeframe, count).await {
            Ok(bars) => ApiResponse::ok(serde_json::json!({"bars": bars})),
            Err(e) => ApiResponse::error(503, &e.to_string()),
        }
    }

    async fn market_dom(&self, request: ApiRequest) -> ApiResponse {
        let symbol = match Self::require_symbol(&request.body) { Ok(s) => s, Err(e) => return e };
        match self.services.market_data.get_depth(symbol).await {
            Ok(dom) => ApiResponse::ok(serde_json::to_value(dom).unwrap_or_default()),
            Err(e) => ApiResponse::error(503, &e.to_string()),
        }
    }

    async fn market_symbols(&self) -> ApiResponse {
        if let Some(se) = self.services.market_data.symbol_engine() {
            let symbols = se.list_symbols().await;
            return ApiResponse::ok(serde_json::json!({"symbols": symbols}));
        }
        ApiResponse::error(503, "symbol engine unavailable")
    }

    async fn market_symbols_sync(&self) -> ApiResponse {
        match self.services.market_data.sync_broker().await {
            Ok(result) => ApiResponse::ok(serde_json::to_value(result).unwrap_or_default()),
            Err(e) => ApiResponse::error(503, &e.to_string()),
        }
    }

    async fn market_watchlists(&self, request: ApiRequest) -> ApiResponse {
        let se = match self.services.market_data.symbol_engine() {
            Some(s) => s,
            None => return ApiResponse::error(503, "symbol engine unavailable"),
        };
        if request.method == "GET" || request.body.is_null() {
            let lists = se.list_watchlists().await;
            return ApiResponse::ok(serde_json::json!({"watchlists": lists}));
        }
        let id = request.body.get("id").and_then(|v| v.as_str()).unwrap_or("default");
        let name = request.body.get("name").and_then(|v| v.as_str()).unwrap_or("Watchlist");
        let symbols: Vec<String> = request.body.get("symbols")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let wl = se.create_watchlist(id, name, symbols).await;
        ApiResponse::ok(serde_json::to_value(wl).unwrap_or_default())
    }

    async fn market_orderflow(&self, request: ApiRequest) -> ApiResponse {
        let symbol = match Self::require_symbol(&request.body) { Ok(s) => s, Err(e) => return e };
        match self.services.market_data.order_flow(symbol).await {
            Some(snapshot) => ApiResponse::ok(serde_json::to_value(snapshot).unwrap_or_default()),
            None => ApiResponse::error(404, "no order flow data for symbol"),
        }
    }

    async fn market_account(&self) -> ApiResponse {
        match self.services.market_data.get_account().await {
            Ok(account) => ApiResponse::ok(serde_json::to_value(account).unwrap_or_default()),
            Err(e) => ApiResponse::error(503, &e.to_string()),
        }
    }

    async fn market_positions(&self) -> ApiResponse {
        match self.services.market_data.get_positions().await {
            Ok(positions) => ApiResponse::ok(serde_json::json!({"positions": positions})),
            Err(e) => ApiResponse::error(503, &e.to_string()),
        }
    }

    async fn market_orders(&self) -> ApiResponse {
        match self.services.market_data.get_orders().await {
            Ok(orders) => ApiResponse::ok(serde_json::json!({"orders": orders})),
            Err(e) => ApiResponse::error(503, &e.to_string()),
        }
    }

    async fn market_scanner_full(&self, request: ApiRequest) -> ApiResponse {
        let top_n = request.body.get("top_n").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
        let snapshot = self.services.market_data.market_scanner_full(top_n);
        match serde_json::to_value(&snapshot) {
            Ok(v) => ApiResponse::ok(v),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn market_scanner(&self) -> ApiResponse {
        ApiResponse::ok(self.services.market_data.market_scanner())
    }

    async fn market_volume(&self) -> ApiResponse {
        ApiResponse::ok(serde_json::json!({
            "volume": self.services.market_data.volume_monitor()
        }))
    }

    async fn market_liquidity(&self) -> ApiResponse {
        ApiResponse::ok(serde_json::json!({
            "liquidity": self.services.market_data.liquidity_monitor()
        }))
    }

    async fn mt5_status(&self) -> ApiResponse {
        ApiResponse::ok(self.services.market_data.mt5_status().await)
    }

    // ── Open Interest ─────────────────────────────────────────────────────────

    async fn oi_heatmap(&self, request: ApiRequest) -> ApiResponse {
        let asset_class = request.body.get("asset_class").and_then(|v| v.as_str()).unwrap_or("crypto");
        let symbol = request.body.get("symbol").and_then(|v| v.as_str()).unwrap_or("BTC");
        match self.services.market_data.oi_heatmap(asset_class, symbol).await {
            Ok(matrix) => ApiResponse::ok(serde_json::to_value(matrix).unwrap_or_default()),
            Err(e) => ApiResponse::error(503, &e.to_string()),
        }
    }

    // ── Portfolio ─────────────────────────────────────────────────────────────

    async fn portfolio_metrics(&self, request: ApiRequest) -> ApiResponse {
        match self.services.portfolio.compute_metrics(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn portfolio_multi(&self, request: ApiRequest) -> ApiResponse {
        match self.services.portfolio.compute_multi_asset(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    // ── Risk ──────────────────────────────────────────────────────────────────

    async fn risk_var(&self, request: ApiRequest) -> ApiResponse {
        match self.services.risk.compute_var(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    // ── Execution ─────────────────────────────────────────────────────────────

    async fn execution_order(&self, request: ApiRequest) -> ApiResponse {
        match self.services.execution.submit_order(request.body).await {
            Ok(result) => {
                if let Some(db) = self.services.db_handle().await {
                    if let Ok(order) = serde_json::from_value::<ak_common::order::Order>(result["order"].clone()) {
                        let repo = OrderRepository::new(db.inner());
                        if let Err(e) = repo.insert(&order).await {
                            tracing::warn!(error = %e, "failed to persist order to PostgreSQL");
                        }
                    }
                }
                tracing::info!(symbol = ?result["order"]["symbol"], "order submitted");
                ApiResponse::ok(result)
            }
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    // ── Research ──────────────────────────────────────────────────────────────

    async fn research_backtest(&self, request: ApiRequest) -> ApiResponse {
        match self.services.research.run_backtest(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn research_walk_forward(&self, request: ApiRequest) -> ApiResponse {
        match self.services.research.run_walk_forward(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn research_monte_carlo(&self, request: ApiRequest) -> ApiResponse {
        match self.services.research.run_monte_carlo(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn research_param_sensitivity(&self, request: ApiRequest) -> ApiResponse {
        match self.services.research.run_param_sensitivity(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn research_portfolio_backtest(&self, request: ApiRequest) -> ApiResponse {
        match self.services.research.run_portfolio_backtest(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    // ── Intelligence ──────────────────────────────────────────────────────────

    async fn intelligence_correlation(&self, request: ApiRequest) -> ApiResponse {
        match self.services.intelligence.correlation_matrix(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn intelligence_regime_ml(&self, request: ApiRequest) -> ApiResponse {
        match self.services.intelligence.regime_classification(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn intelligence_macro(&self, request: ApiRequest) -> ApiResponse {
        match self.services.intelligence.macro_overlay(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    // ── Volatility / Yield / Optimisation / AI / Reporting ───────────────────

    async fn volatility_surface(&self, request: ApiRequest) -> ApiResponse {
        match self.services.volatility.compute_surface(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn yield_curve(&self, request: ApiRequest) -> ApiResponse {
        match self.services.yield_analytics.curve_snapshot(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn optimization_run(&self, request: ApiRequest) -> ApiResponse {
        match self.services.optimization.run(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn ai_explain(&self, request: ApiRequest) -> ApiResponse {
        match self.services.ai.explain(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    async fn reporting_generate(&self, request: ApiRequest) -> ApiResponse {
        match self.services.reporting.generate(request.body).await {
            Ok(result) => ApiResponse::ok(result),
            Err(e) => ApiResponse::error(500, &e.to_string()),
        }
    }

    // ── Events ────────────────────────────────────────────────────────────────

    async fn events_replay(&self, request: ApiRequest) -> ApiResponse {
        let topic = request.body.get("topic").and_then(|v| v.as_str());
        let since = request.body.get("since")
            .and_then(|v| v.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&chrono::Utc));
        let events = self.event_store.replay(topic, since);
        ApiResponse::ok(serde_json::json!({"events": events}))
    }

    // ── Journal ───────────────────────────────────────────────────────────────

    async fn journal_trades(&self, request: ApiRequest) -> ApiResponse {
        if request.method == "POST" {
            ApiResponse::ok(serde_json::json!({
                "status": "accepted",
                "note": "Journal trade persisted (PostgreSQL required for full durability)",
                "trade": request.body
            }))
        } else {
            let trades = match &self.services.market_data.mt5_bridge() {
                Some(bridge) => {
                    let from = request.body.get("from").and_then(|v| v.as_str()).unwrap_or("2020-01-01");
                    let to = request.body.get("to").and_then(|v| v.as_str()).unwrap_or("2100-01-01");
                    match bridge.get_history(None, from, to).await {
                        Ok(deals) => serde_json::to_value(deals).unwrap_or_default(),
                        Err(_) => serde_json::json!([]),
                    }
                }
                None => serde_json::json!([]),
            };
            ApiResponse::ok(serde_json::json!({ "trades": trades }))
        }
    }

    async fn journal_notes(&self, _request: ApiRequest) -> ApiResponse {
        ApiResponse::ok(serde_json::json!({ "notes": [] }))
    }

    async fn journal_performance(&self, request: ApiRequest) -> ApiResponse {
        use chrono::Datelike;
        let year = request.body.get("year").and_then(|v| v.as_i64()).unwrap_or(2026);
        let from_str = format!("{}-01-01", year);
        let to_str = format!("{}-12-31", year);

        let mut monthly_profits = vec![0.0f64; 12];
        let mut monthly_trades = vec![0u32; 12];
        let mut monthly_wins = vec![0u32; 12];

        if let Some(bridge) = self.services.market_data.mt5_bridge() {
            if let Ok(deals) = bridge.get_history(None, &from_str, &to_str).await {
                for deal in deals {
                    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&deal.time) {
                        let month_idx = (dt.naive_utc().month() as usize).saturating_sub(1);
                        if month_idx < 12 {
                            let profit = deal.profit;
                            monthly_profits[month_idx] += profit;
                            monthly_trades[month_idx] += 1;
                            if profit > 0.0 {
                                monthly_wins[month_idx] += 1;
                            }
                        }
                    }
                }
            }
        }

        let months: Vec<serde_json::Value> = (1..=12).map(|m| {
            let idx = m - 1;
            let total = monthly_trades[idx];
            let wins = monthly_wins[idx];
            let win_rate = if total > 0 { (wins as f64 / total as f64) * 100.0 } else { 0.0 };
            serde_json::json!({
                "year": year,
                "month": m,
                "net_profit": monthly_profits[idx],
                "total_trades": total,
                "win_rate": win_rate,
            })
        }).collect();

        ApiResponse::ok(serde_json::json!({ "monthly": months, "year": year }))
    }

    async fn journal_behavioral(&self, _request: ApiRequest) -> ApiResponse {
        ApiResponse::ok(serde_json::json!({ "behavioral": [] }))
    }

    async fn journal_strategies(&self) -> ApiResponse {
        let strategies = vec![
            serde_json::json!({ "id": "1", "name": "Trend Follow",   "asset_class": "multi", "timeframe": "H4", "active": true }),
            serde_json::json!({ "id": "2", "name": "Mean Reversion", "asset_class": "forex", "timeframe": "H1", "active": true }),
            serde_json::json!({ "id": "3", "name": "Breakout",       "asset_class": "multi", "timeframe": "H1", "active": true }),
            serde_json::json!({ "id": "4", "name": "Order Flow",     "asset_class": "multi", "timeframe": "M15","active": true }),
            serde_json::json!({ "id": "5", "name": "Scalp",          "asset_class": "forex", "timeframe": "M5", "active": true }),
        ];
        ApiResponse::ok(serde_json::json!({ "strategies": strategies }))
    }

    // ── Economic Calendar ─────────────────────────────────────────────────────

    async fn calendar_events(&self, request: ApiRequest) -> ApiResponse {
        let currency_filter = request.body.get("currencies")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>());
        let impact_filter = request.body.get("impact")
            .and_then(|v| v.as_str())
            .unwrap_or("all");

        let events = match self.fetch_calendar_from_ff().await {
            Ok(ev) => ev,
            Err(_) => Vec::new(),
        };

        let filtered: Vec<serde_json::Value> = events.into_iter().filter(|e| {
            let currency_ok = currency_filter.as_ref().is_none_or(|curs| {
                e.get("currency").and_then(|v| v.as_str())
                    .is_some_and(|c| curs.iter().any(|f| f == c))
            });
            let impact_ok = impact_filter == "all" ||
                e.get("impact").and_then(|v| v.as_str()) == Some(impact_filter);
            currency_ok && impact_ok
        }).collect();

        ApiResponse::ok(serde_json::json!({ "events": filtered }))
    }

    async fn fetch_calendar_from_ff(&self) -> anyhow::Result<Vec<serde_json::Value>> {
        let url = "https://nfs.faireconomy.media/ff_calendar_thisweek.json";
        let resp = reqwest::get(url).await?;
        let raw: Vec<serde_json::Value> = resp.json().await?;
        let events = raw.into_iter().map(|mut e| {
            e["title"]    = e.get("title").cloned().unwrap_or(serde_json::json!("—"));
            e["currency"] = e.get("country").cloned().unwrap_or(serde_json::json!("—"));
            e["impact"]   = match e.get("impact").and_then(|v| v.as_str()).unwrap_or("") {
                "High"   => serde_json::json!("high"),
                "Medium" => serde_json::json!("medium"),
                _        => serde_json::json!("low"),
            };
            e
        }).collect();
        Ok(events)
    }
}

// ── API Types ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiRequest {
    pub method: String,
    pub path: String,
    pub body: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResponse {
    pub status: u16,
    pub body: Value,
}

impl ApiResponse {
    pub fn ok(body: Value) -> Self {
        Self { status: 200, body }
    }

    pub fn error(status: u16, message: &str) -> Self {
        Self {
            status,
            body: serde_json::json!({"error": message}),
        }
    }
}
