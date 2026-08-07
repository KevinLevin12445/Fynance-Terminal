use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationRegime {
    pub regime: String,
    pub current_correlation: f64,
    pub rolling_mean: f64,
    pub rolling_std: f64,
    pub z_score: f64,
    pub confidence: f64,
}

pub struct CorrelationRegimeDetector;

impl CorrelationRegimeDetector {
    pub fn detect(correlations: &[f64], window: usize) -> CorrelationRegime {
        if correlations.is_empty() {
            return CorrelationRegime {
                regime: "unknown".into(),
                current_correlation: 0.0,
                rolling_mean: 0.0,
                rolling_std: 0.0,
                z_score: 0.0,
                confidence: 0.0,
            };
        }

        let current = *correlations.last().unwrap_or(&0.0);
        let slice = if correlations.len() > window {
            &correlations[correlations.len() - window..]
        } else {
            correlations
        };

        let mean = slice.iter().sum::<f64>() / slice.len() as f64;
        let variance = slice.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / slice.len() as f64;
        let std = variance.sqrt();
        let z = if std > 1e-10 { (current - mean) / std } else { 0.0 };

        let regime = if z > 1.5 {
            "high_correlation"
        } else if z < -1.5 {
            "decoupling"
        } else if current.abs() < 0.2 {
            "uncorrelated"
        } else {
            "normal"
        };

        CorrelationRegime {
            regime: regime.into(),
            current_correlation: current,
            rolling_mean: mean,
            rolling_std: std,
            z_score: z,
            confidence: (1.0 - (-z.abs()).exp()).min(1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_high_correlation_regime() {
        let corrs: Vec<f64> = (0..60).map(|i| if i > 50 { 0.95 } else { 0.3 }).collect();
        let regime = CorrelationRegimeDetector::detect(&corrs, 30);
        assert_eq!(regime.regime, "high_correlation");
    }
}
