use std::sync::Arc;

use ak_events::bus::{EventBus, InMemoryEventBus};
use ak_events::envelope::EventEnvelope;
use ak_events::topic::EventTopic;
use tokio::sync::RwLock;
use tokio::time::{interval, Duration};
use tracing::debug;

pub struct TaskScheduler {
    event_bus: Arc<InMemoryEventBus>,
    running: RwLock<bool>,
}

impl TaskScheduler {
    pub fn new(event_bus: Arc<InMemoryEventBus>) -> Self {
        Self {
            event_bus,
            running: RwLock::new(false),
        }
    }

    pub async fn start(&self) -> anyhow::Result<()> {
        let mut running = self.running.write().await;
        if *running {
            return Ok(());
        }
        *running = true;
        drop(running);

        let bus = self.event_bus.clone();
        tokio::spawn(async move {
            let mut ticker = interval(Duration::from_secs(30));
            loop {
                ticker.tick().await;
                let event = EventEnvelope::new(
                    EventTopic::SystemHealth,
                    "ak-scheduler",
                    serde_json::json!({"heartbeat": true}),
                );
                if bus.publish(event).await.is_err() {
                    break;
                }
                debug!("scheduler heartbeat");
            }
        });

        Ok(())
    }

    pub async fn stop(&self) -> anyhow::Result<()> {
        let mut running = self.running.write().await;
        *running = false;
        Ok(())
    }
}
