use std::sync::Arc;

use async_trait::async_trait;
use dashmap::DashMap;
use tokio::sync::{broadcast, RwLock};
use tracing::{debug, warn};

use crate::envelope::EventEnvelope;
use crate::topic::EventTopic;

pub type EventHandler = Arc<dyn Fn(EventEnvelope) + Send + Sync>;

#[async_trait]
pub trait EventBus: Send + Sync {
    async fn publish(&self, event: EventEnvelope) -> Result<(), EventBusError>;
    async fn subscribe(&self, topic: EventTopic, handler: EventHandler);
    async fn unsubscribe(&self, topic: EventTopic, handler_id: u64);
}

#[derive(Debug, thiserror::Error)]
pub enum EventBusError {
    #[error("publish failed: {0}")]
    Publish(String),
    #[error("no subscribers for topic: {0}")]
    NoSubscribers(String),
}

pub struct InMemoryEventBus {
    channels: DashMap<EventTopic, broadcast::Sender<EventEnvelope>>,
    handlers: DashMap<EventTopic, Vec<(u64, EventHandler)>>,
    next_handler_id: RwLock<u64>,
    capacity: usize,
}

impl InMemoryEventBus {
    pub fn new(capacity: usize) -> Self {
        Self {
            channels: DashMap::new(),
            handlers: DashMap::new(),
            next_handler_id: RwLock::new(0),
            capacity,
        }
    }

    fn get_or_create_channel(&self, topic: &EventTopic) -> broadcast::Sender<EventEnvelope> {
        self.channels
            .entry(topic.clone())
            .or_insert_with(|| broadcast::channel(self.capacity).0)
            .clone()
    }

    pub fn subscribe_channel(&self, topic: EventTopic) -> broadcast::Receiver<EventEnvelope> {
        self.get_or_create_channel(&topic).subscribe()
    }
}

impl Default for InMemoryEventBus {
    fn default() -> Self {
        Self::new(4096)
    }
}

#[async_trait]
impl EventBus for InMemoryEventBus {
    async fn publish(&self, event: EventEnvelope) -> Result<(), EventBusError> {
        let topic = event.topic.clone();
        debug!(topic = %topic.as_str(), event_id = %event.id, "publishing event");

        let sender = self.get_or_create_channel(&topic);
        if sender.receiver_count() == 0 {
            if let Some(topic_handlers) = self.handlers.get(&topic) {
                if topic_handlers.is_empty() {
                    warn!(topic = %topic.as_str(), "no subscribers");
                }
            }
        }

        let _ = sender.send(event.clone());

        if let Some(topic_handlers) = self.handlers.get(&topic) {
            for (_, handler) in topic_handlers.iter() {
                handler(event.clone());
            }
        }

        Ok(())
    }

    async fn subscribe(&self, topic: EventTopic, handler: EventHandler) {
        let mut next_id = self.next_handler_id.write().await;
        let handler_id = *next_id;
        *next_id += 1;
        drop(next_id);

        self.handlers
            .entry(topic.clone())
            .or_default()
            .push((handler_id, handler));

        self.get_or_create_channel(&topic);
        debug!(topic = %topic.as_str(), handler_id, "subscribed handler");
    }

    async fn unsubscribe(&self, topic: EventTopic, handler_id: u64) {
        if let Some(mut topic_handlers) = self.handlers.get_mut(&topic) {
            topic_handlers.retain(|(id, _)| *id != handler_id);
        }
    }
}

pub fn create_event_bus() -> Arc<InMemoryEventBus> {
    Arc::new(InMemoryEventBus::default())
}
