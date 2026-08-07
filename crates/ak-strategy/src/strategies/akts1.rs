/// AKTS-1 — AK Trend System 1
///
/// Donchian channel breakout + ADX regime filter + ATR trailing stop.
/// Funciona en TODOS los activos (Forex, Crypto, Índices, Commodities, CFDs).
///
/// Diseñado para mínimo overfitting — solo 4 parámetros con backing teórico:
///   breakout_period  : 50   (Donchian lookback — Turtle Trading)
///   adx_period       : 14   (Wilder estándar)
///   adx_threshold    : 22.0 (mercado debe estar en tendencia)
///   atr_multiplier   : 2.5  (trailing stop distancia)
///
/// Referencias: Moskowitz/Ooi/Pedersen "Time Series Momentum" (JFE 2012),
///              Curtis Faith "Way of the Turtle" (2007).
use std::collections::VecDeque;

use async_trait::async_trait;
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};
use ak_common::time::now;

use crate::framework::{Signal, SignalDirection, Strategy, StrategyContext};
use crate::signals::{adx, atr_wilder, donchian_channel, efficiency_ratio};

// ─────────────────────────────────────────────────────────────────────────────
// State machine
// ─────────────────────────────────────────────────────────────────────────────

#[allow(dead_code)]
#[derive(Debug, Clone)]
enum PositionState {
    Flat,
    Long {
        entry_price:        f64,
        trail_stop:         f64,
        highest_since_entry: f64,
    },
    Short {
        entry_price:       f64,
        trail_stop:        f64,
        lowest_since_entry: f64,
    },
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy struct
// ─────────────────────────────────────────────────────────────────────────────

pub struct Akts1Strategy {
    id: Uuid,

    // OHLC rolling history (ring buffers — O(1) push/pop, no memmove)
    closes: VecDeque<f64>,
    highs:  VecDeque<f64>,
    lows:   VecDeque<f64>,

    // Parameters
    breakout_period: usize,  // 50
    adx_period:      usize,  // 14
    adx_threshold:   f64,    // 22.0
    atr_multiplier:  f64,    // 2.5
    er_threshold:    f64,    // 0.25 (Kaufman Efficiency Ratio floor)

    // State
    state:       PositionState,
    history_cap: usize,      // 300 bars
}

impl Default for Akts1Strategy {
    fn default() -> Self {
        Self::new()
    }
}

impl Akts1Strategy {
    pub fn new() -> Self {
        Self {
            id:              Uuid::new_v4(),
            closes:          VecDeque::new(),
            highs:           VecDeque::new(),
            lows:            VecDeque::new(),
            breakout_period: 50,
            adx_period:      14,
            adx_threshold:   22.0,
            atr_multiplier:  2.5,
            er_threshold:    0.25,
            state:           PositionState::Flat,
            history_cap:     300,
        }
    }

    /// Override defaults — useful for multi-symbol portfolio with shared params.
    pub fn with_params(breakout_period: usize, adx_threshold: f64, atr_multiplier: f64) -> Self {
        let mut s = Self::new();
        s.breakout_period = breakout_period;
        s.adx_threshold   = adx_threshold;
        s.atr_multiplier  = atr_multiplier;
        s
    }

    fn push_ohlc(&mut self, high: f64, low: f64, close: f64) {
        // VecDeque: O(1) push_back + O(1) pop_front — no memmove
        self.closes.push_back(close);
        self.highs.push_back(high);
        self.lows.push_back(low);
        if self.closes.len() > self.history_cap {
            self.closes.pop_front();
            self.highs.pop_front();
            self.lows.pop_front();
        }
    }

    // Core evaluation — called on every new bar.
    fn evaluate(&mut self, ctx: &StrategyContext) -> Option<Signal> {
        // make_contiguous() is O(n) worst-case but only rearranges when the
        // internal ring has wrapped; in steady-state it is a no-op.
        let closes = self.closes.make_contiguous();
        let highs  = self.highs.make_contiguous();
        let lows   = self.lows.make_contiguous();
        let current = *closes.last()?;

        // Need enough bars for all indicators
        let atr_val = atr_wilder(highs, lows, closes, self.adx_period)?;
        let trail_dist = self.atr_multiplier * atr_val;

        // ── UPDATE TRAILING STOP (if in a position) ──────────────────────────
        match &mut self.state {
            PositionState::Long { trail_stop, highest_since_entry, .. } => {
                if current > *highest_since_entry {
                    *highest_since_entry = current;
                    *trail_stop = current - trail_dist;
                }
                if current <= *trail_stop {
                    let stop_price = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id,
                        symbol:      ctx.symbol.clone(),
                        direction:   SignalDirection::Flat,
                        strength:    0.0,
                        entry_price: Some(stop_price),
                        stop_loss:   None,
                        take_profit: None,
                        timestamp:   now(),
                    });
                }
                return None; // still holding
            }
            PositionState::Short { trail_stop, lowest_since_entry, .. } => {
                if current < *lowest_since_entry {
                    *lowest_since_entry = current;
                    *trail_stop = current + trail_dist;
                }
                if current >= *trail_stop {
                    let stop_price = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id,
                        symbol:      ctx.symbol.clone(),
                        direction:   SignalDirection::Flat,
                        strength:    0.0,
                        entry_price: Some(stop_price),
                        stop_loss:   None,
                        take_profit: None,
                        timestamp:   now(),
                    });
                }
                return None; // still holding
            }
            PositionState::Flat => {}
        }

        // ── REGIME FILTER — only enter trending markets ───────────────────────
        let adx_val = adx(highs, lows, closes, self.adx_period)?;
        let er       = efficiency_ratio(closes, 20)?;

        if adx_val < self.adx_threshold || er < self.er_threshold {
            return None; // choppy / ranging — skip
        }

        // ── DONCHIAN BREAKOUT ENTRY ───────────────────────────────────────────
        let (dc_high, dc_low) =
            donchian_channel(highs, lows, self.breakout_period)?;

        let strength = (adx_val / 100.0).clamp(0.0, 1.0);

        if current > dc_high {
            let stop = current - trail_dist;
            self.state = PositionState::Long {
                entry_price:         current,
                trail_stop:          stop,
                highest_since_entry: current,
            };
            return Some(Signal {
                strategy_id: ctx.strategy_id,
                symbol:      ctx.symbol.clone(),
                direction:   SignalDirection::Long,
                strength,
                entry_price: Some(current),
                stop_loss:   Some(stop),
                take_profit: None, // pure trailing — no fixed TP
                timestamp:   now(),
            });
        }

        if current < dc_low {
            let stop = current + trail_dist;
            self.state = PositionState::Short {
                entry_price:        current,
                trail_stop:         stop,
                lowest_since_entry: current,
            };
            return Some(Signal {
                strategy_id: ctx.strategy_id,
                symbol:      ctx.symbol.clone(),
                direction:   SignalDirection::Short,
                strength,
                entry_price: Some(current),
                stop_loss:   Some(stop),
                take_profit: None,
                timestamp:   now(),
            });
        }

        None
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy trait implementation
// ─────────────────────────────────────────────────────────────────────────────

#[async_trait]
impl Strategy for Akts1Strategy {
    fn id(&self) -> Uuid {
        self.id
    }

    fn name(&self) -> &str {
        "AKTS-1 Donchian Trend System"
    }

    fn supported_asset_classes(&self) -> Vec<AssetClass> {
        vec![
            AssetClass::Forex,
            AssetClass::Crypto,
            AssetClass::Commodity,
            AssetClass::Index,
            AssetClass::Cfd,
        ]
    }

    /// Tick handler: AKTS-1 is bar-based — update trailing stop only.
    async fn on_tick(&mut self, tick: &Tick, ctx: &StrategyContext) -> Option<Signal> {
        let price: f64 = {
            let bid: f64 = tick.bid.to_string().parse().unwrap_or(0.0);
            let ask: f64 = tick.ask.to_string().parse().unwrap_or(0.0);
            (bid + ask) / 2.0
        };
        if price <= 0.0 {
            return None;
        }

        // On-tick trailing-stop check — protects open positions between bars
        match &mut self.state {
            PositionState::Long { trail_stop, highest_since_entry, .. } => {
                if price > *highest_since_entry {
                    *highest_since_entry = price;
                    // don't have ATR on tick — keep existing trail distance
                }
                if price <= *trail_stop {
                    let stop_price = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id,
                        symbol:      ctx.symbol.clone(),
                        direction:   SignalDirection::Flat,
                        strength:    0.0,
                        entry_price: Some(stop_price),
                        stop_loss:   None,
                        take_profit: None,
                        timestamp:   now(),
                    });
                }
            }
            PositionState::Short { trail_stop, lowest_since_entry, .. } => {
                if price < *lowest_since_entry {
                    *lowest_since_entry = price;
                }
                if price >= *trail_stop {
                    let stop_price = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id,
                        symbol:      ctx.symbol.clone(),
                        direction:   SignalDirection::Flat,
                        strength:    0.0,
                        entry_price: Some(stop_price),
                        stop_loss:   None,
                        take_profit: None,
                        timestamp:   now(),
                    });
                }
            }
            PositionState::Flat => {}
        }
        None
    }

    /// Bar handler: full Donchian + ADX + ATR evaluation.
    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal> {
        let high:  f64 = bar.high.to_string().parse().unwrap_or(0.0);
        let low:   f64 = bar.low.to_string().parse().unwrap_or(0.0);
        let close: f64 = bar.close.to_string().parse().unwrap_or(0.0);
        if close <= 0.0 {
            return None;
        }
        self.push_ohlc(high, low, close);
        self.evaluate(ctx)
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "breakout_period": self.breakout_period,
            "adx_period":      self.adx_period,
            "adx_threshold":   self.adx_threshold,
            "atr_multiplier":  self.atr_multiplier,
            "er_threshold":    self.er_threshold,
        })
    }
}
