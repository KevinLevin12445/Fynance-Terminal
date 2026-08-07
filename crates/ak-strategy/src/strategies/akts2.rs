/// AKTS-2 — Adaptive Mean Reversion (AMR)
///
/// Bollinger Band extremes + RSI confluence + Hurst Exponent regime gate.
/// Activa SOLO en mercados mean-reverting/ranging (complemento a AKTS-1).
///
/// Cobertura conjunta de regímenes:
///   AKTS-1 → ADX > 22, ER > 0.25              → Trending   → Breakout long/short
///   AKTS-2 → ADX < 20, Hurst < 0.45           → Ranging    → Mean-reversion long/short
///
/// Parámetros (respaldados por literatura):
///   bb_period       : 20    (Bollinger estándar)
///   bb_std          : 2.0   (2σ — ~95% de probabilidad estadística)
///   rsi_period      : 14    (Wilder)
///   rsi_os          : 32.0  (oversold  — más conservador que 30)
///   rsi_ob          : 68.0  (overbought — más conservador que 70)
///   adx_period      : 14    (Wilder)
///   adx_threshold   : 20.0  (ADX < 20 = mercado no-tendencial confirmado)
///   atr_period      : 14    (para stop loss)
///   atr_sl_mult     : 2.0   (SL = entrada ± 2×ATR)
///   hurst_window    : 128   (mínimo para estimación confiable)
///   hurst_threshold : 0.45  (H < 0.45 = mean-reverting confirmado)
///
/// Mercados objetivo:
///   Forex : EUR/USD, GBP/USD, USD/JPY, AUD/USD (rangos intradía)
///   Metals: XAU/USD, XAG/USD (consolidaciones)
///   Crypto: BTC/USD, ETH/USD (compresión de volatilidad)
///   Índices: US500, NAS100 (zonas de balance)
///
/// Referencias:
///   Bollinger (2001) "Bollinger on Bollinger Bands"
///   Hurst (1951) "Long-term Storage Capacity of Reservoirs"
///   Lo (1991) "Long-term Memory in Stock Market Prices" (JoF)
///   Wilder (1978) "New Concepts in Technical Trading Systems"
use std::collections::VecDeque;

use async_trait::async_trait;
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};
use ak_common::time::now;

use crate::framework::{Signal, SignalDirection, Strategy, StrategyContext};
use crate::signals::{adx, atr_wilder, bollinger_bands, hurst_exponent, rsi, sma};

// ─────────────────────────────────────────────────────────────────────────────
// Position state
// ─────────────────────────────────────────────────────────────────────────────

#[allow(dead_code)]
#[derive(Debug, Clone)]
enum MrState {
    Flat,
    Long {
        entry_price: f64,
        stop_loss:   f64,
        take_profit: f64,
    },
    Short {
        entry_price: f64,
        stop_loss:   f64,
        take_profit: f64,
    },
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy struct
// ─────────────────────────────────────────────────────────────────────────────

pub struct Akts2Strategy {
    id: Uuid,

    // Rolling close prices (ring buffer)
    closes: VecDeque<f64>,
    // For ATR: also need H/L
    highs:  VecDeque<f64>,
    lows:   VecDeque<f64>,

    // Parameters
    bb_period:       usize,
    bb_std:          f64,
    rsi_period:      usize,
    rsi_os:          f64,
    rsi_ob:          f64,
    adx_period:      usize,
    adx_threshold:   f64,   // ADX must be BELOW this to confirm ranging
    atr_period:      usize,
    atr_sl_mult:     f64,
    hurst_window:    usize,
    hurst_threshold: f64,   // H must be BELOW this to confirm mean-reverting

    // State
    state:       MrState,
    history_cap: usize,
}

impl Default for Akts2Strategy {
    fn default() -> Self {
        Self::new()
    }
}

impl Akts2Strategy {
    pub fn new() -> Self {
        Self {
            id:              Uuid::new_v4(),
            closes:          VecDeque::new(),
            highs:           VecDeque::new(),
            lows:            VecDeque::new(),
            bb_period:       20,
            bb_std:          2.0,
            rsi_period:      14,
            rsi_os:          32.0,
            rsi_ob:          68.0,
            adx_period:      14,
            adx_threshold:   20.0,
            atr_period:      14,
            atr_sl_mult:     2.0,
            hurst_window:    128,
            hurst_threshold: 0.45,
            state:           MrState::Flat,
            history_cap:     300,
        }
    }

    fn push_bar(&mut self, high: f64, low: f64, close: f64) {
        self.closes.push_back(close);
        self.highs.push_back(high);
        self.lows.push_back(low);
        if self.closes.len() > self.history_cap {
            self.closes.pop_front();
            self.highs.pop_front();
            self.lows.pop_front();
        }
    }

    fn evaluate(&mut self, ctx: &StrategyContext) -> Option<Signal> {
        let closes = self.closes.make_contiguous();
        let highs  = self.highs.make_contiguous();
        let lows   = self.lows.make_contiguous();
        let current = *closes.last()?;

        // ── MANAGE OPEN POSITION ──────────────────────────────────────────────
        match &self.state {
            MrState::Long { stop_loss, take_profit, .. } => {
                let sl = *stop_loss;
                let tp = *take_profit;
                if current <= sl {
                    self.state = MrState::Flat;
                    return Some(self.exit_signal(ctx, sl));
                }
                if current >= tp {
                    self.state = MrState::Flat;
                    return Some(self.exit_signal(ctx, tp));
                }
                return None;
            }
            MrState::Short { stop_loss, take_profit, .. } => {
                let sl = *stop_loss;
                let tp = *take_profit;
                if current >= sl {
                    self.state = MrState::Flat;
                    return Some(self.exit_signal(ctx, sl));
                }
                if current <= tp {
                    self.state = MrState::Flat;
                    return Some(self.exit_signal(ctx, tp));
                }
                return None;
            }
            MrState::Flat => {}
        }

        // ── REGIME GATE 1: ADX must be LOW (non-trending) ────────────────────
        let adx_val = adx(highs, lows, closes, self.adx_period)?;
        if adx_val >= self.adx_threshold {
            return None; // trending market — AKTS-1 territory, skip
        }

        // ── REGIME GATE 2: Hurst Exponent must confirm mean-reversion ─────────
        let h = hurst_exponent(closes, self.hurst_window)?;
        if h >= self.hurst_threshold {
            return None; // H ≥ 0.45 = not reliably mean-reverting
        }

        // ── SIGNAL: Bollinger + RSI confluence ───────────────────────────────
        let (bb_upper, bb_mid, bb_lower) = bollinger_bands(closes, self.bb_period, self.bb_std)?;
        let rsi_val = rsi(closes, self.rsi_period)?;
        let atr_val = atr_wilder(highs, lows, closes, self.atr_period)?;

        // Confidence: stronger when price extends well past the band
        let band_width = bb_upper - bb_lower;
        let extension = if band_width > 1e-10 {
            ((current - bb_lower).abs().min((current - bb_upper).abs())) / (band_width / 2.0)
        } else {
            0.0
        };
        let strength = ((extension - 1.0) / 2.0).clamp(0.0, 1.0)
            * ((50.0 - (rsi_val - 50.0).abs()) / 50.0);

        // ── LONG: price below lower band + RSI oversold ──────────────────────
        if current < bb_lower && rsi_val < self.rsi_os {
            let sl = current - self.atr_sl_mult * atr_val;
            let tp = bb_mid; // mean reversion target
            let _ = sma(closes, self.bb_period); // ensure sufficient data
            self.state = MrState::Long {
                entry_price: current,
                stop_loss:   sl,
                take_profit: tp,
            };
            return Some(Signal {
                strategy_id: ctx.strategy_id,
                symbol:      ctx.symbol.clone(),
                direction:   SignalDirection::Long,
                strength,
                entry_price: Some(current),
                stop_loss:   Some(sl),
                take_profit: Some(tp),
                timestamp:   now(),
            });
        }

        // ── SHORT: price above upper band + RSI overbought ───────────────────
        if current > bb_upper && rsi_val > self.rsi_ob {
            let sl = current + self.atr_sl_mult * atr_val;
            let tp = bb_mid;
            self.state = MrState::Short {
                entry_price: current,
                stop_loss:   sl,
                take_profit: tp,
            };
            return Some(Signal {
                strategy_id: ctx.strategy_id,
                symbol:      ctx.symbol.clone(),
                direction:   SignalDirection::Short,
                strength,
                entry_price: Some(current),
                stop_loss:   Some(sl),
                take_profit: Some(tp),
                timestamp:   now(),
            });
        }

        None
    }

    fn exit_signal(&self, ctx: &StrategyContext, price: f64) -> Signal {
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
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy trait implementation
// ─────────────────────────────────────────────────────────────────────────────

#[async_trait]
impl Strategy for Akts2Strategy {
    fn id(&self) -> Uuid {
        self.id
    }

    fn name(&self) -> &str {
        "AKTS-2 Adaptive Mean Reversion"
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

    /// Tick handler: check open position stop/TP on live prices.
    async fn on_tick(&mut self, tick: &Tick, ctx: &StrategyContext) -> Option<Signal> {
        let bid: f64 = tick.bid.to_string().parse().unwrap_or(0.0);
        let ask: f64 = tick.ask.to_string().parse().unwrap_or(0.0);
        let price = (bid + ask) / 2.0;
        if price <= 0.0 {
            return None;
        }
        match &self.state {
            MrState::Long { stop_loss, take_profit, .. } => {
                let sl = *stop_loss;
                let tp = *take_profit;
                if price <= sl || price >= tp {
                    self.state = MrState::Flat;
                    return Some(self.exit_signal(ctx, price));
                }
            }
            MrState::Short { stop_loss, take_profit, .. } => {
                let sl = *stop_loss;
                let tp = *take_profit;
                if price >= sl || price <= tp {
                    self.state = MrState::Flat;
                    return Some(self.exit_signal(ctx, price));
                }
            }
            MrState::Flat => {}
        }
        None
    }

    /// Bar handler: full regime + signal evaluation.
    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal> {
        let high:  f64 = bar.high.to_string().parse().unwrap_or(0.0);
        let low:   f64 = bar.low.to_string().parse().unwrap_or(0.0);
        let close: f64 = bar.close.to_string().parse().unwrap_or(0.0);
        if close <= 0.0 {
            return None;
        }
        self.push_bar(high, low, close);
        self.evaluate(ctx)
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "bb_period":       self.bb_period,
            "bb_std":          self.bb_std,
            "rsi_period":      self.rsi_period,
            "rsi_os":          self.rsi_os,
            "rsi_ob":          self.rsi_ob,
            "adx_period":      self.adx_period,
            "adx_threshold":   self.adx_threshold,
            "atr_period":      self.atr_period,
            "atr_sl_mult":     self.atr_sl_mult,
            "hurst_window":    self.hurst_window,
            "hurst_threshold": self.hurst_threshold,
        })
    }
}
