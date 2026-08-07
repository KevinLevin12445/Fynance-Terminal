/// AKTS-FUSION v1.0 — AK-Terminal Multi-Layer Fusion Strategy
///
/// Integra TODAS las herramientas del terminal en un scoring jerárquico (0-10 pts).
/// Solo opera cuando la puntuación ≥ 7/10. Diseñado para cuenta real de $5K.
///
/// ┌─────────────────────────────────────────────────────────────┐
/// │  Capa 1 : ML Regime (Quant Lab)         → 0-2.0 pts        │
/// │  Capa 2 : Macro Context (CORR + YCRV)   → 0-2.0 pts        │
/// │  Capa 3 : Volatility Regime (VOL Lab)   → 0-1.5 pts        │
/// │  Capa 4 : Vol Profile + VWAP (AI Tools) → 0-2.0 pts        │
/// │  Capa 5 : Order Flow (FLOW)             → 0-2.0 pts        │
/// │  Capa 6 : Return Anomaly (AI Tools)     → ±0.5 modifier    │
/// └─────────────────────────────────────────────────────────────┘
///
/// Risk Model:
///   - Risk per trade  : 0.5% of equity ($25 on $5K)
///   - Lot size XAUUSD : dynamic — capped at 0.01 lots mínimo
///   - P(ruin) target  : < 3%
///   - Sharpe target   : ≥ 1.2
///   - Profit Factor   : ≥ 1.4
///
/// TP Strategy (3-tier):
///   TP1 = Entry ± 1.5 × ATR_SL  (40% size, RR 1:1.5)
///   TP2 = Entry ± 2.5 × ATR_SL  (35% size, RR 1:2.5)
///   TP3 = POC level              (25% size, volume-weighted)
///
/// SL Strategy (Smart SL):
///   SL = ATR(14, H1) × 1.25  → targeting ≈ $25 per 0.01 lot
///   Adjusted beyond nearest liquidity cluster (Volume Profile VAL/VAH)
use std::collections::VecDeque;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use ak_common::asset::AssetClass;
use ak_common::instrument::{Bar, Tick};
use ak_common::time::now;

use crate::framework::{Signal, SignalDirection, Strategy, StrategyContext};
use crate::signals::{atr_wilder, efficiency_ratio, hurst_exponent, rsi};

// ─────────────────────────────────────────────────────────────────────────────
// Estructuras de entrada de señales externas (provenientes del terminal)
// ─────────────────────────────────────────────────────────────────────────────

/// Estado del ML Quant Lab (capa 1)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MlRegimeState {
    pub bull_prob: f64,     // 0-100
    pub bear_prob: f64,     // 0-100
    pub sideways_prob: f64, // 0-100
    pub confidence: f64,    // 0-100
}

/// Estado macro (capa 2): Correlaciones + Yield Curve
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MacroState {
    pub flight_to_safety: bool,
    pub fts_confidence: f64,   // 0-100
    pub yield_spread_2s10s: f64, // bps; negativo = inversión
    pub risk_on: bool,
    pub dxy_corr_gold: f64,    // esperado < -0.5 para señal válida
}

/// Estado volatilidad (capa 3)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VolatilityState {
    pub realized_vol_pct: f64,  // e.g. 26.72
    pub regime: VolRegime,
    pub regime_confidence: f64, // 0-100
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum VolRegime {
    #[default]
    Normal,
    High,
    Extreme,
    Low,
}

/// Estado Volume Profile + VWAP (capa 4)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VolumeProfileState {
    pub poc: f64,            // Point of Control
    pub vah: f64,            // Value Area High
    pub val: f64,            // Value Area Low
    pub vwap: f64,           // Session VWAP
    pub session_vwap: f64,   // Día actual VWAP
    pub vwap_sigma: f64,     // σ de VWAP
    pub price_vs_vwap: f64,  // distancia % al VWAP (negativo = debajo)
}

/// Estado Order Flow (capa 5)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OrderFlowState {
    pub cumulative_delta: f64,
    pub volume_delta: f64,
    pub aggressive_buy: f64,
    pub aggressive_sell: f64,
    pub buy_ratio_pct: f64, // 0-100 (48 = 48% buy, bearish si < 50)
}

/// Anomalía de retorno (capa 6)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReturnAnomalyState {
    pub zscore_return: f64,  // z-score del retorno actual
    pub is_positive_anomaly: bool,
    pub is_negative_anomaly: bool,
}

/// Contexto completo del terminal — inyectado en cada evaluación
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FusionTerminalContext {
    pub ml:           MlRegimeState,
    pub macro_state:  MacroState,
    pub volatility:   VolatilityState,
    pub vol_profile:  VolumeProfileState,
    pub order_flow:   OrderFlowState,
    pub anomaly:      ReturnAnomalyState,
    pub current_price: f64,
    pub atr_h1:       f64, // ATR(14) en H1
}

// ─────────────────────────────────────────────────────────────────────────────
// Sistema de scoring
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct FusionScore {
    pub total: f64,
    pub ml_score: f64,
    pub macro_score: f64,
    pub vol_score: f64,
    pub vp_vwap_score: f64,
    pub flow_score: f64,
    pub anomaly_modifier: f64,
    pub direction: SignalDirection,
    pub sl_distance: f64,
    pub tp1: f64,
    pub tp2: f64,
    pub tp3: f64,
}

impl FusionScore {
    /// Evalúa el contexto completo del terminal y produce un score 0-10.
    /// Matemáticas:
    ///   score_total = Σ(layer_i) + anomaly_modifier
    ///   Cada capa tiene techo propio documentado arriba.
    pub fn evaluate(ctx: &FusionTerminalContext) -> Self {
        let mut direction_bias: f64 = 0.0; // positivo = long, negativo = short

        // ── CAPA 1: ML Regime (max 2.0 pts) ─────────────────────────────────
        let ml_score = {
            let mut s = 0.0_f64;
            if ctx.ml.bear_prob > 65.0 || ctx.ml.bull_prob > 65.0 {
                s += 1.0; // régimen claro
            }
            if ctx.ml.confidence > 70.0 {
                s += 0.5; // alta confianza
            }
            if ctx.ml.confidence > 80.0 {
                s += 0.5; // muy alta confianza (bonus)
            }
            // Sesgo de dirección
            if ctx.ml.bear_prob > ctx.ml.bull_prob {
                direction_bias -= (ctx.ml.bear_prob - ctx.ml.bull_prob) / 100.0;
            } else {
                direction_bias += (ctx.ml.bull_prob - ctx.ml.bear_prob) / 100.0;
            }
            s.min(2.0)
        };

        // ── CAPA 2: Macro Context (max 2.0 pts) ──────────────────────────────
        let macro_score = {
            let mut s = 0.0_f64;
            // Yield curve: inversión profunda = incertidumbre macro
            if ctx.macro_state.yield_spread_2s10s < -50.0 {
                s += 0.5; // inversión profunda confirmada
            }
            if ctx.macro_state.yield_spread_2s10s < -75.0 {
                s += 0.5; // inversión extrema — validez extra
            }
            // FLIGHT_TO_SAFETY: oro como refugio
            if ctx.macro_state.flight_to_safety && ctx.macro_state.fts_confidence > 60.0 {
                s += 0.5;
                direction_bias += 0.15; // FTS sesga LONG en XAUUSD
            }
            if ctx.macro_state.fts_confidence > 75.0 {
                s += 0.25;
            }
            // DXY correlación negativa fuerte = confirmación para XAUUSD
            if ctx.macro_state.dxy_corr_gold < -0.60 {
                s += 0.25;
            }
            s.min(2.0)
        };

        // ── CAPA 3: Volatility Regime (max 1.5 pts) ──────────────────────────
        let vol_score = {
            let mut s = 0.0_f64;
            if ctx.volatility.regime == VolRegime::High && ctx.volatility.regime_confidence > 75.0 {
                s += 1.0;
            }
            if ctx.volatility.regime == VolRegime::Extreme {
                s += 0.5; // extra — movimientos amplios
            }
            if ctx.volatility.regime_confidence > 85.0 {
                s += 0.5;
            }
            s.min(1.5)
        };

        // ── CAPA 4: Volume Profile + VWAP (max 2.0 pts) ──────────────────────
        let vp_vwap_score = {
            let mut s = 0.0_f64;
            let p = ctx.current_price;
            let vp = &ctx.vol_profile;

            // Precio alejado del VWAP por más de 1σ
            let vwap_z = if vp.vwap_sigma > 0.001 {
                (p - vp.vwap) / vp.vwap_sigma
            } else {
                0.0
            };

            if vwap_z.abs() > 1.0 {
                s += 0.5;
                if vwap_z < -1.0 { direction_bias -= 0.1; } // debajo VWAP = bajista
                if vwap_z > 1.0  { direction_bias += 0.1; }
            }
            if vwap_z.abs() > 1.5 {
                s += 0.5; // desviación extrema del VWAP
            }

            // POC como imán: precio lejos del POC → tendencia a volver
            let poc_dist_pct = ((p - vp.poc) / vp.poc).abs() * 100.0;
            if poc_dist_pct > 2.0 {
                s += 0.5;
            }
            // Precio en zona de valor (entre VAL y VAH) → contexto de rango
            let in_value_area = p >= vp.val && p <= vp.vah;
            if !in_value_area && poc_dist_pct > 3.0 {
                s += 0.5; // fuera del área de valor = momentum setup
            }

            s.min(2.0)
        };

        // ── CAPA 5: Order Flow (max 2.0 pts) ─────────────────────────────────
        let flow_score = {
            let mut s = 0.0_f64;
            let of = &ctx.order_flow;

            // Delta cumulative: confirma dirección
            if of.cumulative_delta < -100.0 {
                s += 0.8;
                direction_bias -= 0.2; // presión vendedora
            } else if of.cumulative_delta > 100.0 {
                s += 0.8;
                direction_bias += 0.2;
            }

            // Ratio agresores
            if of.buy_ratio_pct < 44.0 {
                s += 0.6;
                direction_bias -= 0.15; // ventas agresivas dominan
            } else if of.buy_ratio_pct > 56.0 {
                s += 0.6;
                direction_bias += 0.15;
            }

            // Desequilibrio entre compras/ventas agresivas
            let flow_imbalance = (of.aggressive_sell - of.aggressive_buy).abs();
            if flow_imbalance > 200.0 {
                s += 0.3;
                if of.aggressive_sell > of.aggressive_buy {
                    direction_bias -= 0.1;
                } else {
                    direction_bias += 0.1;
                }
            }

            s.min(2.0)
        };

        // ── CAPA 6: Return Anomaly modifier (±0.5) ───────────────────────────
        // Anomalía negativa extrema = potencial reversión alcista (mean-reversion)
        // Anomalía positiva extrema = potencial reversión bajista
        let anomaly_modifier = {
            let z = ctx.anomaly.zscore_return;
            if z < -2.0 {
                0.5 // mean-reversion: añade puntos para LONG contrarian
                    // (el sistema ya filtra por dirección dominante)
            } else if z > 2.0 {
                0.5 // idem para SHORT contrarian
            } else {
                0.0
            }
        };

        // ── DIRECCIÓN FINAL ───────────────────────────────────────────────────
        let direction = if direction_bias < 0.0 {
            SignalDirection::Short
        } else if direction_bias > 0.0 {
            SignalDirection::Long
        } else {
            SignalDirection::Flat
        };

        // ── TOTAL SCORE ───────────────────────────────────────────────────────
        let total = ml_score + macro_score + vol_score + vp_vwap_score + flow_score + anomaly_modifier;

        // ── CÁLCULO SL + TP (fórmulas matemáticas) ───────────────────────────
        //
        // SL = ATR(14, H1) × 1.25
        // Para 0.01 lot XAUUSD: P&L = $1 por dólar de movimiento
        // Risk = $25 (0.5% × $5,000) → SL distance ≈ $25
        // ATR(H1,14) ≈ $20 en vol normal → 1.25 × 20 = $25 ✓
        //
        // En high_vol regime (26.72%): ATR puede ser $30-40
        // → lot = $25 / (ATR × 100) pero nunca < 0.01
        //
        // TP1 = 1.5 × SL_distance (RR 1:1.5)
        // TP2 = 2.5 × SL_distance (RR 1:2.5)
        // TP3 = POC (volume-weighted anchor)
        let atr = ctx.atr_h1.max(10.0); // floor de seguridad
        let sl_base = atr * 1.25;

        // Ajuste Smart SL: el SL nunca debe quedar dentro del value area
        // cuando operamos en dirección hacia el extremo opuesto
        let vp = &ctx.vol_profile;
        let smart_sl = match direction {
            SignalDirection::Short => {
                // SL arriba del entry; empujarlo sobre VAH si está por debajo
                let sl_candidate = ctx.current_price + sl_base;
                if sl_candidate < vp.vah {
                    vp.vah + atr * 0.3 // empujar sobre VAH + buffer ATR
                } else {
                    sl_candidate
                }
            }
            SignalDirection::Long => {
                // SL abajo del entry; empujarlo bajo VAL si está por encima
                let sl_candidate = ctx.current_price - sl_base;
                if sl_candidate > vp.val {
                    vp.val - atr * 0.3
                } else {
                    sl_candidate
                }
            }
            SignalDirection::Flat => ctx.current_price,
        };

        let sl_distance = (ctx.current_price - smart_sl).abs();

        let (tp1, tp2, tp3) = match direction {
            SignalDirection::Long => (
                ctx.current_price + sl_distance * 1.5,
                ctx.current_price + sl_distance * 2.5,
                vp.poc, // POC como TP3
            ),
            SignalDirection::Short => (
                ctx.current_price - sl_distance * 1.5,
                ctx.current_price - sl_distance * 2.5,
                vp.poc,
            ),
            SignalDirection::Flat => (0.0, 0.0, 0.0),
        };

        Self {
            total,
            ml_score,
            macro_score,
            vol_score,
            vp_vwap_score,
            flow_score,
            anomaly_modifier,
            direction,
            sl_distance,
            tp1,
            tp2,
            tp3,
        }
    }

    /// ¿La señal tiene suficiente fuerza para entrar?
    pub fn is_tradeable(&self) -> bool {
        self.total >= 7.0 && self.direction != SignalDirection::Flat
    }

    /// Calcula el lot size dinámico para XAUUSD dado el SL y la cuenta.
    /// Fórmula: lots = risk_$ / (sl_distance × contract_size)
    /// contract_size XAUUSD = 100 oz/lot → $1 por dólar de movimiento para 0.01 lot
    pub fn lot_size_xauusd(&self, account_equity: f64, risk_pct: f64) -> f64 {
        let risk_dollars = account_equity * risk_pct;
        if self.sl_distance < 1.0 {
            return 0.01; // floor de seguridad
        }
        // P&L por lote = sl_distance × 100 (contract_size)
        let raw = risk_dollars / (self.sl_distance * 100.0);
        // Redondear a 0.01 y limitar a 0.01 mínimo
        let rounded = (raw * 100.0).floor() / 100.0;
        rounded.max(0.01)
    }

    /// Calcula el lot size para pares Forex (EURUSD, etc.)
    /// contract_size = 100,000 unidades
    /// pip_value por 0.01 lot = $0.10 por pip (para USD-quoted pairs)
    pub fn lot_size_forex(&self, account_equity: f64, risk_pct: f64, sl_pips: f64, pip_value_per_lot: f64) -> f64 {
        let risk_dollars = account_equity * risk_pct;
        if sl_pips < 1.0 || pip_value_per_lot < 0.001 {
            return 0.01;
        }
        let raw = risk_dollars / (sl_pips * pip_value_per_lot);
        let rounded = (raw * 100.0).floor() / 100.0;
        rounded.max(0.01)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Cálculo de Risk of Ruin
// ─────────────────────────────────────────────────────────────────────────────

/// Fórmula de Ruina del Jugador adaptada para trading:
/// P(ruin) = ((1 - win_rate) / win_rate) ^ (ruin_threshold / bet_size)
///
/// Para:
///   win_rate = 0.55, bet_size = 0.005 (0.5%), ruin_threshold = 0.25 (25%)
///   P(ruin) = (0.45/0.55)^(50) ≈ 0.000018 = 0.0018% << 3% ✓
pub fn calculate_risk_of_ruin(win_rate: f64, risk_pct_per_trade: f64, ruin_threshold: f64) -> f64 {
    if win_rate >= 1.0 || win_rate <= 0.0 {
        return if win_rate >= 1.0 { 0.0 } else { 1.0 };
    }
    let n = (ruin_threshold / risk_pct_per_trade).round() as u32;
    let odds_ratio = (1.0 - win_rate) / win_rate;
    odds_ratio.powi(n as i32)
}

/// Kelly Criterion fraccional:
/// f* = (W × R - L) / R × fraction
/// W = win_rate, R = avg_win/avg_loss ratio, L = 1 - W
/// fraction = 0.25 (quarter Kelly, conservador)
pub fn kelly_fraction(win_rate: f64, win_loss_ratio: f64, fraction: f64) -> f64 {
    let q = 1.0 - win_rate;
    let k = (win_rate * win_loss_ratio - q) / win_loss_ratio;
    (k * fraction).max(0.0).min(0.10) // cap en 10% como límite absoluto
}

/// PnL realizado en USD para una porción cerrada de la posición.
/// contract_size = 100 oz/lot (XAUUSD) → $1 por $1 de movimiento por 0.01 lot.
/// IMPORTANTE: esta fórmula es válida SOLO para XAUUSD. Si esta estrategia se
/// despliega en EURUSD/GBPUSD/USDJPY/BTCUSD (están en `supported_asset_classes`),
/// el contract_size y el valor por punto son distintos y este cálculo daría un
/// PnL — y por tanto un kill switch diario — incorrecto. Ver hallazgo de
/// auditoría [C2] sobre position sizing multi-activo.
fn realized_pnl_xauusd(entry: f64, exit: f64, direction: SignalDirection, lots_closed: f64) -> f64 {
    let sign = match direction {
        SignalDirection::Long  =>  1.0,
        SignalDirection::Short => -1.0,
        SignalDirection::Flat  =>  0.0,
    };
    (exit - entry) * sign * lots_closed * 100.0
}

// ─────────────────────────────────────────────────────────────────────────────
// Position State Machine
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum FusionPosition {
    Flat,
    Active {
        direction:      SignalDirection,
        entry_price:    f64,
        stop_loss:      f64,
        tp1:            f64,
        tp2:            f64,
        tp3:            f64,
        size_remaining: f64, // fracción restante (1.0 = 100%)
        tp1_hit:        bool,
        tp2_hit:        bool,
        max_favorable:  f64, // para trailing stop activado en TP1
        lots:           f64, // tamaño total de la posición (lotes XAUUSD), fijado al abrir
    },
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy struct principal
// ─────────────────────────────────────────────────────────────────────────────

pub struct AktsFusionStrategy {
    id: Uuid,

    // Historial de precios (ring buffers)
    closes:  VecDeque<f64>,
    highs:   VecDeque<f64>,
    lows:    VecDeque<f64>,
    history_cap: usize,

    // Contexto del terminal (actualizado externamente)
    terminal: FusionTerminalContext,

    // Estado de posición
    position: FusionPosition,

    // Parámetros de cuenta
    account_equity: f64,
    risk_pct:       f64,

    // Límites de seguridad
    max_consecutive_losses: u32,
    consecutive_losses:     u32,
    daily_loss_limit_pct:   f64,
    daily_pnl:              f64,
    current_trading_day:    Option<chrono::NaiveDate>, // para resetear daily_pnl al cambiar de día UTC
}

impl Default for AktsFusionStrategy {
    fn default() -> Self {
        Self::new(5000.0)
    }
}

impl AktsFusionStrategy {
    pub fn new(account_equity: f64) -> Self {
        Self {
            id:              Uuid::new_v4(),
            closes:          VecDeque::new(),
            highs:           VecDeque::new(),
            lows:            VecDeque::new(),
            history_cap:     500,
            terminal:        FusionTerminalContext::default(),
            position:        FusionPosition::Flat,
            account_equity,
            risk_pct:        0.005, // 0.5%
            max_consecutive_losses: 4,
            consecutive_losses:     0,
            daily_loss_limit_pct:   0.02, // 2% daily max loss
            daily_pnl:              0.0,
            current_trading_day:    None,
        }
    }

    /// Actualiza el contexto del terminal (llamado desde el broker de datos)
    pub fn update_terminal_context(&mut self, ctx: FusionTerminalContext) {
        self.terminal = ctx;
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

    /// Kill switches: para si se superan límites de pérdida
    fn safety_checks_pass(&self) -> bool {
        if self.consecutive_losses >= self.max_consecutive_losses {
            return false; // demasiadas pérdidas consecutivas
        }
        if self.daily_pnl <= -(self.account_equity * self.daily_loss_limit_pct) {
            return false; // límite diario alcanzado
        }
        true
    }

    /// Resetea el contador de PnL diario al cambiar de día (UTC).
    /// `daily_loss_limit_pct` es un límite POR DÍA: sin este reset, una vez
    /// alcanzado el límite el kill switch queda activado permanentemente y
    /// la estrategia deja de operar para siempre, no solo por el resto del día.
    /// Nota: `consecutive_losses` NO se resetea aquí a propósito — es un
    /// breaker de racha que se mantiene rodante entre días.
    fn roll_trading_day(&mut self, ts: chrono::DateTime<chrono::Utc>) {
        let day = ts.date_naive();
        if self.current_trading_day != Some(day) {
            self.current_trading_day = Some(day);
            self.daily_pnl = 0.0;
        }
    }

    fn evaluate(&mut self, ctx: &StrategyContext) -> Option<Signal> {
        // make_contiguous() requiere &mut self para garantizar contigüidad interna.
        // Copiamos a Vec<f64> inmediatamente para liberar el borrow mutable antes
        // de llamar a safety_checks_pass() (que requiere &self) más abajo.
        let closes: Vec<f64> = self.closes.make_contiguous().to_vec();
        let highs:  Vec<f64> = self.highs.make_contiguous().to_vec();
        let lows:   Vec<f64> = self.lows.make_contiguous().to_vec();
        let price  = *closes.last()?;

        // Calcular ATR para contexto interno si no viene del terminal
        if let Some(atr) = atr_wilder(&highs, &lows, &closes, 14) {
            if self.terminal.atr_h1 < 0.001 {
                self.terminal.atr_h1 = atr;
            }
        }
        self.terminal.current_price = price;

        // ── GESTIÓN DE POSICIÓN ABIERTA ──────────────────────────────────────
        if let FusionPosition::Active {
            direction,
            entry_price,
            stop_loss,
            tp1,
            tp2,
            tp3,
            size_remaining,
            tp1_hit,
            tp2_hit,
            max_favorable,
            lots,
        } = &mut self.position {
            // Actualizar máximo favorable para trailing post-TP1
            match direction {
                SignalDirection::Long => {
                    if price > *max_favorable { *max_favorable = price; }
                    // SL Trailing activado tras hit de TP1
                    if *tp1_hit && price > *tp1 {
                        let trail = price - (self.terminal.atr_h1 * 1.0);
                        if trail > *stop_loss { *stop_loss = trail; }
                    }
                }
                SignalDirection::Short => {
                    if price < *max_favorable { *max_favorable = price; }
                    if *tp1_hit && price < *tp1 {
                        let trail = price + (self.terminal.atr_h1 * 1.0);
                        if trail < *stop_loss { *stop_loss = trail; }
                    }
                }
                SignalDirection::Flat => {}
            }

            // Check TP1 (40% posición)
            let tp1_triggered = match direction {
                SignalDirection::Long  => price >= *tp1 && !*tp1_hit,
                SignalDirection::Short => price <= *tp1 && !*tp1_hit,
                SignalDirection::Flat  => false,
            };
            if tp1_triggered {
                let pnl = realized_pnl_xauusd(*entry_price, price, *direction, *lots * 0.40);
                *tp1_hit = true;
                *size_remaining -= 0.40;
                self.daily_pnl += pnl;
                // Señal de cierre parcial (40%)
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    0.4,
                    entry_price: Some(price),
                    stop_loss:   Some(*stop_loss),
                    take_profit: Some(*tp2),
                    timestamp:   now(),
                });
            }

            // Check TP2 (35% posición)
            let tp2_triggered = match direction {
                SignalDirection::Long  => price >= *tp2 && *tp1_hit && !*tp2_hit,
                SignalDirection::Short => price <= *tp2 && *tp1_hit && !*tp2_hit,
                SignalDirection::Flat  => false,
            };
            if tp2_triggered {
                let pnl = realized_pnl_xauusd(*entry_price, price, *direction, *lots * 0.35);
                *tp2_hit = true;
                *size_remaining -= 0.35;
                self.daily_pnl += pnl;
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    0.35,
                    entry_price: Some(price),
                    stop_loss:   Some(*stop_loss),
                    take_profit: Some(*tp3),
                    timestamp:   now(),
                });
            }

            // Check TP3 / POC (25% restante)
            let tp3_triggered = match direction {
                SignalDirection::Long  => price >= *tp3 && *tp2_hit,
                SignalDirection::Short => price <= *tp3 && *tp2_hit,
                SignalDirection::Flat  => false,
            };
            if tp3_triggered {
                let pnl = realized_pnl_xauusd(*entry_price, price, *direction, *lots * *size_remaining);
                self.daily_pnl += pnl;
                self.position = FusionPosition::Flat;
                self.consecutive_losses = 0;
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    1.0,
                    entry_price: Some(price),
                    stop_loss:   None,
                    take_profit: None,
                    timestamp:   now(),
                });
            }

            // Check SL
            let sl_triggered = match direction {
                SignalDirection::Long  => price <= *stop_loss,
                SignalDirection::Short => price >= *stop_loss,
                SignalDirection::Flat  => false,
            };
            if sl_triggered {
                let sl_price = *stop_loss;
                let pnl = realized_pnl_xauusd(*entry_price, sl_price, *direction, *lots * *size_remaining);
                self.daily_pnl += pnl;
                self.position = FusionPosition::Flat;
                self.consecutive_losses += 1;
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    0.0,
                    entry_price: Some(sl_price),
                    stop_loss:   None,
                    take_profit: None,
                    timestamp:   now(),
                });
            }

            return None; // posición abierta, esperar
        }

        // ── EVALUACIÓN DE NUEVA ENTRADA ───────────────────────────────────────
        if !self.safety_checks_pass() {
            return None;
        }

        // Filtros de calidad de señal adicionales (basados en price action puro)
        let er = efficiency_ratio(&closes, 20).unwrap_or(0.0);
        let rsi_val = rsi(&closes, 14).unwrap_or(50.0);
        let h = hurst_exponent(&closes, 100).unwrap_or(0.5);

        // En regime BEAR + H > 0.55 (trending) + ER > 0.3 = momentum válido
        let price_action_ok = match self.terminal.ml.bear_prob > self.terminal.ml.bull_prob {
            true  => er > 0.25 && rsi_val < 60.0 && h > 0.48,
            false => er > 0.25 && rsi_val > 40.0 && h > 0.48,
        };

        if !price_action_ok {
            return None;
        }

        // Calcular Fusion Score
        let score = FusionScore::evaluate(&self.terminal);

        if !score.is_tradeable() {
            return None;
        }

        // Calcular lot size
        let lots = score.lot_size_xauusd(self.account_equity, self.risk_pct);

        // Establecer posición
        let entry = price;
        let sl = match score.direction {
            SignalDirection::Long  => entry - score.sl_distance,
            SignalDirection::Short => entry + score.sl_distance,
            SignalDirection::Flat  => return None,
        };

        self.position = FusionPosition::Active {
            direction:      score.direction,
            entry_price:    entry,
            stop_loss:      sl,
            tp1:            score.tp1,
            tp2:            score.tp2,
            tp3:            score.tp3,
            size_remaining: 1.0,
            tp1_hit:        false,
            tp2_hit:        false,
            max_favorable:  entry,
            lots,
        };

        Some(Signal {
            strategy_id: ctx.strategy_id,
            symbol:      ctx.symbol.clone(),
            direction:   score.direction,
            // NOTA: `strength` codifica la CONFIANZA de la señal (fusion score / 10,
            // 0.0-1.0) — NO el tamaño de posición. El lot size real (`lots`, ya
            // calculado arriba con lot_size_xauusd) se guarda en el estado interno
            // de la posición, pero `Signal` (ak-strategy::framework) todavía no
            // tiene un campo `lot_size` para exponerlo al motor de ejecución
            // (ak-execution). Ver hallazgo de auditoría [C1].
            strength:    (score.total / 10.0).clamp(0.0, 1.0),
            entry_price: Some(entry),
            stop_loss:   Some(sl),
            take_profit: Some(score.tp1),
            timestamp:   now(),
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Strategy trait
// ─────────────────────────────────────────────────────────────────────────────

#[async_trait]
impl Strategy for AktsFusionStrategy {
    fn id(&self) -> Uuid { self.id }
    fn name(&self) -> &str { "AKTS-FUSION v1.0 — Multi-Layer Signal Fusion" }

    fn supported_asset_classes(&self) -> Vec<AssetClass> {
        vec![
            AssetClass::Commodity,  // XAUUSD principal
            AssetClass::Forex,      // EURUSD, GBPUSD, USDJPY
            AssetClass::Crypto,     // BTCUSD, ETHUSD
            AssetClass::Cfd,
        ]
    }

    async fn on_tick(&mut self, tick: &Tick, ctx: &StrategyContext) -> Option<Signal> {
        let price: f64 = {
            let bid: f64 = tick.bid.to_string().parse().unwrap_or(0.0);
            let ask: f64 = tick.ask.to_string().parse().unwrap_or(0.0);
            (bid + ask) / 2.0
        };
        if price <= 0.0 { return None; }
        self.roll_trading_day(tick.timestamp);
        self.terminal.current_price = price;

        // On-tick: chequeo de SL y de los 3 TPs parciales ENTRE cierres de barra.
        // Crítico en XAUUSD/volátiles: el precio puede tocar y revertir un nivel
        // antes de que cierre la siguiente vela. Si solo chequeáramos en on_bar
        // (como hacía esta función antes), se perdería la ejecución en el nivel
        // exacto de TP1/TP2/TP3, o el SL se confirmaría tarde con peor slippage.
        // El trailing de SL post-TP1 (max_favorable) sigue resolviéndose solo en
        // on_bar/evaluate() — limitación conocida, ver auditoría [M1].
        if let FusionPosition::Active {
            direction,
            entry_price,
            stop_loss,
            tp1,
            tp2,
            tp3,
            size_remaining,
            tp1_hit,
            tp2_hit,
            lots,
            ..
        } = &mut self.position {

            // SL tiene prioridad absoluta sobre cualquier TP
            let sl_hit = match direction {
                SignalDirection::Long  => price <= *stop_loss,
                SignalDirection::Short => price >= *stop_loss,
                SignalDirection::Flat  => false,
            };
            if sl_hit {
                let sl_p = *stop_loss;
                let pnl = realized_pnl_xauusd(*entry_price, sl_p, *direction, *lots * *size_remaining);
                self.daily_pnl += pnl;
                self.position = FusionPosition::Flat;
                self.consecutive_losses += 1;
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    0.0,
                    entry_price: Some(sl_p),
                    stop_loss:   None,
                    take_profit: None,
                    timestamp:   now(),
                });
            }

            // TP1 (40%)
            let tp1_triggered = match direction {
                SignalDirection::Long  => price >= *tp1 && !*tp1_hit,
                SignalDirection::Short => price <= *tp1 && !*tp1_hit,
                SignalDirection::Flat  => false,
            };
            if tp1_triggered {
                let pnl = realized_pnl_xauusd(*entry_price, price, *direction, *lots * 0.40);
                *tp1_hit = true;
                *size_remaining -= 0.40;
                self.daily_pnl += pnl;
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    0.4,
                    entry_price: Some(price),
                    stop_loss:   Some(*stop_loss),
                    take_profit: Some(*tp2),
                    timestamp:   now(),
                });
            }

            // TP2 (35%) — requiere TP1 ya tocado
            let tp2_triggered = match direction {
                SignalDirection::Long  => price >= *tp2 && *tp1_hit && !*tp2_hit,
                SignalDirection::Short => price <= *tp2 && *tp1_hit && !*tp2_hit,
                SignalDirection::Flat  => false,
            };
            if tp2_triggered {
                let pnl = realized_pnl_xauusd(*entry_price, price, *direction, *lots * 0.35);
                *tp2_hit = true;
                *size_remaining -= 0.35;
                self.daily_pnl += pnl;
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    0.35,
                    entry_price: Some(price),
                    stop_loss:   Some(*stop_loss),
                    take_profit: Some(*tp3),
                    timestamp:   now(),
                });
            }

            // TP3 / POC (resto) — requiere TP2 ya tocado
            let tp3_triggered = match direction {
                SignalDirection::Long  => price >= *tp3 && *tp2_hit,
                SignalDirection::Short => price <= *tp3 && *tp2_hit,
                SignalDirection::Flat  => false,
            };
            if tp3_triggered {
                let pnl = realized_pnl_xauusd(*entry_price, price, *direction, *lots * *size_remaining);
                self.daily_pnl += pnl;
                self.position = FusionPosition::Flat;
                self.consecutive_losses = 0;
                return Some(Signal {
                    strategy_id: ctx.strategy_id,
                    symbol:      ctx.symbol.clone(),
                    direction:   SignalDirection::Flat,
                    strength:    1.0,
                    entry_price: Some(price),
                    stop_loss:   None,
                    take_profit: None,
                    timestamp:   now(),
                });
            }
        }
        None
    }

    async fn on_bar(&mut self, bar: &Bar, ctx: &StrategyContext) -> Option<Signal> {
        let high:  f64 = bar.high.to_string().parse().unwrap_or(0.0);
        let low:   f64 = bar.low.to_string().parse().unwrap_or(0.0);
        let close: f64 = bar.close.to_string().parse().unwrap_or(0.0);
        if close <= 0.0 { return None; }
        self.roll_trading_day(bar.timestamp);
        self.push_bar(high, low, close);
        self.evaluate(ctx)
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "strategy": "AKTS-FUSION v1.0",
            "account_equity": self.account_equity,
            "risk_pct": self.risk_pct,
            "entry_threshold_score": 7.0,
            "max_consecutive_losses": self.max_consecutive_losses,
            "daily_loss_limit_pct": self.daily_loss_limit_pct,
            "tp_levels": { "tp1_rr": 1.5, "tp2_rr": 2.5, "tp3": "POC" },
            "tp_sizes": { "tp1": "40%", "tp2": "35%", "tp3": "25%" },
            "sl_formula": "ATR(14,H1) × 1.25 ajustado a VAL/VAH",
            "assets": ["XAUUSD", "EURUSD", "GBPUSD", "USDJPY", "BTCUSD"]
        })
    }
}
