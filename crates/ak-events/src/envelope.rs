use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::topic::EventTopic;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub id: Uuid,
    pub topic: EventTopic,
    pub timestamp: DateTime<Utc>,
    pub source: String,
    pub payload: Value,
    pub correlation_id: Option<Uuid>,
}

impl EventEnvelope {
    pub fn new(topic: EventTopic, source: impl Into<String>, payload: Value) -> Self {
        Self {
            id: Uuid::new_v4(),
            topic,
            timestamp: Utc::now(),
            source: source.into(),
            payload,
            correlation_id: None,
        }
    }

    pub fn with_correlation(mut self, correlation_id: Uuid) -> Self {
        self.correlation_id = Some(correlation_id);
        self
    }

    pub fn topic_str(&self) -> &'static str {
        self.topic.as_str()
    }
}
