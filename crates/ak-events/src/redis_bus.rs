use std::sync::Arc;

use async_trait::async_trait;
use futures_util::StreamExt;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use tracing::{debug, info, warn};

use crate::bus::{EventBus, EventBusError, EventHandler};
use crate::envelope::EventEnvelope;
use crate::topic::EventTopic;

pub struct RedisEventBus {
    redis_url: String,
    conn: ConnectionManager,
    local: Arc<super::bus::InMemoryEventBus>,
    channel_prefix: String,
}

impl RedisEventBus {
    pub async fn new(redis_url: &str, local: Arc<super::bus::InMemoryEventBus>) -> anyhow::Result<Self> {
        let client = redis::Client::open(redis_url)?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self {
            redis_url: redis_url.to_string(),
            conn,
            local,
            channel_prefix: "ak-terminal".into(),
        })
    }

    fn channel_name(&self, topic: &EventTopic) -> String {
        format!("{}:{}", self.channel_prefix, topic.as_str())
    }

    pub async fn start_subscriber(self: Arc<Self>) -> anyhow::Result<()> {
        let redis_url = self.redis_url.clone();
        let local = self.local.clone();
        let prefix = self.channel_prefix.clone();
        tokio::spawn(async move {
            loop {
                match run_pubsub_loop(&redis_url, &prefix, local.clone()).await {
                    Ok(()) => {}
                    Err(e) => {
                        warn!(error = %e, "redis pubsub loop ended — reconnecting");
                        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                    }
                }
            }
        });
        info!("redis pub/sub subscriber started");
        Ok(())
    }
}

async fn run_pubsub_loop(
    redis_url: &str,
    prefix: &str,
    local: Arc<super::bus::InMemoryEventBus>,
) -> anyhow::Result<()> {
    let client = redis::Client::open(redis_url)?;
    let mut pubsub = client.get_async_pubsub().await?;
    let topics = [
        EventTopic::MarketTick,
        EventTopic::MarketBar,
        EventTopic::OrderNew,
        EventTopic::OrderFill,
        EventTopic::StrategySignal,
        EventTopic::RiskAlert,
        EventTopic::PortfolioUpdate,
        EventTopic::SystemHealth,
    ];
    for topic in &topics {
        let channel = format!("{prefix}:{}", topic.as_str());
        pubsub.subscribe(channel).await?;
    }
    let mut stream = pubsub.on_message();
    while let Some(msg) = stream.next().await {
        let payload: String = msg.get_payload()?;
        if let Ok(event) = serde_json::from_str::<EventEnvelope>(&payload) {
            let _ = local.publish(event).await;
        }
    }
    Ok(())
}

#[async_trait]
impl EventBus for RedisEventBus {
    async fn publish(&self, event: EventEnvelope) -> Result<(), EventBusError> {
        self.local.publish(event.clone()).await?;
        let channel = self.channel_name(&event.topic);
        let payload = serde_json::to_string(&event)
            .map_err(|e| EventBusError::Publish(e.to_string()))?;
        let mut conn = self.conn.clone();
        conn.publish::<_, _, ()>(&channel, payload)
            .await
            .map_err(|e| EventBusError::Publish(e.to_string()))?;
        debug!(channel = %channel, "published to redis");
        Ok(())
    }

    async fn subscribe(&self, topic: EventTopic, handler: EventHandler) {
        self.local.subscribe(topic, handler).await;
    }

    async fn unsubscribe(&self, topic: EventTopic, handler_id: u64) {
        self.local.unsubscribe(topic, handler_id).await;
    }
}
