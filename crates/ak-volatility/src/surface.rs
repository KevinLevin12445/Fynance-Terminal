use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IvSurfacePoint {
    pub strike: f64,
    pub expiry_days: u32,
    pub implied_vol: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IvSurface {
    pub underlying: String,
    pub spot: f64,
    pub points: Vec<IvSurfacePoint>,
    pub model: String,
}

pub fn build_iv_surface(
    underlying: &str,
    spot: f64,
    strikes: &[f64],
    expiries: &[u32],
    ivs: &[Vec<f64>],
) -> IvSurface {
    let mut points = Vec::new();
    for (ei, &expiry) in expiries.iter().enumerate() {
        for (si, &strike) in strikes.iter().enumerate() {
            if let Some(row) = ivs.get(ei) {
                if let Some(&iv) = row.get(si) {
                    points.push(IvSurfacePoint {
                        strike,
                        expiry_days: expiry,
                        implied_vol: iv,
                    });
                }
            }
        }
    }

    IvSurface {
        underlying: underlying.into(),
        spot,
        points,
        model: "market".into(),
    }
}

pub fn black_scholes_iv_approx(
    spot: f64,
    strike: f64,
    time_to_expiry: f64,
    rate: f64,
    market_price: f64,
    is_call: bool,
) -> f64 {
    // Newton-Raphson implied vol solver (simplified)
    let mut sigma = 0.2_f64;
    for _ in 0..50 {
        let d1 = ((spot / strike).ln() + (rate + sigma * sigma / 2.0) * time_to_expiry)
            / (sigma * time_to_expiry.sqrt());
        let d2 = d1 - sigma * time_to_expiry.sqrt();
        let price = if is_call {
            spot * norm_cdf(d1) - strike * (-rate * time_to_expiry).exp() * norm_cdf(d2)
        } else {
            strike * (-rate * time_to_expiry).exp() * norm_cdf(-d2) - spot * norm_cdf(-d1)
        };
        let vega = spot * norm_pdf(d1) * time_to_expiry.sqrt();
        if vega < 1e-10 {
            break;
        }
        sigma -= (price - market_price) / vega;
        sigma = sigma.clamp(0.001, 5.0);
    }
    sigma
}

fn norm_cdf(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

fn norm_pdf(x: f64) -> f64 {
    (-x * x / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt()
}

fn erf(x: f64) -> f64 {
    let a1 = 0.254829592;
    let a2 = -0.284496736;
    let a3 = 1.421413741;
    let a4 = -1.453152027;
    let a5 = 1.061405429;
    let p = 0.3275911;
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + p * x);
    let y = 1.0 - (((((a5 * t + a4) * t) + a3) * t + a2) * t + a1) * t * (-x * x).exp();
    sign * y
}
