/// AKTS-3 — Adaptive Regime Composite (ARC)
///
/// El sistema AKTS-3 detecta automáticamente el régimen de mercado actual
/// (tendencial / mean-reverting / volátil) y aplica la táctica óptima para
/// cada régimen en tiempo real.  Es complementario a AKTS-1 (puro trend) y
/// AKTS-2 (puro mean-reversion):
///
///  ┌─────────────────────────────────────────────────────────────────────┐
///  │  Hurst > 0.55  AND  ADX > 20  →  TREND REGIME                    │
///  │    → Donchian 20-período breakout + RSI confirmation              │
///  │    → Stop: ATR × 2.5 (trailing)  · TP: sin límite (solo trail)   │
///  │                                                                   │
///  │  Hurst < 0.45  AND  ADX < 22  →  REVERSION REGIME               │
///  │    → Bollinger Band (20, 2.0σ) extremo + RSI oversold/overbought │
///  │    → Stop: ATR × 1.5 · TP: VWAP/media (ATR × 1.0 de buffer)     │
///  │                                                                   │
///  │  ATR > percentil 90 histórico  →  CRISIS / NO TRADE              │
///  │    → Filtro de volatilidad extrema — protege capital en picos     │
///  └─────────────────────────────────────────────────────────────────────┘
///
/// Parámetros:
///   hurst_window    : 128  (mínimo estadístico para H confiable)
///   bb_period       : 20   (Bollinger estándar)
///   bb_std          : 2.0  (2σ — ~95% de prob. estadística)
///   donchian_period : 20   (breakout ventana corta — más reactivo)
///   adx_period      : 14   (Wilder estándar)
///   rsi_period      : 14   (Wilder estándar)
///   atr_period      : 14   (Wilder estándar)
///   atr_sl_trend    : 2.5  (SL trailing trend)
///   atr_sl_rev      : 1.5  (SL fijo mean-reversion)
///   atr_tp_rev      : 2.0  (TP fijo mean-reversion)
///   vol_history     : 100  (ventana para calcular percentil de ATR)
///   vol_crisis_pct  : 0.90 (ATR > percentil 90 → sin trade)
///
/// Mercados objetivo: TODOS.  Forex, Metales, Crypto, Índices, CFDs.
/// Timeframe recomendado: H1 (óptimo), H4, D1.
/// No operar en M1–M15 — el estimador Hurst requiere ≥128 barras limpias.
///
/// Referencias:
///   Hurst (1951) "Long-term Storage Capacity of Reservoirs"
///   Mandelbrot & van Ness (1968) "Fractional Brownian Motions"
///   Bollinger (2001) "Bollinger on Bollinger Bands"
///   Faith (2007) "Way of the Turtle" (Donchian)
///   Peters (1994) "Fractal Market Analysis"
use std::collections::VecDeque;

use async_trait::async_trait;
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};
use ak_common::time::now;

use crate::framework::{Signal, SignalDirection, Strategy, StrategyContext};
use crate::signals::{
    adx, atr_wilder, bollinger_bands, donchian_channel, hurst_exponent,
    percentile_rank, rsi,
};

// ─────────────────────────────────────────────────────────────────────────────
// Regime detection
// ─────────────────────────────────────────────────────────────────────────────

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Regime {
    Trend,
    Reversion,
    Crisis, // no trade — ATR spike
    Undefined,
}

// ─────────────────────────────────────────────────────────────────────────────
// Position state machine
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum PositionState {
    Flat,
    // Trend-mode long: trailing stop
    TrendLong {
        trail_stop:          f64,
        highest_since_entry: f64,
        trail_dist:          f64,
    },
    // Trend-mode short: trailing stop
    TrendShort {
        trail_stop:         f64,
        lowest_since_entry: f64,
        trail_dist:         f64,
    },
    // Reversion-mode: fixed SL + fixed TP
    RevLong  { stop_loss: f64, take_profit: f64 },
    RevShort { stop_loss: f64, take_profit: f64 },
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy struct
// ─────────────────────────────────────────────────────────────────────────────

pub struct Akts3Strategy {
    id: Uuid,

    // OHLC ring buffers
    closes: VecDeque<f64>,
    highs:  VecDeque<f64>,
    lows:   VecDeque<f64>,

    // Parameters
    hurst_window:    usize,
    bb_period:       usize,
    bb_std:          f64,
    donchian_period: usize,
    adx_period:      usize,
    rsi_period:      usize,
    atr_period:      usize,
    atr_sl_trend:    f64,
    atr_sl_rev:      f64,
    atr_tp_rev:      f64,
    vol_crisis_pct:  f64,

    // ATR history for percentile-rank vol filter
    atr_history: VecDeque<f64>,
    vol_history: usize,

    // Current state
    state:       PositionState,
    history_cap: usize,
}

impl Default for Akts3Strategy {
    fn default() -> Self { Self::new() }
}

impl Akts3Strategy {
    pub fn new() -> Self {
        Self {
            id:              Uuid::new_v4(),
            closes:          VecDeque::new(),
            highs:           VecDeque::new(),
            lows:            VecDeque::new(),
            hurst_window:    128,
            bb_period:       20,
            bb_std:          2.0,
            donchian_period: 20,
            adx_period:      14,
            rsi_period:      14,
            atr_period:      14,
            atr_sl_trend:    2.5,
            atr_sl_rev:      1.5,
            atr_tp_rev:      2.0,
            vol_crisis_pct:  0.90,
            atr_history:     VecDeque::new(),
            vol_history:     100,
            state:           PositionState::Flat,
            history_cap:     400,
        }
    }

    fn push_ohlc(&mut self, high: f64, low: f64, close: f64) {
        self.closes.push_back(close);
        self.highs.push_back(high);
        self.lows.push_back(low);
        if self.closes.len() > self.history_cap {
            self.closes.pop_front();
            self.highs.pop_front();
            self.lows.pop_front();
        }
    }

    #[allow(dead_code)]
    fn flat_signal(&mut self, price: f64, ctx: &StrategyContext) -> Signal {
        self.state = PositionState::Flat;
        Signal {
            strategy_id: ctx.strategy_id,
            symbol:      ctx.symbol.clone(),
            direction:   SignalDirection::Flat,
            strength:    0.0,
            entry_price: Some(price),
            stop_loss:   None,
            take_profit: None,
            timestamp:   now(),
        }
    }

    // ── Core bar evaluation ───────────────────────────────────────────────
    fn evaluate(&mut self, ctx: &StrategyContext) -> Option<Signal> {
        // Collect into owned Vecs so the VecDeque mutable borrows are dropped
        // before calling &mut self methods (enter_trend / enter_reversion).
        let closes = self.closes.make_contiguous().to_vec();
        let highs  = self.highs.make_contiguous().to_vec();
        let lows   = self.lows.make_contiguous().to_vec();
        let price  = *closes.last()?;

        // ── ATR (required for all stops) ──────────────────────────────────
        let atr_val = atr_wilder(&highs, &lows, &closes, self.atr_period)?;

        // ── Maintain ATR history for vol percentile filter ─────────────────
        self.atr_history.push_back(atr_val);
        if self.atr_history.len() > self.vol_history {
            self.atr_history.pop_front();
        }
        let atr_hist = self.atr_history.make_contiguous().to_vec();

        // ── MANAGE OPEN POSITIONS ─────────────────────────────────────────
        match &mut self.state {
            // -- Trend Long: update trailing stop --------------------
            PositionState::TrendLong { trail_stop, highest_since_entry, trail_dist } => {
                if price > *highest_since_entry {
                    *highest_since_entry = price;
                    *trail_stop = price - *trail_dist;
                }
                if price <= *trail_stop {
                    let stop = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(stop), stop_loss: None, take_profit: None,
                        timestamp: now(),
                    });
                }
                return None;
            }
            // -- Trend Short: update trailing stop -------------------
            PositionState::TrendShort { trail_stop, lowest_since_entry, trail_dist } => {
                if price < *lowest_since_entry {
                    *lowest_since_entry = price;
                    *trail_stop = price + *trail_dist;
                }
                if price >= *trail_stop {
                    let stop = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(stop), stop_loss: None, take_profit: None,
                        timestamp: now(),
                    });
                }
                return None;
            }
            // -- Rev Long: check fixed SL / TP -----------------------
            PositionState::RevLong { stop_loss, take_profit } => {
                let (sl, tp) = (*stop_loss, *take_profit);
                if price <= sl || price >= tp {
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(price), stop_loss: None, take_profit: None,
                        timestamp: now(),
                    });
                }
                return None;
            }
            // -- Rev Short: check fixed SL / TP ----------------------
            PositionState::RevShort { stop_loss, take_profit } => {
                let (sl, tp) = (*stop_loss, *take_profit);
                if price >= sl || price <= tp {
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(price), stop_loss: None, take_profit: None,
                        timestamp: now(),
                    });
                }
                return None;
            }
            PositionState::Flat => {}
        }

        // ── CRISIS FILTER — skip entries in extreme volatility spikes ──────
        let vol_rank = percentile_rank(&atr_hist, atr_val);
        if vol_rank > self.vol_crisis_pct {
            return None; // ATR > 90th percentile → protect capital
        }

        // ── REGIME DETECTION ─────────────────────────────────────────────
        let hurst = hurst_exponent(&closes, self.hurst_window);
        let adx_val = adx(&highs, &lows, &closes, self.adx_period)?;

        let regime = match hurst {
            Some(h) if h > 0.55 && adx_val > 20.0 => Regime::Trend,
            Some(h) if h < 0.45 && adx_val < 22.0 => Regime::Reversion,
            None if adx_val > 25.0                 => Regime::Trend, // fallback: strong ADX
            _                                       => Regime::Undefined,
        };

        match regime {
            Regime::Trend     => self.enter_trend(&closes, &highs, &lows, price, atr_val, vol_rank, ctx),
            Regime::Reversion => self.enter_reversion(&closes, price, atr_val, ctx),
            Regime::Crisis | Regime::Undefined => None,
        }
    }

    // ── Trend entry: Donchian breakout + RSI confirmation ────────────────
    fn enter_trend(
        &mut self,
        closes: &[f64], highs: &[f64], lows: &[f64],
        price: f64, atr_val: f64, vol_rank: f64,
        ctx: &StrategyContext,
    ) -> Option<Signal> {
        let (dc_high, dc_low) = donchian_channel(highs, lows, self.donchian_period)?;
        let rsi_val = rsi(closes, self.rsi_period)?;
        let trail   = self.atr_sl_trend * atr_val;
        // Strength: blend of ADX normalised + vol_rank inverse (prefer moderate vol)
        let strength = ((1.0 - vol_rank) * 0.5 + (rsi_val / 100.0) * 0.5).clamp(0.0, 1.0);

        if price > dc_high && rsi_val > 52.0 {
            // Long breakout confirmed by RSI above 52 (momentum bias, not overbought)
            self.state = PositionState::TrendLong {
                trail_stop: price - trail, highest_since_entry: price, trail_dist: trail,
            };
            return Some(Signal {
                strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                direction: SignalDirection::Long, strength,
                entry_price: Some(price), stop_loss: Some(price - trail), take_profit: None,
                timestamp: now(),
            });
        }
        if price < dc_low && rsi_val < 48.0 {
            // Short breakout confirmed by RSI below 48
            self.state = PositionState::TrendShort {
                trail_stop: price + trail, lowest_since_entry: price, trail_dist: trail,
            };
            return Some(Signal {
                strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                direction: SignalDirection::Short, strength,
                entry_price: Some(price), stop_loss: Some(price + trail), take_profit: None,
                timestamp: now(),
            });
        }
        None
    }

    // ── Reversion entry: BB extreme + RSI confluence ─────────────────────
    fn enter_reversion(
        &mut self,
        closes: &[f64],
        price: f64, atr_val: f64,
        ctx: &StrategyContext,
    ) -> Option<Signal> {
        let (bb_upper, _bb_mid, bb_lower) = bollinger_bands(closes, self.bb_period, self.bb_std)?;
        let rsi_val = rsi(closes, self.rsi_period)?;

        let sl_dist = self.atr_sl_rev * atr_val;
        let tp_dist = self.atr_tp_rev * atr_val;

        if price < bb_lower && rsi_val < 35.0 {
            // Price below lower band + deeply oversold RSI → long reversion
            let sl = price - sl_dist;
            let tp = price + tp_dist;
            self.state = PositionState::RevLong { stop_loss: sl, take_profit: tp };
            return Some(Signal {
                strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                direction: SignalDirection::Long,
                strength: (1.0 - rsi_val / 100.0).clamp(0.0, 1.0),
                entry_price: Some(price), stop_loss: Some(sl), take_profit: Some(tp),
                timestamp: now(),
            });
        }
        if price > bb_upper && rsi_val > 65.0 {
            // Price above upper band + deeply overbought RSI → short reversion
            let sl = price + sl_dist;
            let tp = price - tp_dist;
            self.state = PositionState::RevShort { stop_loss: sl, take_profit: tp };
            return Some(Signal {
                strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                direction: SignalDirection::Short,
                strength: (rsi_val / 100.0).clamp(0.0, 1.0),
                entry_price: Some(price), stop_loss: Some(sl), take_profit: Some(tp),
                timestamp: now(),
            });
        }
        None
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy trait implementation
// ─────────────────────────────────────────────────────────────────────────────

#[async_trait]
impl Strategy for Akts3Strategy {
    fn id(&self)   -> Uuid   { self.id }
    fn name(&self) -> &str   { "AKTS-3 Adaptive Regime Composite" }

    fn supported_asset_classes(&self) -> Vec<AssetClass> {
        vec![
            AssetClass::Forex, AssetClass::Crypto,
            AssetClass::Commodity, AssetClass::Index, AssetClass::Cfd,
        ]
    }

    /// Tick: check open-position SL/TP levels in real time.
    async fn on_tick(&mut self, tick: &Tick, ctx: &StrategyContext) -> Option<Signal> {
        let bid: f64 = tick.bid.to_string().parse().unwrap_or(0.0);
        let ask: f64 = tick.ask.to_string().parse().unwrap_or(0.0);
        let price    = (bid + ask) / 2.0;
        if price <= 0.0 { return None; }

        match &mut self.state {
            PositionState::TrendLong { trail_stop, highest_since_entry, .. } => {
                if price > *highest_since_entry { *highest_since_entry = price; }
                if price <= *trail_stop {
                    let s = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(s), stop_loss: None, take_profit: None, timestamp: now(),
                    });
                }
            }
            PositionState::TrendShort { trail_stop, lowest_since_entry, .. } => {
                if price < *lowest_since_entry { *lowest_since_entry = price; }
                if price >= *trail_stop {
                    let s = *trail_stop;
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(s), stop_loss: None, take_profit: None, timestamp: now(),
                    });
                }
            }
            PositionState::RevLong { stop_loss, take_profit } => {
                if price <= *stop_loss || price >= *take_profit {
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(price), stop_loss: None, take_profit: None, timestamp: now(),
                    });
                }
            }
            PositionState::RevShort { stop_loss, take_profit } => {
                if price >= *stop_loss || price <= *take_profit {
                    self.state = PositionState::Flat;
                    return Some(Signal {
                        strategy_id: ctx.strategy_id, symbol: ctx.symbol.clone(),
                        direction: SignalDirection::Flat, strength: 0.0,
                        entry_price: Some(price), stop_loss: None, take_profit: None, timestamp: now(),
                    });
                }
            }
            PositionState::Flat => {}
        }
        None
    }

    /// Bar: full regime-detection + entry evaluation.
    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal> {
        let high:  f64 = bar.high.to_string().parse().unwrap_or(0.0);
        let low:   f64 = bar.low.to_string().parse().unwrap_or(0.0);
        let close: f64 = bar.close.to_string().parse().unwrap_or(0.0);
        if close <= 0.0 { return None; }
        self.push_ohlc(high, low, close);
        self.evaluate(ctx)
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "hurst_window":    self.hurst_window,
            "bb_period":       self.bb_period,
            "bb_std":          self.bb_std,
            "donchian_period": self.donchian_period,
            "adx_period":      self.adx_period,
            "rsi_period":      self.rsi_period,
            "atr_period":      self.atr_period,
            "atr_sl_trend":    self.atr_sl_trend,
            "atr_sl_rev":      self.atr_sl_rev,
            "atr_tp_rev":      self.atr_tp_rev,
            "vol_crisis_pct":  self.vol_crisis_pct,
            "regime": "auto-detect (Hurst + ADX)"
        })
    }
}
