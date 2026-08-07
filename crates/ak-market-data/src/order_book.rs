use serde::{Deserialize, Serialize};

use crate::mt5_bridge::{DepthOfMarket, DomLevel};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookLevel {
    pub price: f64,
    pub volume: f64,
    pub cumulative_volume: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderBook {
    pub symbol: String,
    pub bids: Vec<BookLevel>,
    pub asks: Vec<BookLevel>,
    pub mid_price: f64,
    pub spread: f64,
    pub imbalance: f64,
    pub timestamp: String,
}

pub struct OrderBookEngine;

impl OrderBookEngine {
    pub fn from_dom(dom: &DepthOfMarket) -> OrderBook {
        let bids = accumulate_levels(&dom.bids, true);
        let asks = accumulate_levels(&dom.asks, false);

        let best_bid = bids.first().map(|l| l.price).unwrap_or(0.0);
        let best_ask = asks.first().map(|l| l.price).unwrap_or(0.0);
        let mid = if best_bid > 0.0 && best_ask > 0.0 {
            (best_bid + best_ask) / 2.0
        } else {
            0.0
        };
        let spread = best_ask - best_bid;

        let bid_vol: f64 = bids.iter().map(|l| l.volume).sum();
        let ask_vol: f64 = asks.iter().map(|l| l.volume).sum();
        let total = bid_vol + ask_vol;
        let imbalance = if total > 0.0 {
            (bid_vol - ask_vol) / total
        } else {
            0.0
        };

        OrderBook {
            symbol: dom.symbol.clone(),
            bids,
            asks,
            mid_price: mid,
            spread,
            imbalance,
            timestamp: dom.timestamp.clone(),
        }
    }
}

fn accumulate_levels(levels: &[DomLevel], descending: bool) -> Vec<BookLevel> {
    let mut sorted: Vec<&DomLevel> = levels.iter().collect();
    sorted.sort_by(|a, b| {
        if descending {
            b.price.partial_cmp(&a.price).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            a.price.partial_cmp(&b.price).unwrap_or(std::cmp::Ordering::Equal)
        }
    });

    let mut cumulative = 0.0;
    sorted
        .into_iter()
        .map(|l| {
            cumulative += l.volume;
            BookLevel {
                price: l.price,
                volume: l.volume,
                cumulative_volume: cumulative,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_order_book_from_dom() {
        let dom = DepthOfMarket {
            symbol: "EURUSD".into(),
            bids: vec![
                DomLevel { price: 1.0850, volume: 10.0 },
                DomLevel { price: 1.0849, volume: 20.0 },
            ],
            asks: vec![
                DomLevel { price: 1.0852, volume: 15.0 },
                DomLevel { price: 1.0853, volume: 25.0 },
            ],
            timestamp: "2026-01-01T00:00:00Z".into(),
        };
        let book = OrderBookEngine::from_dom(&dom);
        assert!(book.mid_price > 0.0);
        assert!(book.spread > 0.0);
        assert_eq!(book.bids.len(), 2);
    }
}
