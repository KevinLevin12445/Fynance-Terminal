use std::sync::Arc;

use ak_common::instrument::Tick;
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Compact circular buffer for recent mid-prices (no heap realloc after init).
#[derive(Clone)]
pub struct PriceRing {
    buf: Vec<f64>,
    head: usize,
    len: usize,
    capacity: usize,
}

impl PriceRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: vec![0.0; capacity],
            head: 0,
            len: 0,
            capacity,
        }
    }

    pub fn push(&mut self, v: f64) {
        self.buf[self.head] = v;
        self.head = (self.head + 1) % self.capacity;
        if self.len < self.capacity {
            self.len += 1;
        }
    }

    /// Returns slice in chronological order (oldest → newest).
    pub fn as_vec(&self) -> Vec<f64> {
        if self.len == 0 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.len);
        let start = if self.len < self.capacity {
            0
        } else {
            self.head
        };
        for i in 0..self.len {
            out.push(self.buf[(start + i) % self.capacity]);
        }
        out
    }

    pub fn last(&self) -> Option<f64> {
        if self.len == 0 {
            return None;
        }
        let idx = if self.head == 0 {
            self.capacity - 1
        } else {
            self.head - 1
        };
        Some(self.buf[idx])
    }

    pub fn first(&self) -> Option<f64> {
        if self.len == 0 {
            return None;
        }
        let start = if self.len < self.capacity {
            0
        } else {
            self.head
        };
        Some(self.buf[start])
    }
}

/// Volume ring: tracks raw volumes per tick for relative-volume computation.
#[derive(Clone)]
pub struct VolumeRing {
    buf: Vec<f64>,
    head: usize,
    len: usize,
    capacity: usize,
}

impl VolumeRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: vec![0.0; capacity],
            head: 0,
            len: 0,
            capacity,
        }
    }

    pub fn push(&mut self, v: f64) {
        self.buf[self.head] = v;
        self.head = (self.head + 1) % self.capacity;
        if self.len < self.capacity {
            self.len += 1;
        }
    }

    pub fn mean(&self) -> f64 {
        if self.len == 0 {
            return 0.0;
        }
        self.buf[..self.len].iter().sum::<f64>() / self.len as f64
    }

    pub fn recent_n(&self, n: usize) -> f64 {
        let take = n.min(self.len);
        if take == 0 {
            return 0.0;
        }
        let mut sum = 0.0;
        for i in 0..take {
            let idx = if self.head == 0 {
                self.capacity - 1 - i
            } else {
                (self.head + self.capacity - 1 - i) % self.capacity
            };
            sum += self.buf[idx];
        }
        sum
    }
}

/// Per-symbol live state — one lock-free entry in the DashMap.
#[derive(Clone)]
pub struct SymbolState {
    pub symbol: String,
    pub bid: f64,
    pub ask: f64,
    pub last: f64,
    pub spread_bps: f64,
    pub tick_count: u64,
    pub ticks_per_second: f64,
    /// Price at first tick seen this session.
    pub session_open: f64,
    /// Price 24-ticks ago (used for short-term momentum).
    pub prev_price: f64,
    /// Percent change from session open.
    pub change_pct: f64,
    /// Percent change last 24 ticks.
    pub short_change_pct: f64,
    /// Cumulative tick volume this session.
    pub session_volume: f64,
    /// Ring of last 256 mid prices.
    pub price_ring: PriceRing,
    /// Ring of last 256 tick volumes.
    pub vol_ring: VolumeRing,
    /// Running returns ring (mid-to-mid) for volatility computation.
    pub return_ring: PriceRing,
    /// Realized volatility (annualised std of recent returns).
    pub realized_vol: f64,
    /// Highest bid seen this session.
    pub session_high: f64,
    /// Lowest bid seen this session.
    pub session_low: f64,
    /// Timestamp of most recent tick.
    pub last_update: DateTime<Utc>,
    /// Monotone tick counter at time tracking started (for tps).
    pub count_start: u64,
    /// Wall-clock time of first tick.
    pub first_tick_at: DateTime<Utc>,
}

impl SymbolState {
    pub fn new(symbol: &str, bid: f64, ask: f64, last: f64, volume: f64, ts: DateTime<Utc>) -> Self {
        let mid = (bid + ask) / 2.0;
        let spread_bps = if mid > 0.0 {
            (ask - bid) / mid * 10_000.0
        } else {
            0.0
        };
        let mut price_ring = PriceRing::new(256);
        let mut vol_ring = VolumeRing::new(256);
        price_ring.push(mid);
        vol_ring.push(volume);
        Self {
            symbol: symbol.to_string(),
            bid,
            ask,
            last,
            spread_bps,
            tick_count: 1,
            ticks_per_second: 0.0,
            session_open: mid,
            prev_price: mid,
            change_pct: 0.0,
            short_change_pct: 0.0,
            session_volume: volume,
            price_ring,
            vol_ring,
            return_ring: PriceRing::new(256),
            realized_vol: 0.0,
            session_high: mid,
            session_low: mid,
            last_update: ts,
            count_start: 0,
            first_tick_at: ts,
        }
    }

    pub fn update(&mut self, bid: f64, ask: f64, last: f64, volume: f64, ts: DateTime<Utc>) {
        let mid = (bid + ask) / 2.0;
        let prev_mid = (self.bid + self.ask) / 2.0;

        // Compute log return for volatility.
        if prev_mid > 0.0 && mid > 0.0 {
            let ret = (mid / prev_mid).ln();
            self.return_ring.push(ret);
        }

        // Save 24-tick-ago price before updating ring.
        if self.tick_count.is_multiple_of(24) {
            self.prev_price = self.price_ring.first().unwrap_or(self.session_open);
        }

        self.price_ring.push(mid);
        self.vol_ring.push(volume);

        let elapsed_secs = {
            let d = ts - self.first_tick_at;
            d.num_milliseconds().max(1) as f64 / 1000.0
        };

        self.tick_count += 1;
        self.ticks_per_second = (self.tick_count - self.count_start) as f64 / elapsed_secs;
        self.bid = bid;
        self.ask = ask;
        self.last = last;
        self.spread_bps = if mid > 0.0 {
            (ask - bid) / mid * 10_000.0
        } else {
            0.0
        };
        self.session_volume += volume;
        self.last_update = ts;

        if mid > self.session_high {
            self.session_high = mid;
        }
        if mid < self.session_low {
            self.session_low = mid;
        }

        if self.session_open > 0.0 {
            self.change_pct = (mid - self.session_open) / self.session_open * 100.0;
        }
        if self.prev_price > 0.0 {
            self.short_change_pct = (mid - self.prev_price) / self.prev_price * 100.0;
        }

        // Realized vol: annualised std of return ring.
        let returns = self.return_ring.as_vec();
        if returns.len() >= 10 {
            let mean = returns.iter().sum::<f64>() / returns.len() as f64;
            let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>()
                / returns.len() as f64;
            // Annualise: assume 250 ticks/minute rough proxy — use sqrt(252 * 1440) for daily.
            self.realized_vol = var.sqrt() * (252.0_f64 * 1440.0).sqrt();
        }
    }

    /// Relative volume: recent N ticks vol vs historical mean.
    pub fn relative_volume(&self, recent_n: usize) -> f64 {
        let hist_mean = self.vol_ring.mean();
        if hist_mean <= 0.0 {
            return 1.0;
        }
        let recent = self.vol_ring.recent_n(recent_n);
        let recent_avg = if recent_n > 0 {
            recent / recent_n as f64
        } else {
            0.0
        };
        recent_avg / hist_mean
    }

    /// ATR proxy: session_high - session_low relative to mid.
    pub fn atr_proxy_pct(&self) -> f64 {
        let mid = (self.bid + self.ask) / 2.0;
        if mid > 0.0 {
            (self.session_high - self.session_low) / mid * 100.0
        } else {
            0.0
        }
    }
}

/// Enriched stats returned to callers / serialised to API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickStats {
    pub symbol: String,
    pub last_price: f64,
    pub bid: f64,
    pub ask: f64,
    pub spread_bps: f64,
    pub tick_count: u64,
    pub ticks_per_second: f64,
    pub last_update: DateTime<Utc>,
    // --- New fields ---
    pub change_pct: f64,
    pub short_change_pct: f64,
    pub session_volume: f64,
    pub relative_volume: f64,
    pub realized_vol: f64,
    pub session_high: f64,
    pub session_low: f64,
    pub atr_pct: f64,
}

pub struct TickEngine {
    states: DashMap<String, SymbolState>,
}

impl Default for TickEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TickEngine {
    pub fn new() -> Self {
        Self {
            states: DashMap::new(),
        }
    }

    pub fn ingest(&self, tick: Tick) {
        let symbol = tick.symbol.clone();
        let bid = decimal_to_f64(tick.bid);
        let ask = decimal_to_f64(tick.ask);
        let last = tick.last.map(decimal_to_f64).unwrap_or((bid + ask) / 2.0);
        let volume = tick.volume.map(decimal_to_f64).unwrap_or(1.0);
        let ts = tick.timestamp;

        if let Some(mut state) = self.states.get_mut(&symbol) {
            state.update(bid, ask, last, volume, ts);
        } else {
            self.states
                .insert(symbol.clone(), SymbolState::new(&symbol, bid, ask, last, volume, ts));
        }
    }

    pub fn get(&self, symbol: &str) -> Option<Tick> {
        self.states.get(symbol).map(|s| Tick {
            instrument_id: uuid::Uuid::new_v4(),
            symbol: s.symbol.clone(),
            bid: Decimal::from_f64_retain(s.bid).unwrap_or_default(),
            ask: Decimal::from_f64_retain(s.ask).unwrap_or_default(),
            last: Some(Decimal::from_f64_retain(s.last).unwrap_or_default()),
            volume: Some(Decimal::from_f64_retain(s.session_volume).unwrap_or_default()),
            timestamp: s.last_update,
        })
    }

    pub fn stats(&self, symbol: &str) -> Option<TickStats> {
        self.states.get(symbol).map(|s| symbol_state_to_stats(&s))
    }

    pub fn all_symbols(&self) -> Vec<String> {
        self.states.iter().map(|e| e.key().clone()).collect()
    }

    /// Price history for a symbol — used by momentum and correlation scanners.
    pub fn price_history(&self, symbol: &str) -> Vec<f64> {
        self.states
            .get(symbol)
            .map(|s| s.price_ring.as_vec())
            .unwrap_or_default()
    }

    /// All stats — used by scanner engine to avoid multiple map iterations.
    pub fn all_stats(&self) -> Vec<TickStats> {
        self.states
            .iter()
            .map(|e| symbol_state_to_stats(&e))
            .collect()
    }
}

fn symbol_state_to_stats(s: &SymbolState) -> TickStats {
    let rel_vol = s.relative_volume(20);
    TickStats {
        symbol: s.symbol.clone(),
        last_price: s.last,
        bid: s.bid,
        ask: s.ask,
        spread_bps: s.spread_bps,
        tick_count: s.tick_count,
        ticks_per_second: s.ticks_per_second,
        last_update: s.last_update,
        change_pct: s.change_pct,
        short_change_pct: s.short_change_pct,
        session_volume: s.session_volume,
        relative_volume: rel_vol,
        realized_vol: s.realized_vol,
        session_high: s.session_high,
        session_low: s.session_low,
        atr_pct: s.atr_proxy_pct(),
    }
}

fn decimal_to_f64(d: Decimal) -> f64 {
    d.to_string().parse().unwrap_or(0.0)
}

pub fn shared_tick_engine() -> Arc<TickEngine> {
    Arc::new(TickEngine::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    fn make_tick(symbol: &str, bid: f64, ask: f64) -> Tick {
        Tick {
            instrument_id: Uuid::new_v4(),
            symbol: symbol.into(),
            bid: Decimal::from_f64_retain(bid).unwrap_or_default(),
            ask: Decimal::from_f64_retain(ask).unwrap_or_default(),
            last: Some(Decimal::from_f64_retain((bid + ask) / 2.0).unwrap_or_default()),
            volume: Some(dec!(100)),
            timestamp: Utc::now(),
        }
    }

    #[test]
    fn ingests_tick_and_updates_stats() {
        let engine = TickEngine::new();
        engine.ingest(make_tick("EURUSD", 1.0850, 1.0852));
        let stats = engine.stats("EURUSD").unwrap();
        assert!(stats.spread_bps > 0.0, "spread must be positive");
        assert_eq!(stats.tick_count, 1);
    }

    #[test]
    fn tracks_change_pct() {
        let engine = TickEngine::new();
        engine.ingest(make_tick("EURUSD", 1.0850, 1.0852));
        engine.ingest(make_tick("EURUSD", 1.0860, 1.0862));
        let stats = engine.stats("EURUSD").unwrap();
        assert!(
            stats.change_pct > 0.0,
            "price increased, change_pct must be positive"
        );
    }

    #[test]
    fn price_ring_returns_history() {
        let engine = TickEngine::new();
        for i in 0..10 {
            engine.ingest(make_tick("GBPUSD", 1.2500 + i as f64 * 0.0001, 1.2502 + i as f64 * 0.0001));
        }
        let hist = engine.price_history("GBPUSD");
        assert_eq!(hist.len(), 10);
        assert!(hist.last().unwrap() > hist.first().unwrap());
    }

    #[test]
    fn relative_volume_baseline() {
        let engine = TickEngine::new();
        for _ in 0..50 {
            engine.ingest(make_tick("XAUUSD", 2600.0, 2600.5));
        }
        let stats = engine.stats("XAUUSD").unwrap();
        // With uniform volume, relative_volume should be ~1.0.
        assert!(
            (stats.relative_volume - 1.0).abs() < 0.5,
            "uniform volume should yield rel_vol near 1"
        );
    }
}
