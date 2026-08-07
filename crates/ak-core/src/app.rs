use std::sync::Arc;

use ak_events::bus::create_event_bus;
use ak_events::bus::InMemoryEventBus;
use ak_events::event_store::InMemoryEventStore;
use ak_events::redis_bus::RedisEventBus;
use tracing::{info, warn, Level};
use tracing_subscriber::FmtSubscriber;

use crate::config::AppConfig;
use crate::gateway::ApiGateway;
use crate::scheduler::TaskScheduler;
use crate::services::ServiceRegistry;

pub struct AkTerminalApp {
    pub config: AppConfig,
    pub event_bus: Arc<InMemoryEventBus>,
    pub event_store: Arc<InMemoryEventStore>,
    pub redis_bus: Option<Arc<RedisEventBus>>,
    pub services: ServiceRegistry,
    pub gateway: ApiGateway,
    pub scheduler: TaskScheduler,
}

impl AkTerminalApp {
    pub async fn new(config: AppConfig) -> anyhow::Result<Self> {
        init_logging(&config.log_level);

        info!("initializing AK-TERMINAL");

        let event_bus = create_event_bus();
        let event_store = Arc::new(InMemoryEventStore::new(50_000));
        let redis_bus = if let Some(ref url) = config.redis_url {
            match RedisEventBus::new(url, event_bus.clone()).await {
                Ok(bus) => Some(Arc::new(bus)),
                Err(e) => {
                    warn!(error = %e, "redis unavailable — using in-memory event bus only");
                    None
                }
            }
        } else {
            None
        };
        let services = ServiceRegistry::new(&config, event_bus.clone()).await?;
        let redis_available = redis_bus.is_some();
        let gateway = ApiGateway::new(services.clone(), event_store.clone(), redis_available);
        let scheduler = TaskScheduler::new(event_bus.clone());

        Ok(Self {
            config,
            event_bus,
            event_store,
            redis_bus,
            services,
            gateway,
            scheduler,
        })
    }

    pub async fn start(&self) -> anyhow::Result<()> {
        info!("starting AK-TERMINAL services");
        if let Some(redis) = &self.redis_bus {
            redis.clone().start_subscriber().await?;
        }
        self.services.start_all().await?;
        self.scheduler.start().await?;
        info!("AK-TERMINAL ready");
        Ok(())
    }

    pub async fn shutdown(&self) -> anyhow::Result<()> {
        info!("shutting down AK-TERMINAL");
        self.scheduler.stop().await?;
        self.services.stop_all().await?;
        Ok(())
    }
}

fn init_logging(level: &str) {
    let filter = match level {
        "trace" => Level::TRACE,
        "debug" => Level::DEBUG,
        "warn" => Level::WARN,
        "error" => Level::ERROR,
        _ => Level::INFO,
    };

    let subscriber = FmtSubscriber::builder()
        .with_max_level(filter)
        .with_target(true)
        .finish();

    let _ = tracing::subscriber::set_global_default(subscriber);
}
