use serde::{Deserialize, Serialize};

use crate::curve::YieldCurve;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YieldAnomaly {
    pub tenor_years: f64,
    pub observed_yield: f64,
    pub expected_yield: f64,
    pub z_score: f64,
    pub severity: String,
}

pub fn detect_anomalies(curve: &YieldCurve, historical: &[Vec<f64>]) -> Vec<YieldAnomaly> {
    if historical.is_empty() {
        return vec![];
    }

    let n_tenors = curve.points.len();
    let mut means = vec![0.0_f64; n_tenors];
    let mut stds = vec![0.0_f64; n_tenors];

    for t in 0..n_tenors {
        let values: Vec<f64> = historical.iter().filter_map(|h| h.get(t).copied()).collect();
        if values.is_empty() {
            continue;
        }
        means[t] = values.iter().sum::<f64>() / values.len() as f64;
        let var = values.iter().map(|v| (v - means[t]).powi(2)).sum::<f64>() / values.len() as f64;
        stds[t] = var.sqrt();
    }

    curve
        .points
        .iter()
        .enumerate()
        .filter_map(|(i, point)| {
            if stds[i] < 1e-10 {
                return None;
            }
            let z = (point.yield_pct - means[i]) / stds[i];
            if z.abs() > 2.0 {
                Some(YieldAnomaly {
                    tenor_years: point.tenor_years,
                    observed_yield: point.yield_pct,
                    expected_yield: means[i],
                    z_score: z,
                    severity: if z.abs() > 3.0 { "critical".into() } else { "warning".into() },
                })
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{YieldCurve, YieldCurvePoint};

    #[test]
    fn detects_yield_anomaly() {
        let curve = YieldCurve {
            currency: "USD".into(),
            timestamp: "2026-01-01T00:00:00Z".into(),
            points: vec![
                YieldCurvePoint { tenor_years: 2.0, yield_pct: 5.0 },
                YieldCurvePoint { tenor_years: 10.0, yield_pct: 4.0 },
            ],
        };
        let historical = vec![vec![4.0, 4.1], vec![4.1, 4.0], vec![4.0, 4.2]];
        let anomalies = detect_anomalies(&curve, &historical);
        assert!(!anomalies.is_empty());
    }
}
