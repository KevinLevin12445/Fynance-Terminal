/// ML Regime Classification — Hidden Markov Model (2/3 state Viterbi approximation)
/// and feature engineering for market regime detection.
///
/// States: 0=Bear, 1=Sideways, 2=Bull
use serde::{Deserialize, Serialize};

// ── Feature Engineering ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeFeatures {
    pub timestamp: String,
    pub price: f64,
    pub roc_5: f64,      // Rate of change 5-period
    pub roc_20: f64,     // Rate of change 20-period
    pub vol_20: f64,     // Rolling 20-period volatility
    pub vol_60: f64,     // Rolling 60-period volatility
    pub trend_strength: f64, // ADX-like
    pub momentum: f64,   // Price vs 50-period SMA
    pub vol_ratio: f64,  // vol_20 / vol_60 (vol regime)
}

pub struct FeatureEngineering;

impl FeatureEngineering {
    pub fn compute(prices: &[f64], timestamps: &[String]) -> Vec<RegimeFeatures> {
        if prices.len() < 61 {
            return vec![];
        }

        let returns: Vec<f64> = prices
            .windows(2)
            .map(|w| (w[1] - w[0]) / w[0].max(1e-10))
            .collect();

        let n = prices.len();
        let mut features = Vec::new();

        for i in 60..n {
            let ts = timestamps.get(i).cloned().unwrap_or_else(|| format!("t_{}", i));

            let roc_5 = (prices[i] - prices[i - 5]) / prices[i - 5].max(1e-10);
            let roc_20 = (prices[i] - prices[i - 20]) / prices[i - 20].max(1e-10);

            let rets_20 = &returns[(i - 20)..(i - 1)];
            let vol_20 = Self::annualized_vol(rets_20);

            let rets_60 = &returns[(i - 60)..(i - 1)];
            let vol_60 = Self::annualized_vol(rets_60);

            let sma_50: f64 = prices[(i - 50)..i].iter().sum::<f64>() / 50.0;
            let momentum = (prices[i] - sma_50) / sma_50.max(1e-10);

            // Simplified trend strength: |roc_20| normalized by vol_20
            let trend_strength = if vol_20 > 1e-10 {
                (roc_20.abs() / vol_20).min(3.0)
            } else {
                0.0
            };

            let vol_ratio = if vol_60 > 1e-10 { vol_20 / vol_60 } else { 1.0 };

            features.push(RegimeFeatures {
                timestamp: ts,
                price: prices[i],
                roc_5,
                roc_20,
                vol_20,
                vol_60,
                trend_strength,
                momentum,
                vol_ratio,
            });
        }

        features
    }

    fn annualized_vol(returns: &[f64]) -> f64 {
        if returns.len() < 2 {
            return 0.0;
        }
        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>()
            / (returns.len() - 1) as f64;
        (var * 252.0).sqrt()
    }
}

// ── HMM-like Regime Classifier ────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MarketRegime {
    Bear,
    Sideways,
    Bull,
    HighVolatility,
    LowVolatility,
}

impl std::fmt::Display for MarketRegime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bear => write!(f, "Bear"),
            Self::Sideways => write!(f, "Sideways"),
            Self::Bull => write!(f, "Bull"),
            Self::HighVolatility => write!(f, "High Volatility"),
            Self::LowVolatility => write!(f, "Low Volatility"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimePoint {
    pub timestamp: String,
    pub regime: String,
    pub regime_code: u8,
    pub confidence: f64,
    pub bull_prob: f64,
    pub bear_prob: f64,
    pub sideways_prob: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeClassificationResult {
    pub series: Vec<RegimePoint>,
    pub current_regime: String,
    pub current_confidence: f64,
    pub regime_distribution: RegimeDistribution,
    pub transitions: Vec<RegimeTransition>,
    pub avg_regime_duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeDistribution {
    pub bull_pct: f64,
    pub bear_pct: f64,
    pub sideways_pct: f64,
    pub high_vol_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeTransition {
    pub timestamp: String,
    pub from_regime: String,
    pub to_regime: String,
}

pub struct RegimeClassifier;

impl RegimeClassifier {
    /// Classify market regimes from price features using threshold rules + smoothing.
    pub fn classify(features: &[RegimeFeatures]) -> RegimeClassificationResult {
        if features.is_empty() {
            return RegimeClassificationResult {
                series: vec![],
                current_regime: "Unknown".into(),
                current_confidence: 0.0,
                regime_distribution: RegimeDistribution {
                    bull_pct: 0.0, bear_pct: 0.0, sideways_pct: 0.0, high_vol_pct: 0.0,
                },
                transitions: vec![],
                avg_regime_duration: 0.0,
            };
        }

        // Compute volatility percentiles for vol regime classification
        let vols: Vec<f64> = features.iter().map(|f| f.vol_20).collect();
        let mut sorted_vols = vols.clone();
        sorted_vols.sort_by(|a, b| a.total_cmp(b));
        let vol_p33 = sorted_vols[sorted_vols.len() / 3];
        let vol_p67 = sorted_vols[sorted_vols.len() * 2 / 3];

        let mut raw_series: Vec<RegimePoint> = features.iter().map(|f| {
            Self::classify_single(f, vol_p33, vol_p67)
        }).collect();

        // Apply 5-period smoothing (majority vote)
        Self::smooth_regimes(&mut raw_series, 5);

        // Compute transitions
        let mut transitions = Vec::new();
        for i in 1..raw_series.len() {
            if raw_series[i].regime != raw_series[i - 1].regime {
                transitions.push(RegimeTransition {
                    timestamp: raw_series[i].timestamp.clone(),
                    from_regime: raw_series[i - 1].regime.clone(),
                    to_regime: raw_series[i].regime.clone(),
                });
            }
        }

        // Distribution
        let n = raw_series.len() as f64;
        let bull_n = raw_series.iter().filter(|p| p.regime == "Bull").count() as f64;
        let bear_n = raw_series.iter().filter(|p| p.regime == "Bear").count() as f64;
        let side_n = raw_series.iter().filter(|p| p.regime == "Sideways").count() as f64;
        let hvol_n = raw_series.iter().filter(|p| p.regime == "High Volatility").count() as f64;

        // Average regime duration
        let avg_dur = if !transitions.is_empty() {
            n / (transitions.len() as f64 + 1.0)
        } else {
            n
        };

        let current = match raw_series.last().cloned() {
            Some(r) => r,
            None => return RegimeClassificationResult {
                current_regime: "Sideways".into(),
                current_confidence: 0.0,
                series: vec![],
                regime_distribution: RegimeDistribution {
                    bull_pct: 0.0, bear_pct: 0.0, sideways_pct: 100.0, high_vol_pct: 0.0,
                },
                transitions: vec![],
                avg_regime_duration: 0.0,
            },
        };

        RegimeClassificationResult {
            current_regime: current.regime.clone(),
            current_confidence: current.confidence,
            series: raw_series,
            regime_distribution: RegimeDistribution {
                bull_pct: bull_n / n * 100.0,
                bear_pct: bear_n / n * 100.0,
                sideways_pct: side_n / n * 100.0,
                high_vol_pct: hvol_n / n * 100.0,
            },
            transitions,
            avg_regime_duration: avg_dur,
        }
    }

    fn classify_single(f: &RegimeFeatures, _vol_p33: f64, vol_p67: f64) -> RegimePoint {
        // Scoring system: accumulate bull/bear/sideways scores
        let mut bull_score = 0.0_f64;
        let mut bear_score = 0.0_f64;
        let mut side_score = 0.0_f64;

        // Momentum signals
        if f.momentum > 0.02 { bull_score += 2.0; }
        else if f.momentum > 0.005 { bull_score += 1.0; }
        else if f.momentum < -0.02 { bear_score += 2.0; }
        else if f.momentum < -0.005 { bear_score += 1.0; }
        else { side_score += 2.0; }

        // ROC signals
        if f.roc_20 > 0.03 { bull_score += 1.5; }
        else if f.roc_20 < -0.03 { bear_score += 1.5; }
        else { side_score += 1.0; }

        if f.roc_5 > 0.01 { bull_score += 0.5; }
        else if f.roc_5 < -0.01 { bear_score += 0.5; }

        // Trend strength
        if f.trend_strength > 1.5 {
            if f.momentum > 0.0 { bull_score += 1.0; } else { bear_score += 1.0; }
        } else {
            side_score += 0.5;
        }

        // Vol regime overlay
        let regime = if f.vol_20 > vol_p67 * 1.5 {
            // Extreme volatility overrides
            "High Volatility".to_string()
        } else {
            let total = (bull_score + bear_score + side_score).max(1e-10);
            let bp = bull_score / total;
            let brp = bear_score / total;
            let sp = side_score / total;

            let (regime, code) = if bp > brp && bp > sp {
                ("Bull", 2u8)
            } else if brp > bp && brp > sp {
                ("Bear", 0u8)
            } else {
                ("Sideways", 1u8)
            };
            let _ = code;
            regime.to_string()
        };

        let total = (bull_score + bear_score + side_score).max(1e-10);
        let bull_prob = bull_score / total;
        let bear_prob = bear_score / total;
        let sideways_prob = side_score / total;
        let confidence = bull_prob.max(bear_prob).max(sideways_prob);

        let regime_code = match regime.as_str() {
            "Bull" => 2,
            "Bear" => 0,
            "Sideways" => 1,
            _ => 3,
        };

        RegimePoint {
            timestamp: f.timestamp.clone(),
            regime,
            regime_code,
            confidence,
            bull_prob,
            bear_prob,
            sideways_prob,
        }
    }

    fn smooth_regimes(series: &mut [RegimePoint], window: usize) {
        if series.len() < window { return; }
        let original: Vec<String> = series.iter().map(|p| p.regime.clone()).collect();
        for i in window..series.len() {
            let window_regimes = &original[(i - window)..=i];
            let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
            for r in window_regimes { *counts.entry(r.as_str()).or_insert(0) += 1; }
            let dominant = counts.iter().max_by_key(|(_, c)| *c).map(|(r, _)| *r).unwrap_or(&original[i]);
            series[i].regime = dominant.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_engineering_requires_min_length() {
        let prices: Vec<f64> = (0..60).map(|i| 100.0 + i as f64).collect();
        let ts: Vec<String> = (0..60).map(|i| format!("t_{}", i)).collect();
        let features = FeatureEngineering::compute(&prices, &ts);
        assert!(features.is_empty(), "should be empty with only 60 prices");
    }

    #[test]
    fn regime_classifier_bull_market() {
        let prices: Vec<f64> = (0..200).map(|i| 100.0 + i as f64 * 0.5).collect();
        let ts: Vec<String> = (0..200).map(|i| format!("t_{}", i)).collect();
        let features = FeatureEngineering::compute(&prices, &ts);
        assert!(!features.is_empty());
        let result = RegimeClassifier::classify(&features);
        assert_eq!(result.current_regime, "Bull");
    }
}
