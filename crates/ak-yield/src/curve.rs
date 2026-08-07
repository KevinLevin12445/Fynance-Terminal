use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YieldCurvePoint {
    pub tenor_years: f64,
    pub yield_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YieldCurve {
    pub currency: String,
    pub points: Vec<YieldCurvePoint>,
    pub timestamp: String,
}

pub fn bootstrap_curve(tenors: &[f64], yields: &[f64], currency: &str) -> YieldCurve {
    let points: Vec<YieldCurvePoint> = tenors
        .iter()
        .zip(yields.iter())
        .map(|(&t, &y)| YieldCurvePoint {
            tenor_years: t,
            yield_pct: y,
        })
        .collect();

    YieldCurve {
        currency: currency.into(),
        points,
        timestamp: chrono::Utc::now().to_rfc3339(),
    }
}

pub fn interpolate_yield(curve: &YieldCurve, target_tenor: f64) -> f64 {
    let points = &curve.points;
    if points.is_empty() {
        return 0.0;
    }
    if target_tenor <= points[0].tenor_years {
        return points[0].yield_pct;
    }
    if target_tenor >= points.last().unwrap().tenor_years {
        return points.last().unwrap().yield_pct;
    }

    for window in points.windows(2) {
        let a = &window[0];
        let b = &window[1];
        if target_tenor >= a.tenor_years && target_tenor <= b.tenor_years {
            let ratio = (target_tenor - a.tenor_years) / (b.tenor_years - a.tenor_years);
            return a.yield_pct + ratio * (b.yield_pct - a.yield_pct);
        }
    }
    0.0
}
