use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ak_events::bus::InMemoryEventBus;
use ak_events::topic::EventTopic;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

/// Spawns two categories of listener:
///
/// A) **Tick batcher** — collects `MarketTick` events for 100 ms, then emits
///    a single `ak-ticks` batch payload to the WebView.  Without batching:
///    64 symbols × 4 Hz = 256 IPC calls/s → Chromium JS event-loop overwhelmed.
///    With 100 ms batching: max 10 batches/s regardless of symbol count.
///
/// B) **Priority bridge** — forwards `OrderFill`, `StrategySignal`, `RiskAlert`,
///    `PortfolioUpdate`, and `SystemHealth` immediately, since these are low-
///    frequency but actionable events that must not be delayed.
pub fn start_event_bridge(app: AppHandle, event_bus: Arc<InMemoryEventBus>) {
    // ── A: Tick batcher ───────────────────────────────────────────────────
    let mut tick_rx = event_bus.subscribe_channel(EventTopic::MarketTick);
    let handle_ticks = app.clone();

    tauri::async_runtime::spawn(async move {
        // symbol → latest tick payload (last-write-wins within the window)
        let batch: Arc<Mutex<HashMap<String, serde_json::Value>>> =
            Arc::new(Mutex::new(HashMap::new()));

        // Flush task: drains batch and emits every 100 ms
        let batch_flush = batch.clone();
        let handle_flush = handle_ticks.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval =
                tokio::time::interval(Duration::from_millis(100));
            loop {
                interval.tick().await;
                let mut guard = batch_flush.lock().await;
                if guard.is_empty() {
                    continue;
                }
                let ticks: Vec<serde_json::Value> = guard.drain().map(|(_, v)| v).collect();
                let _ = handle_flush.emit(
                    "ak-ticks",
                    serde_json::json!({ "ticks": ticks }),
                );
            }
        });

        // Ingestion task: receives ticks and upserts into batch map
        loop {
            match tick_rx.recv().await {
                Ok(event) => {
                    let symbol = event
                        .payload
                        .get("symbol")
                        .and_then(|v| v.as_str())
                        .unwrap_or("_unknown")
                        .to_string();
                    let wrapped = serde_json::json!({
                        "topic":     "market.tick",
                        "payload":   event.payload,
                        "timestamp": event.timestamp.to_rfc3339(),
                        "source":    event.source,
                        "id":        event.id,
                    });
                    batch.lock().await.insert(symbol, wrapped);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });

    // ── B: Priority bridge (everything else) ──────────────────────────────
    let priority_topics = [
        EventTopic::OrderNew,
        EventTopic::OrderFill,
        EventTopic::StrategySignal,
        EventTopic::RiskAlert,
        EventTopic::PortfolioUpdate,
        EventTopic::SystemHealth,
        EventTopic::MarketBar, // order-book snapshots (already at 2 s cadence)
    ];

    for topic in priority_topics {
        let mut rx = event_bus.subscribe_channel(topic);
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(event) => {
                        let payload = serde_json::json!({
                            "topic":     event.topic_str(),
                            "payload":   event.payload,
                            "timestamp": event.timestamp.to_rfc3339(),
                            "source":    event.source,
                            "id":        event.id,
                        });
                        let _ = handle.emit("ak-event", payload);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        });
    }
}
