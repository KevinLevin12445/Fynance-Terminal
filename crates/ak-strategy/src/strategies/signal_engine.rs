/// AK-SIGNAL-ENGINE v1.0 — Weighted Feature Scoring Models
///
/// Capa de formalizacion de investigacion -> senal, separada de la capa de
/// ejecucion. NO gestiona posiciones, SL/TP ni sizing (eso vive en
/// `akts_fusion.rs::FusionScore` / `AktsFusionStrategy`). Este motor solo
/// traduce features deterministicas (definidas en el documento de
/// especificacion de features XAUUSD/BTCUSD) en un score 0-100 por senal,
/// con una puerta de activacion (`score > 80`) y vetos independientes de
/// "no trade" que pueden bloquear la senal incluso con score alto.
///
/// Seis modelos:
///   XAUUSD: Momentum Continuation, Mean Reversion, Volatility Expansion
///   BTCUSD: Liquidation Reversal, Cascade Continuation, Mean Reversion After Cascade
///
/// Cada `*Score` expone:
///   - `total`             : f64, 0-100
///   - `features_triggered`: cuantos componentes ponderados dispararon
///   - `features_total`    : cuantos componentes tiene la senal
///   - `confidence`        : (features_triggered / features_total) * 100
///                            — amplitud de confirmacion, INDEPENDIENTE del
///                            score ponderado (un score alto con 1 feature
///                            dominante no es lo mismo que un score alto con
///                            5 features corroborando).
///   - `blocked`           : bool — true si alguna no-trade condition aplica
///   - `block_reasons`     : Vec<&'static str> — por que, si blocked
///   - `is_active()`       : `total > 80.0 && !blocked`
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// XAUUSD — Feature snapshot (inputs ya calculados aguas arriba siguiendo la
// especificacion de features; este motor solo aplica los umbrales y pesos)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum XauVolRegime {
    HighVol,
    #[default]
    NormalVol,
    LowVol,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct XauFeatureSnapshot {
    /// SESSION_VOLATILITY: z-score de RV_session vs su media movil de 30 dias.
    pub session_vol_zscore: f64,
    /// LONDON_NY_OVERLAP_VOLATILITY: RV_overlap / RV_fullday.
    pub overlap_vol_ratio: f64,
    /// VWAP_DEVIATION: (P - VWAP) / sigma_VWAP, con signo.
    pub vwap_deviation_z: f64,
    /// VOLATILITY_EXPANSION: ATR(14) / SMA(ATR(14), 20).
    pub atr_ratio: f64,
    /// STRONG_INTRADAY_MOVE: percentil del rango diario normalizado R_d
    /// dentro de la distribucion movil de 60 dias (0-100).
    pub daily_range_percentile: f64,
    /// FOMC_SHOCK_VOLATILITY: sigmas por encima de la RV base de 5min no-FOMC.
    pub fomc_shock_vol_sigma: f64,
    /// SESSION_SEASONALITY_BEHAVIOR: z-score vs baseline (sesion, dia-semana).
    pub seasonal_zscore: f64,
    /// INTRADAY_VOLATILITY_CLUSTERING: alpha+beta del GARCH(1,1) ajustado.
    pub vol_clustering_persistence: f64,
    /// REGIME_CLASSIFICATION: estado ya clasificado (percentil ATR vs 252d).
    pub regime: XauVolRegime,
}

impl XauFeatureSnapshot {
    pub fn session_volatility_elevated(&self) -> bool { self.session_vol_zscore > 1.0 }
    pub fn overlap_dominant(&self) -> bool { self.overlap_vol_ratio > 0.40 }
    pub fn abnormal_vwap_deviation(&self) -> bool { self.vwap_deviation_z.abs() > 1.8 }
    pub fn volatility_expansion(&self) -> bool { self.atr_ratio > 1.4 }
    pub fn strong_intraday_move(&self) -> bool { self.daily_range_percentile > 90.0 }
    pub fn fomc_shock(&self) -> bool { self.fomc_shock_vol_sigma > 3.0 }
    pub fn seasonal_anomaly(&self) -> bool { self.seasonal_zscore.abs() > 1.5 }
    pub fn high_clustering(&self) -> bool { self.vol_clustering_persistence > 0.85 }
    pub fn low_clustering(&self) -> bool { self.vol_clustering_persistence < 0.60 }
}

// ─────────────────────────────────────────────────────────────────────────────
// XAUUSD — Signal 1: Momentum Continuation
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct MomentumContinuationScore {
    pub total: f64,
    pub features_triggered: u8,
    pub features_total: u8,
    pub confidence: f64,
    pub blocked: bool,
    pub block_reasons: Vec<&'static str>,
}

impl MomentumContinuationScore {
    pub fn evaluate(f: &XauFeatureSnapshot) -> Self {
        let mut total = 0.0_f64;
        let mut hit = 0u8;
        const TOTAL_FEATURES: u8 = 6;

        if f.strong_intraday_move() { total += 25.0; hit += 1; }
        if f.volatility_expansion() { total += 20.0; hit += 1; }
        if f.regime == XauVolRegime::HighVol { total += 20.0; hit += 1; }
        if f.overlap_dominant() { total += 15.0; hit += 1; }
        if f.high_clustering() { total += 10.0; hit += 1; }
        // VWAP deviation must be in the same direction as the move it's confirming.
        if f.abnormal_vwap_deviation() && f.vwap_deviation_z.signum() == f.session_vol_zscore.signum() {
            total += 10.0;
            hit += 1;
        }

        let mut block_reasons = Vec::new();
        if f.regime == XauVolRegime::LowVol {
            block_reasons.push("REGIME_CLASSIFICATION = LOW_VOL_REGIME contradicts continuation premise");
        }
        if f.vol_clustering_persistence < 0.50 {
            block_reasons.push("vol persistence < 0.50 — shocks decaying too fast for continuation");
        }

        Self {
            total,
            features_triggered: hit,
            features_total: TOTAL_FEATURES,
            confidence: (hit as f64 / TOTAL_FEATURES as f64) * 100.0,
            blocked: !block_reasons.is_empty(),
            block_reasons,
        }
    }

    pub fn is_active(&self) -> bool {
        self.total > 80.0 && !self.blocked
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// XAUUSD — Signal 2: Mean Reversion
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct MeanReversionScore {
    pub total: f64,
    pub features_triggered: u8,
    pub features_total: u8,
    pub confidence: f64,
    pub blocked: bool,
    pub block_reasons: Vec<&'static str>,
}

impl MeanReversionScore {
    pub fn evaluate(f: &XauFeatureSnapshot) -> Self {
        let mut total = 0.0_f64;
        let mut hit = 0u8;
        const TOTAL_FEATURES: u8 = 6;

        if f.abnormal_vwap_deviation() { total += 30.0; hit += 1; }
        if f.regime != XauVolRegime::HighVol { total += 20.0; hit += 1; }
        if f.seasonal_anomaly() { total += 15.0; hit += 1; }
        if f.low_clustering() { total += 15.0; hit += 1; }
        if f.session_volatility_elevated() { total += 10.0; hit += 1; }
        if !f.strong_intraday_move() { total += 10.0; hit += 1; }

        let mut block_reasons = Vec::new();
        if f.regime == XauVolRegime::HighVol {
            block_reasons.push("REGIME_CLASSIFICATION = HIGH_VOL_REGIME undermines reversion reliability");
        }
        if f.high_clustering() {
            block_reasons.push("vol persistence > 0.85 — deviation may extend rather than revert");
        }
        if f.fomc_shock() {
            block_reasons.push("FOMC_SHOCK_VOLATILITY active — volatility-injection window, not a stable reversion setup");
        }

        Self {
            total,
            features_triggered: hit,
            features_total: TOTAL_FEATURES,
            confidence: (hit as f64 / TOTAL_FEATURES as f64) * 100.0,
            blocked: !block_reasons.is_empty(),
            block_reasons,
        }
    }

    pub fn is_active(&self) -> bool {
        self.total > 80.0 && !self.blocked
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// XAUUSD — Signal 3: Volatility Expansion
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct VolatilityExpansionScore {
    pub total: f64,
    pub features_triggered: u8,
    pub features_total: u8,
    pub confidence: f64,
    pub blocked: bool,
    pub block_reasons: Vec<&'static str>,
}

impl VolatilityExpansionScore {
    pub fn evaluate(f: &XauFeatureSnapshot) -> Self {
        let mut total = 0.0_f64;
        let mut hit = 0u8;
        const TOTAL_FEATURES: u8 = 5;

        if f.volatility_expansion() { total += 25.0; hit += 1; }
        if f.fomc_shock() { total += 25.0; hit += 1; }
        if f.overlap_dominant() { total += 20.0; hit += 1; }
        if f.high_clustering() { total += 15.0; hit += 1; }
        if f.seasonal_anomaly() { total += 15.0; hit += 1; }

        let mut block_reasons = Vec::new();
        // Expansion must be attributable to one of the two documented drivers
        // (session-overlap concentration or an FOMC shock) — otherwise it's
        // treated as unexplained noise rather than a flagged regime shift.
        if !f.overlap_dominant() && !f.fomc_shock() {
            block_reasons.push("expansion not attributable to overlap concentration or FOMC shock — unexplained, treated as noise");
        }

        Self {
            total,
            features_triggered: hit,
            features_total: TOTAL_FEATURES,
            confidence: (hit as f64 / TOTAL_FEATURES as f64) * 100.0,
            blocked: !block_reasons.is_empty(),
            block_reasons,
        }
    }

    pub fn is_active(&self) -> bool {
        self.total > 80.0 && !self.blocked
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// BTCUSD — Feature snapshot
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BtcFeatureSnapshot {
    /// LIQUIDATION_INTENSITY inputs: LiqVol_t vs rolling-48h mean/std (USD).
    pub liq_volume_usd: f64,
    pub liq_vol_mean_48h: f64,
    pub liq_vol_std_48h: f64,
    /// LIQUIDATION_VELOCITY: z-score of d(LiqVol)/dt over rolling 48h.
    pub liq_velocity_zscore: f64,
    /// CASCADE_ACCELERATION inputs.
    pub liq_accel_positive: bool,
    pub cascade_coupling_corr: f64, // rolling_corr(LIQ_VELOCITY, |r|, 10min)
    /// CASCADE_EXHAUSTION inputs.
    pub exhaustion_ratio: f64,        // LiqVol_t / LiqVol_peak
    pub exhaustion_bars_confirmed: u32, // consecutive bars with ratio < 0.30
    /// SPREAD_WIDENING: current spread / rolling-60min mean spread.
    pub spread_widening_ratio: f64,
    /// LOW_LIQUIDITY_DETECTION: depth / rolling-7d same-hour mean depth.
    pub depth_ratio: f64,
    /// FORCED_LIQUIDATION_ANOMALY: percentile of forced-ratio in rolling 30d (0-100).
    pub forced_ratio_percentile: f64,
    /// OPEN_INTEREST_COLLAPSE: 15-min OI percentage change (e.g. -0.12 = -12%).
    pub oi_change_15min_pct: f64,
    /// FUNDING_RATE_ANOMALY: z-score of funding rate vs rolling 30d.
    pub funding_zscore: f64,
    /// MEAN_REVERSION_PROBABILITY_AFTER_LIQUIDATION inputs.
    pub mean_reversion_prob: f64,   // empirical P(reversal | exhaustion), 0-1
    pub mean_reversion_n_events: u32, // sample size behind the estimate above
}

impl BtcFeatureSnapshot {
    pub fn liquidation_intensity_high(&self) -> bool {
        self.liq_volume_usd > self.liq_vol_mean_48h + 2.5 * self.liq_vol_std_48h
    }
    pub fn liquidation_velocity_spike(&self) -> bool { self.liq_velocity_zscore > 3.0 }
    pub fn cascade_acceleration(&self) -> bool {
        self.liq_accel_positive && self.cascade_coupling_corr > 0.70
    }
    pub fn cascade_exhaustion(&self) -> bool {
        self.exhaustion_ratio < 0.30 && self.exhaustion_bars_confirmed >= 3
    }
    pub fn spread_widening(&self) -> bool { self.spread_widening_ratio > 1.30 }
    pub fn low_liquidity_regime(&self) -> bool { self.depth_ratio < 0.50 }
    pub fn forced_liquidation_anomaly(&self) -> bool { self.forced_ratio_percentile > 95.0 }
    pub fn open_interest_collapse(&self) -> bool { self.oi_change_15min_pct < -0.10 }
    pub fn funding_rate_anomaly(&self) -> bool { self.funding_zscore.abs() > 2.0 }

    /// One-sided z-test of MEAN_REVERSION_PROB against H0: p = 0.5.
    /// Significant at 95% one-sided confidence if z > 1.645.
    pub fn mean_reversion_significant(&self) -> bool {
        if self.mean_reversion_n_events == 0 {
            return false;
        }
        let n = self.mean_reversion_n_events as f64;
        let se = (0.25_f64 / n).sqrt();
        if se < 1e-10 {
            return false;
        }
        let z = (self.mean_reversion_prob - 0.5) / se;
        z > 1.645
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// BTCUSD — Signal 4: Liquidation Reversal
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct LiquidationReversalScore {
    pub total: f64,
    pub features_triggered: u8,
    pub features_total: u8,
    pub confidence: f64,
    pub blocked: bool,
    pub block_reasons: Vec<&'static str>,
}

impl LiquidationReversalScore {
    pub fn evaluate(f: &BtcFeatureSnapshot) -> Self {
        let mut total = 0.0_f64;
        let mut hit = 0u8;
        const TOTAL_FEATURES: u8 = 6;

        if f.cascade_exhaustion() { total += 30.0; hit += 1; }
        if f.mean_reversion_significant() { total += 25.0; hit += 1; }
        if f.liquidation_intensity_high() { total += 15.0; hit += 1; }
        if f.open_interest_collapse() { total += 15.0; hit += 1; }
        if f.forced_liquidation_anomaly() { total += 10.0; hit += 1; }
        if f.funding_rate_anomaly() { total += 5.0; hit += 1; }

        let mut block_reasons = Vec::new();
        if f.low_liquidity_regime() {
            block_reasons.push("LOW_LIQUIDITY_REGIME active — unreliable fills");
        }
        if f.spread_widening() {
            block_reasons.push("SPREAD_WIDENING active — dislocation has not normalized yet");
        }
        if f.cascade_acceleration() {
            block_reasons.push("CASCADE_ACCELERATION active — contradicts the exhaustion claim");
        }

        Self {
            total,
            features_triggered: hit,
            features_total: TOTAL_FEATURES,
            confidence: (hit as f64 / TOTAL_FEATURES as f64) * 100.0,
            blocked: !block_reasons.is_empty(),
            block_reasons,
        }
    }

    pub fn is_active(&self) -> bool {
        self.total > 80.0 && !self.blocked
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// BTCUSD — Signal 5: Cascade Continuation
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct CascadeContinuationScore {
    pub total: f64,
    pub features_triggered: u8,
    pub features_total: u8,
    pub confidence: f64,
    pub blocked: bool,
    pub block_reasons: Vec<&'static str>,
}

impl CascadeContinuationScore {
    pub fn evaluate(f: &BtcFeatureSnapshot) -> Self {
        let mut total = 0.0_f64;
        let mut hit = 0u8;
        const TOTAL_FEATURES: u8 = 6;

        if f.cascade_acceleration() { total += 30.0; hit += 1; }
        if f.liquidation_velocity_spike() { total += 20.0; hit += 1; }
        if f.liquidation_intensity_high() { total += 15.0; hit += 1; }
        if f.low_liquidity_regime() { total += 15.0; hit += 1; }
        if f.spread_widening() { total += 10.0; hit += 1; }
        if f.funding_rate_anomaly() { total += 10.0; hit += 1; }

        let mut block_reasons = Vec::new();
        if f.cascade_exhaustion() {
            block_reasons.push("CASCADE_EXHAUSTION active — mutually exclusive with an active cascade");
        }
        if f.mean_reversion_significant() {
            block_reasons.push("MEAN_REVERSION_REGIME_SIGNIFICANT — statistically significant reversal evidence opposes continuation");
        }
        if f.open_interest_collapse() && !f.forced_liquidation_anomaly() {
            block_reasons.push("OI collapsed without a current forced-liquidation anomaly — looks like past-peak deleveraging, not active cascade fuel");
        }

        Self {
            total,
            features_triggered: hit,
            features_total: TOTAL_FEATURES,
            confidence: (hit as f64 / TOTAL_FEATURES as f64) * 100.0,
            blocked: !block_reasons.is_empty(),
            block_reasons,
        }
    }

    pub fn is_active(&self) -> bool {
        self.total > 80.0 && !self.blocked
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// BTCUSD — Signal 6: Mean Reversion After Cascade
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct MeanReversionAfterCascadeScore {
    pub total: f64,
    pub features_triggered: u8,
    pub features_total: u8,
    pub confidence: f64,
    pub blocked: bool,
    pub block_reasons: Vec<&'static str>,
}

impl MeanReversionAfterCascadeScore {
    pub fn evaluate(f: &BtcFeatureSnapshot) -> Self {
        let mut total = 0.0_f64;
        let mut hit = 0u8;
        const TOTAL_FEATURES: u8 = 5;

        if f.mean_reversion_significant() { total += 35.0; hit += 1; }
        if f.cascade_exhaustion() { total += 25.0; hit += 1; }
        if f.open_interest_collapse() { total += 15.0; hit += 1; }
        if f.funding_rate_anomaly() { total += 15.0; hit += 1; }
        if f.forced_liquidation_anomaly() { total += 10.0; hit += 1; }

        let mut block_reasons = Vec::new();
        if f.low_liquidity_regime() {
            block_reasons.push("LOW_LIQUIDITY_REGIME active — unreliable fills");
        }
        if f.cascade_acceleration() {
            block_reasons.push("CASCADE_ACCELERATION active — cascade not yet exhausted");
        }
        if f.mean_reversion_n_events < 20 {
            block_reasons.push("mean_reversion_n_events < 20 — sample size too small for the z-test behind the largest-weighted feature to be reliable");
        }

        Self {
            total,
            features_triggered: hit,
            features_total: TOTAL_FEATURES,
            confidence: (hit as f64 / TOTAL_FEATURES as f64) * 100.0,
            blocked: !block_reasons.is_empty(),
            block_reasons,
        }
    }

    pub fn is_active(&self) -> bool {
        self.total > 80.0 && !self.blocked
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Aggregators — evaluate every signal for an asset against one snapshot
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct XauSignalReport {
    pub momentum_continuation: MomentumContinuationScore,
    pub mean_reversion: MeanReversionScore,
    pub volatility_expansion: VolatilityExpansionScore,
}

impl XauSignalReport {
    pub fn evaluate(f: &XauFeatureSnapshot) -> Self {
        Self {
            momentum_continuation: MomentumContinuationScore::evaluate(f),
            mean_reversion: MeanReversionScore::evaluate(f),
            volatility_expansion: VolatilityExpansionScore::evaluate(f),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BtcSignalReport {
    pub liquidation_reversal: LiquidationReversalScore,
    pub cascade_continuation: CascadeContinuationScore,
    pub mean_reversion_after_cascade: MeanReversionAfterCascadeScore,
}

impl BtcSignalReport {
    pub fn evaluate(f: &BtcFeatureSnapshot) -> Self {
        Self {
            liquidation_reversal: LiquidationReversalScore::evaluate(f),
            cascade_continuation: CascadeContinuationScore::evaluate(f),
            mean_reversion_after_cascade: MeanReversionAfterCascadeScore::evaluate(f),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests — verify weights sum to 100 and the >80 gate behaves as specified
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn full_xau_snapshot() -> XauFeatureSnapshot {
        XauFeatureSnapshot {
            session_vol_zscore: 1.5,
            overlap_vol_ratio: 0.55,
            vwap_deviation_z: 2.0,
            atr_ratio: 1.6,
            daily_range_percentile: 95.0,
            fomc_shock_vol_sigma: 0.0,
            seasonal_zscore: 2.0,
            vol_clustering_persistence: 0.90,
            regime: XauVolRegime::HighVol,
        }
    }

    #[test]
    fn momentum_continuation_maxes_at_100_and_activates() {
        let f = full_xau_snapshot();
        let s = MomentumContinuationScore::evaluate(&f);
        assert_eq!(s.total, 100.0);
        assert_eq!(s.features_triggered, 6);
        assert!(s.is_active());
    }

    #[test]
    fn momentum_continuation_blocked_in_low_vol_regime_despite_score() {
        let mut f = full_xau_snapshot();
        f.regime = XauVolRegime::LowVol;
        let s = MomentumContinuationScore::evaluate(&f);
        // regime feeds both the +20 score component and the veto here, so this
        // case shows the two are logically coupled (can't be high-vol-trending
        // and low-vol at once). The clean case of "veto overrides an unrelated
        // high score" is `liquidation_reversal_blocked_while_spread_still_wide`
        // below, where the vetoing field isn't a scored component at all.
        assert!(s.blocked, "low-vol regime must veto the signal regardless of score");
        assert!(!s.is_active());
    }

    #[test]
    fn mean_reversion_score_below_threshold_does_not_activate() {
        let f = XauFeatureSnapshot {
            vwap_deviation_z: 0.5, // below 1.8 — biggest weight (30) not triggered
            regime: XauVolRegime::NormalVol,
            ..Default::default()
        };
        let s = MeanReversionScore::evaluate(&f);
        assert!(s.total <= 80.0);
        assert!(!s.is_active());
    }

    fn full_btc_snapshot() -> BtcFeatureSnapshot {
        BtcFeatureSnapshot {
            liq_volume_usd: 500_000.0,
            liq_vol_mean_48h: 100_000.0,
            liq_vol_std_48h: 50_000.0,
            liq_velocity_zscore: 4.0,
            liq_accel_positive: false,
            cascade_coupling_corr: 0.2,
            exhaustion_ratio: 0.10,
            exhaustion_bars_confirmed: 5,
            spread_widening_ratio: 1.0,
            depth_ratio: 1.2,
            forced_ratio_percentile: 99.0,
            oi_change_15min_pct: -0.15,
            funding_zscore: 2.5,
            mean_reversion_prob: 0.75,
            mean_reversion_n_events: 50,
        }
    }

    #[test]
    fn liquidation_reversal_activates_on_clean_exhaustion() {
        let f = full_btc_snapshot();
        let s = LiquidationReversalScore::evaluate(&f);
        assert_eq!(s.total, 100.0);
        assert!(s.is_active());
    }

    #[test]
    fn liquidation_reversal_blocked_while_spread_still_wide() {
        let mut f = full_btc_snapshot();
        f.spread_widening_ratio = 1.5; // still wide — dislocation not normalized
        let s = LiquidationReversalScore::evaluate(&f);
        assert_eq!(s.total, 100.0, "score itself is unaffected by the veto");
        assert!(s.blocked);
        assert!(!s.is_active());
    }

    #[test]
    fn mean_reversion_after_cascade_blocked_on_small_sample() {
        let mut f = full_btc_snapshot();
        f.cascade_coupling_corr = 0.0;
        f.mean_reversion_n_events = 5; // below the n>=20 statistical-power gate
        let s = MeanReversionAfterCascadeScore::evaluate(&f);
        assert!(s.blocked);
        assert!(!s.is_active());
    }

    #[test]
    fn confidence_is_breadth_not_magnitude() {
        // Three of six weighted features trigger (exhaustion + mr_significant +
        // liq_intensity = 70/100); confidence should reflect 3/6 = 50%,
        // independent of the point total.
        let f = BtcFeatureSnapshot {
            liq_volume_usd: 500_000.0,
            liq_vol_mean_48h: 100_000.0,
            liq_vol_std_48h: 50_000.0,
            exhaustion_ratio: 0.10,
            exhaustion_bars_confirmed: 5,
            mean_reversion_prob: 0.75,
            mean_reversion_n_events: 50,
            ..Default::default()
        };
        let s = LiquidationReversalScore::evaluate(&f);
        assert_eq!(s.features_triggered, 3); // exhaustion + mr_significant + liq_intensity
        assert!((s.confidence - 50.0).abs() < 1e-9);
    }
}
