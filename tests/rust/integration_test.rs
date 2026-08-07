//! Integration tests for AK-TERMINAL workspace crates.

#[test]
fn correlation_matrix_symmetric() {
    let symbols = vec!["A".into(), "B".into(), "C".into()];
    let returns = vec![
        vec![0.01, -0.02, 0.015, 0.005],
        vec![0.008, -0.015, 0.012, 0.003],
        vec![0.005, -0.01, 0.008, 0.002],
    ];
    let matrix = ak_intelligence::compute_correlation_matrix(&symbols, &returns, "pearson", 4);
    assert_eq!(matrix.matrix.len(), 3);
    assert!((matrix.matrix[0][1] - matrix.matrix[1][0]).abs() < 1e-10);
}

#[test]
fn efficient_frontier_has_points() {
    let frontier = ak_optimization::compute_efficient_frontier(&ak_optimization::FrontierParams {
        asset_a: "EQ".into(),
        asset_b: "FI".into(),
        return_a: 0.10,
        return_b: 0.05,
        vol_a: 0.18,
        vol_b: 0.08,
        correlation: 0.2,
        risk_free: 0.02,
        steps: 10,
    });
    assert!(!frontier.points.is_empty());
}

#[test]
fn monte_carlo_risk_simulation() {
    let result = ak_risk::simulate_portfolio_paths(0.0005, 0.01, 100_000.0, 21, 500, false);
    assert_eq!(result.simulations, 500);
    assert!(result.percentile_50 > 0.0);
}

#[test]
fn smart_router_selects_venue() {
    use ak_market_data::routing::{SmartRouter, VenueQuote};
    let quotes = vec![VenueQuote {
        venue: "MT5".into(),
        symbol: "EURUSD".into(),
        bid: 1.0850,
        ask: 1.0852,
        latency_ms: 5.0,
        fee_bps: 0.5,
    }];
    let decision = SmartRouter::route_buy(&quotes).unwrap();
    assert_eq!(decision.selected_venue, "MT5");
}
