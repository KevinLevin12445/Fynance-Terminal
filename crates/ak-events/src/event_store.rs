use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::envelope::EventEnvelope;
use crate::topic::EventTopic;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredEvent {
    pub id: Uuid,
    pub topic: String,
    pub source: String,
    pub payload: serde_json::Value,
    pub timestamp: DateTime<Utc>,
    pub correlation_id: Option<Uuid>,
}

impl From<&EventEnvelope> for StoredEvent {
    fn from(e: &EventEnvelope) -> Self {
        Self {
            id: e.id,
            topic: e.topic.as_str().to_string(),
            source: e.source.clone(),
            payload: e.payload.clone(),
            timestamp: e.timestamp,
            correlation_id: e.correlation_id,
        }
    }
}

pub struct InMemoryEventStore {
    events: parking_lot::RwLock<Vec<StoredEvent>>,
    capacity: usize,
}

impl InMemoryEventStore {
    pub fn new(capacity: usize) -> Self {
        Self {
            events: parking_lot::RwLock::new(Vec::new()),
            capacity,
        }
    }

    pub fn append(&self, event: &EventEnvelope) {
        let mut store = self.events.write();
        store.push(StoredEvent::from(event));
        if store.len() > self.capacity {
            let drain = store.len() - self.capacity;
            store.drain(0..drain);
        }
    }

    pub fn replay(&self, topic: Option<&str>, since: Option<DateTime<Utc>>) -> Vec<StoredEvent> {
        let store = self.events.read();
        store
            .iter()
            .filter(|e| {
                topic.map(|t| e.topic == t).unwrap_or(true)
                    && since.map(|s| e.timestamp >= s).unwrap_or(true)
            })
            .cloned()
            .collect()
    }

    pub fn recover(&self, count: usize) -> Vec<StoredEvent> {
        let store = self.events.read();
        store.iter().rev().take(count).cloned().collect()
    }
}

pub fn parse_topic(s: &str) -> Option<EventTopic> {
    EventTopic::parse(s)
}
