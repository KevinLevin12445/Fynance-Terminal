use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrontierPoint {
    pub weight_a: f64,
    pub weight_b: f64,
    pub expected_return: f64,
    pub volatility: f64,
    pub sharpe: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EfficientFrontier {
    pub asset_a: String,
    pub asset_b: String,
    pub points: Vec<FrontierPoint>,
    pub min_variance_portfolio: FrontierPoint,
    pub max_sharpe_portfolio: FrontierPoint,
}

#[derive(Debug, Clone)]
pub struct FrontierParams {
    pub asset_a: String,
    pub asset_b: String,
    pub return_a: f64,
    pub return_b: f64,
    pub vol_a: f64,
    pub vol_b: f64,
    pub correlation: f64,
    pub risk_free: f64,
    pub steps: usize,
}

pub fn compute_efficient_frontier(params: &FrontierParams) -> EfficientFrontier {
    let asset_a = &params.asset_a;
    let asset_b = &params.asset_b;
    let return_a = params.return_a;
    let return_b = params.return_b;
    let vol_a = params.vol_a;
    let vol_b = params.vol_b;
    let correlation = params.correlation;
    let risk_free = params.risk_free;
    let steps = params.steps;
    let mut points = Vec::with_capacity(steps);

    for i in 0..=steps {
        let w_a = i as f64 / steps as f64;
        let w_b = 1.0 - w_a;
        let expected_return = w_a * return_a + w_b * return_b;
        let variance = w_a * w_a * vol_a * vol_a
            + w_b * w_b * vol_b * vol_b
            + 2.0 * w_a * w_b * vol_a * vol_b * correlation;
        let volatility = variance.sqrt();
        let sharpe = if volatility > 0.0 {
            (expected_return - risk_free) / volatility
        } else {
            0.0
        };

        points.push(FrontierPoint {
            weight_a: w_a,
            weight_b: w_b,
            expected_return,
            volatility,
            sharpe,
        });
    }

    let min_variance = points
        .iter()
        .min_by(|a, b| a.volatility.total_cmp(&b.volatility))
        .cloned()
        .unwrap_or(FrontierPoint {
            weight_a: 0.5,
            weight_b: 0.5,
            expected_return: 0.0,
            volatility: 0.0,
            sharpe: 0.0,
        });

    let max_sharpe = points
        .iter()
        .max_by(|a, b| a.sharpe.total_cmp(&b.sharpe))
        .cloned()
        .unwrap_or(min_variance.clone());

    EfficientFrontier {
        asset_a: asset_a.into(),
        asset_b: asset_b.into(),
        points,
        min_variance_portfolio: min_variance,
        max_sharpe_portfolio: max_sharpe,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_frontier_points() {
        let frontier = compute_efficient_frontier(&FrontierParams {
            asset_a: "A".into(),
            asset_b: "B".into(),
            return_a: 0.10,
            return_b: 0.08,
            vol_a: 0.20,
            vol_b: 0.15,
            correlation: 0.3,
            risk_free: 0.02,
            steps: 20,
        });
        assert_eq!(frontier.points.len(), 21);
        assert!(frontier.max_sharpe_portfolio.sharpe >= 0.0);
    }
}
