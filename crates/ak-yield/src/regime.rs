use serde::{Deserialize, Serialize};

use crate::curve::YieldCurve;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YieldRegime {
    Normal,
    Inverted,
    Steepening,
    Flattening,
    BullSteepener,
    BearFlattener,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeDetection {
    pub regime: YieldRegime,
    pub slope_2s10s: f64,
    pub curvature: f64,
    pub confidence: f64,
}

pub fn detect_regime(current: &YieldCurve, previous: Option<&YieldCurve>) -> RegimeDetection {
    let y2 = current.points.first().map(|p| p.yield_pct).unwrap_or(0.0);
    let y10 = current.points.last().map(|p| p.yield_pct).unwrap_or(0.0);
    let slope = y10 - y2;

    let y5 = if current.points.len() >= 3 {
        current.points[current.points.len() / 2].yield_pct
    } else {
        (y2 + y10) / 2.0
    };
    let curvature = 2.0 * y5 - y2 - y10;

    let regime = if slope < 0.0 {
        YieldRegime::Inverted
    } else if let Some(prev) = previous {
        let prev_slope = prev.points.last().map(|p| p.yield_pct).unwrap_or(0.0)
            - prev.points.first().map(|p| p.yield_pct).unwrap_or(0.0);
        if slope > prev_slope + 0.1 {
            YieldRegime::Steepening
        } else if slope < prev_slope - 0.1 {
            YieldRegime::Flattening
        } else {
            YieldRegime::Normal
        }
    } else {
        YieldRegime::Normal
    };

    RegimeDetection {
        regime,
        slope_2s10s: slope,
        curvature,
        confidence: 0.85,
    }
}
