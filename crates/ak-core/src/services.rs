use std::sync::Arc;
use std::time::Duration;

use ak_ai::AiService;
use ak_db::DatabasePool;
use ak_events::bus::InMemoryEventBus;
use tokio::sync::RwLock;
use ak_execution::ExecutionEngine;
use ak_intelligence::IntelligenceEngine;
use ak_market_data::{MarketDataConfig, MarketDataService};
use ak_optimization::OptimizationEngine;
use ak_portfolio::PortfolioEngine;
use ak_reporting::ReportingEngine;
use ak_research::ResearchEngine;
use ak_risk::{RiskEngine, RiskLimitsConfig};
use ak_strategy::StrategyEngine;
use ak_volatility::VolatilityLab;
use ak_yield::YieldAnalytics;

use crate::config::AppConfig;

#[derive(Clone)]
pub struct ServiceRegistry {
    /// `RwLock` (not a plain `Option`) so connectivity can be re-established
    /// after startup. A bare `Option<Arc<DatabasePool>>` captured once at
    /// boot would freeze "offline" in the UI forever if Postgres simply
    /// wasn't ready yet when the app launched (e.g. Docker Desktop still
    /// starting the container) — see `spawn_db_watchdog` below.
    db: Arc<RwLock<Option<Arc<DatabasePool>>>>,
    db_url: Arc<String>,
    pub market_data: Arc<MarketDataService>,
    pub portfolio: Arc<PortfolioEngine>,
    pub risk: Arc<RiskEngine>,
    pub execution: Arc<ExecutionEngine>,
    pub research: Arc<ResearchEngine>,
    pub intelligence: Arc<IntelligenceEngine>,
    pub yield_analytics: Arc<YieldAnalytics>,
    pub volatility: Arc<VolatilityLab>,
    pub strategy: Arc<StrategyEngine>,
    pub reporting: Arc<ReportingEngine>,
    pub optimization: Arc<OptimizationEngine>,
    pub ai: Arc<AiService>,
}

impl ServiceRegistry {
    pub async fn new(config: &AppConfig, event_bus: Arc<InMemoryEventBus>) -> anyhow::Result<Self> {
        let md_config = MarketDataConfig {
            mt5_enabled: config.mt5_enabled,
            mt5_host: config.mt5_host.clone(),
            mt5_port: config.mt5_port,
            poll_interval_ms: 250,
            max_poll_symbols: 64,
        };
        let market_data = Arc::new(MarketDataService::new(&md_config, event_bus.clone()).await?);
        let mt5_bridge = market_data.mt5_bridge();
        let db = match DatabasePool::connect(&config.database_url).await {
            Ok(pool) => Some(Arc::new(pool)),
            Err(e) => {
                tracing::warn!(error = %e, "PostgreSQL unavailable at startup — will keep retrying in background");
                None
            }
        };
        let db = Arc::new(RwLock::new(db));
        let db_url = Arc::new(config.database_url.clone());
        let portfolio = Arc::new(PortfolioEngine::new(event_bus.clone()));
        let risk_limits = RiskLimitsConfig {
            max_position_size_pct: config.risk_limits.max_position_size_pct,
            max_daily_drawdown_pct: config.risk_limits.max_daily_drawdown_pct,
            max_var_pct: config.risk_limits.max_var_pct,
            max_leverage: config.risk_limits.max_leverage,
        };
        let risk = Arc::new(RiskEngine::new(&risk_limits, event_bus.clone()));
        let execution = Arc::new(ExecutionEngine::new(event_bus.clone(), mt5_bridge.clone()));
        let research = Arc::new(ResearchEngine::new(&config.python_analytics_url, mt5_bridge));
        let intelligence = Arc::new(IntelligenceEngine::new());
        let yield_analytics = Arc::new(YieldAnalytics::new());
        let volatility = Arc::new(VolatilityLab::new());
        let strategy = Arc::new(StrategyEngine::new(event_bus.clone()));
        let reporting = Arc::new(ReportingEngine::new());
        let optimization = Arc::new(OptimizationEngine::new(&config.python_analytics_url));
        let ai = Arc::new(AiService::new(&config.python_analytics_url));

        Ok(Self {
            db,
            db_url,
            market_data,
            portfolio,
            risk,
            execution,
            research,
            intelligence,
            yield_analytics,
            volatility,
            strategy,
            reporting,
            optimization,
            ai,
        })
    }

    pub async fn start_all(&self) -> anyhow::Result<()> {
        self.market_data.start().await?;
        self.strategy.start().await?;
        self.spawn_db_watchdog();
        Ok(())
    }

    pub async fn stop_all(&self) -> anyhow::Result<()> {
        self.market_data.stop().await?;
        self.strategy.stop().await?;
        Ok(())
    }

    /// Returns a live pool handle, or `None` if Postgres is currently down.
    /// Use this instead of a cached boolean — it reflects the *current*
    /// state of `db`, which the watchdog below keeps fresh.
    pub async fn db_handle(&self) -> Option<Arc<DatabasePool>> {
        self.db.read().await.clone()
    }

    /// True connectivity check for health/preflight endpoints: confirms the
    /// pool is both present *and* actually answering queries right now,
    /// rather than merely "was constructed at some point in the past".
    pub async fn db_is_live(&self) -> bool {
        match self.db.read().await.as_ref() {
            Some(pool) => pool.ping().await,
            None => false,
        }
    }

    /// Background reconnect/liveness loop for PostgreSQL.
    ///
    /// Two failure modes this closes, neither of which a one-shot connect
    /// at startup can handle:
    ///   1. Postgres isn't ready yet when the app launches (Docker Desktop
    ///      still starting the container) → `db` stays `None` forever.
    ///   2. Postgres was up, the pool was built, then the container/host
    ///      drops later → `Option::is_some()` still reads `true` even
    ///      though every query now fails.
    ///
    /// Runs every 10s for the life of the process; cheap (`SELECT 1` or a
    /// single connect attempt) and bounded (`ping` has its own 2s timeout),
    /// so it can never block the gateway or pile up concurrent attempts.
    fn spawn_db_watchdog(&self) {
        let db = self.db.clone();
        let db_url = self.db_url.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(10));
            loop {
                interval.tick().await;
                let is_connected = db.read().await.is_some();
                if is_connected {
                    // Verify the existing pool hasn't silently died.
                    let dead = match db.read().await.as_ref() {
                        Some(pool) => !pool.ping().await,
                        None => false,
                    };
                    if dead {
                        tracing::warn!("PostgreSQL connection lost — will attempt reconnect");
                        *db.write().await = None;
                    }
                } else {
                    // Not connected — attempt to (re)establish.
                    match DatabasePool::connect(&db_url).await {
                        Ok(pool) => {
                            tracing::info!("PostgreSQL reconnected — persistence re-enabled");
                            *db.write().await = Some(Arc::new(pool));
                        }
                        Err(e) => {
                            tracing::debug!(error = %e, "PostgreSQL still unavailable");
                        }
                    }
                }
            }
        });
    }
}
