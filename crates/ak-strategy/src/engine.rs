use std::sync::Arc;

use ak_common::instrument::Tick;
use ak_events::bus::{EventBus, InMemoryEventBus};
use ak_events::envelope::EventEnvelope;
use ak_events::topic::EventTopic;
use tokio::sync::{Mutex, RwLock};
use tokio::task::JoinSet;
use tracing::{debug, info};

use crate::framework::{Signal, Strategy};
use crate::strategies::{
    Akts1Strategy, Akts2Strategy, Akts3Strategy,
    MeanReversionStrategy, MomentumStrategy, StatArbStrategy,
};

// ── Per-strategy wrapper ─────────────────────────────────────────────────────
// Each strategy lives behind its own Mutex so multiple strategies can run
// concurrently on the same tick without serialising against each other.
// Previously a single RwLock<StrategyRegistry> forced WRITE contention on
// every tick event, creating a 64-symbol × N-strategy pile-up.
type StrategySlot = Arc<Mutex<Box<dyn Strategy>>>;

pub struct StrategyEngine {
    event_bus: Arc<InMemoryEventBus>,
    /// Flat list of independently-locked strategies.
    strategies: Arc<RwLock<Vec<StrategySlot>>>,
    running: RwLock<bool>,
}

impl StrategyEngine {
    pub fn new(event_bus: Arc<InMemoryEventBus>) -> Self {
        let strategies: Vec<StrategySlot> = vec![
            Arc::new(Mutex::new(Box::new(Akts1Strategy::new()))),
            Arc::new(Mutex::new(Box::new(MomentumStrategy::new(10, 30)))),
            Arc::new(Mutex::new(Box::new(Akts2Strategy::new()))),
            Arc::new(Mutex::new(Box::new(MeanReversionStrategy::new()))),
            Arc::new(Mutex::new(Box::new(StatArbStrategy::new(60, 2.0, 0.5)))),
            Arc::new(Mutex::new(Box::new(Akts3Strategy::new()))),
        ];

        Self {
            event_bus,
            strategies: Arc::new(RwLock::new(strategies)),
            running: RwLock::new(false),
        }
    }

    pub async fn start(&self) -> anyhow::Result<()> {
        let mut running = self.running.write().await;
        *running = true;
        drop(running);

        let bus_sub   = self.event_bus.clone();
        let bus_pub   = self.event_bus.clone();
        let strategies = self.strategies.clone();

        bus_sub
            .subscribe(
                EventTopic::MarketTick,
                Arc::new(move |event| {
                    let strategies = strategies.clone();
                    let bus        = bus_pub.clone();
                    tokio::spawn(async move {
                        let tick: Tick = match serde_json::from_value(event.payload.clone()) {
                            Ok(t) => t,
                            Err(_) => return,
                        };

                        // ── Concurrent strategy evaluation ───────────────────
                        // Each strategy runs in its own task, holding only its
                        // own Mutex. No shared write lock → zero contention.
                        let slots = strategies.read().await;
                        let mut set = JoinSet::new();

                        for slot in slots.iter().cloned() {
                            let tick_c = tick.clone();
                            set.spawn(async move {
                                let mut s = slot.lock().await;
                                let ctx = crate::framework::StrategyContext {
                                    strategy_id: s.id(),
                                    symbol:      tick_c.symbol.clone(),
                                    asset_class: ak_common::asset::AssetClass::Cfd,
                                    parameters:  s.parameters_schema(),
                                };
                                s.on_tick(&tick_c, &ctx).await
                            });
                        }
                        drop(slots);

                        // Collect signals, publish non-None results.
                        while let Some(res) = set.join_next().await {
                            if let Ok(Some(signal)) = res {
                                debug!(
                                    strategy = %signal.strategy_id,
                                    symbol   = %signal.symbol,
                                    direction = ?signal.direction,
                                    "strategy signal"
                                );
                                if let Ok(payload) = serde_json::to_value(&signal) {
                                    let evt = EventEnvelope::new(
                                        EventTopic::StrategySignal,
                                        "ak-strategy",
                                        payload,
                                    );
                                    let _ = bus.publish(evt).await;
                                }
                            }
                        }
                    });
                }),
            )
            .await;

        info!("strategy engine started — {} strategies (concurrent per-strategy locking)",
              self.strategies.read().await.len());
        Ok(())
    }

    pub async fn stop(&self) -> anyhow::Result<()> {
        let mut r = self.running.write().await;
        *r = false;
        Ok(())
    }

    pub async fn publish_signal(&self, signal: &Signal) -> anyhow::Result<()> {
        let payload = serde_json::to_value(signal)?;
        let event = EventEnvelope::new(EventTopic::StrategySignal, "ak-strategy", payload);
        self.event_bus.publish(event).await?;
        Ok(())
    }

    pub async fn list_strategies(&self) -> Vec<(uuid::Uuid, String)> {
        let slots = self.strategies.read().await;
        let mut out = Vec::with_capacity(slots.len());
        for slot in slots.iter() {
            let s = slot.lock().await;
            out.push((s.id(), s.name().to_string()));
        }
        out
    }
}

// StrategyRegistry is defined and fully implemented in framework.rs.
