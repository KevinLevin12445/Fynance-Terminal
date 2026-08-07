use serde::{Deserialize, Serialize};

use crate::correlation::pearson_correlation;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicCorrelationPoint {
    pub timestamp: String,
    pub symbol_a: String,
    pub symbol_b: String,
    pub correlation: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicCorrelationSeries {
    pub symbol_a: String,
    pub symbol_b: String,
    pub window: u32,
    pub series: Vec<DynamicCorrelationPoint>,
    pub current: f64,
    pub mean: f64,
    pub std: f64,
    pub regime: String,
}

pub struct DynamicCorrelationEngine;

impl DynamicCorrelationEngine {
    pub fn compute(
        symbol_a: &str,
        symbol_b: &str,
        returns_a: &[f64],
        returns_b: &[f64],
        window: usize,
        timestamps: &[String],
    ) -> DynamicCorrelationSeries {
        let mut series = Vec::new();

        for i in window..returns_a.len().min(returns_b.len()) {
            let ra = &returns_a[i - window..i];
            let rb = &returns_b[i - window..i];
            let corr = pearson_correlation(ra, rb);
            series.push(DynamicCorrelationPoint {
                timestamp: timestamps.get(i).cloned().unwrap_or_else(|| format!("t_{}", i)),
                symbol_a: symbol_a.into(),
                symbol_b: symbol_b.into(),
                correlation: corr,
            });
        }

        let corrs: Vec<f64> = series.iter().map(|p| p.correlation).collect();
        let current = corrs.last().copied().unwrap_or(0.0);
        let mean = if !corrs.is_empty() {
            corrs.iter().sum::<f64>() / corrs.len() as f64
        } else {
            0.0
        };
        let std = if corrs.len() > 1 {
            let var = corrs.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / (corrs.len() - 1) as f64;
            var.sqrt()
        } else {
            0.0
        };

        let regime = if current > mean + std {
            "high_correlation".into()
        } else if current < mean - std {
            "low_correlation".into()
        } else {
            "normal".into()
        };

        DynamicCorrelationSeries {
            symbol_a: symbol_a.into(),
            symbol_b: symbol_b.into(),
            window: window as u32,
            series,
            current,
            mean,
            std,
            regime,
        }
    }
}
