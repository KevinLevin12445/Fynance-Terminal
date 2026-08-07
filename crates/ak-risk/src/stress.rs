use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressScenario {
    pub name: String,
    pub shocks: Vec<AssetShock>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetShock {
    pub symbol: String,
    pub shock_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressResult {
    pub scenario: String,
    pub portfolio_pnl: f64,
    pub position_impacts: Vec<PositionImpact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionImpact {
    pub symbol: String,
    pub quantity: f64,
    pub shock_pct: f64,
    pub pnl_impact: f64,
}

pub fn run_stress_test(
    positions: &[(String, f64, f64)],
    scenario: &StressScenario,
) -> StressResult {
    let shock_map: std::collections::HashMap<&str, f64> = scenario
        .shocks
        .iter()
        .map(|s| (s.symbol.as_str(), s.shock_pct))
        .collect();

    let mut total_pnl = 0.0_f64;
    let mut impacts = Vec::new();

    for (symbol, quantity, price) in positions {
        let shock = shock_map.get(symbol.as_str()).copied().unwrap_or(0.0);
        let pnl = quantity * price * shock;
        total_pnl += pnl;
        impacts.push(PositionImpact {
            symbol: symbol.clone(),
            quantity: *quantity,
            shock_pct: shock,
            pnl_impact: pnl,
        });
    }

    StressResult {
        scenario: scenario.name.clone(),
        portfolio_pnl: total_pnl,
        position_impacts: impacts,
    }
}
