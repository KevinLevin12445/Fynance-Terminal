use serde::{Deserialize, Serialize};

use ak_common::asset::AssetClass;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueQuote {
    pub venue: String,
    pub symbol: String,
    pub bid: f64,
    pub ask: f64,
    pub latency_ms: f64,
    pub fee_bps: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub symbol: String,
    pub side: String,
    pub selected_venue: String,
    pub effective_price: f64,
    pub expected_cost_bps: f64,
    pub reason: String,
}

pub struct SmartRouter;

impl SmartRouter {
    pub fn route_buy(quotes: &[VenueQuote]) -> Option<RoutingDecision> {
        Self::route(quotes, "buy")
    }

    pub fn route_sell(quotes: &[VenueQuote]) -> Option<RoutingDecision> {
        Self::route(quotes, "sell")
    }

    fn route(quotes: &[VenueQuote], side: &str) -> Option<RoutingDecision> {
        if quotes.is_empty() {
            return None;
        }

        let best = quotes
            .iter()
            .map(|q| {
                let effective = if side == "buy" {
                    q.ask * (1.0 + q.fee_bps / 10_000.0) + q.latency_ms * 0.00001
                } else {
                    q.bid * (1.0 - q.fee_bps / 10_000.0) - q.latency_ms * 0.00001
                };
                (q, effective)
            })
            .min_by(|(_, a), (_, b)| {
                if side == "buy" {
                    a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
                } else {
                    b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal)
                }
            })?;

        let (quote, effective_price) = best;
        let cost_bps = quote.fee_bps + quote.latency_ms * 0.01;

        Some(RoutingDecision {
            symbol: quote.symbol.clone(),
            side: side.into(),
            selected_venue: quote.venue.clone(),
            effective_price,
            expected_cost_bps: cost_bps,
            reason: format!(
                "best {} via {} (fee {:.1}bps, latency {:.0}ms)",
                side, quote.venue, quote.fee_bps, quote.latency_ms
            ),
        })
    }

    pub fn venues_for_asset(asset_class: AssetClass) -> Vec<&'static str> {
        match asset_class {
            AssetClass::Forex | AssetClass::Cfd => vec!["MT5", "LMAX", "CURRENEX"],
            AssetClass::Equity => vec!["NYSE", "NASDAQ", "BATS"],
            AssetClass::Future => vec!["CME", "ICE", "EUREX"],
            AssetClass::Crypto => vec!["BINANCE", "COINBASE", "KRAKEN"],
            AssetClass::Commodity => vec!["MT5", "CME", "ICE"],
            AssetClass::Index => vec!["MT5", "CME"],
            AssetClass::Bond => vec!["BLOOMBERG", "TRADWEB"],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_to_cheapest_venue() {
        let quotes = vec![
            VenueQuote {
                venue: "MT5".into(),
                symbol: "EURUSD".into(),
                bid: 1.0850,
                ask: 1.0853,
                latency_ms: 5.0,
                fee_bps: 0.5,
            },
            VenueQuote {
                venue: "LMAX".into(),
                symbol: "EURUSD".into(),
                bid: 1.0850,
                ask: 1.0851,
                latency_ms: 10.0,
                fee_bps: 0.3,
            },
        ];
        let decision = SmartRouter::route_buy(&quotes).unwrap();
        assert_eq!(decision.selected_venue, "LMAX");
    }
}
