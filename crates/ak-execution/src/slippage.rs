use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlippageEstimate {
    pub expected_slippage_bps: Decimal,
    pub market_impact_bps: Decimal,
    pub spread_cost_bps: Decimal,
    pub total_cost_bps: Decimal,
}

pub struct SlippageModel {
    pub base_slippage_bps: Decimal,
    pub impact_coefficient: Decimal,
}

impl Default for SlippageModel {
    fn default() -> Self {
        Self {
            base_slippage_bps: dec!(0.5),
            impact_coefficient: dec!(0.1),
        }
    }
}

impl SlippageModel {
    pub fn estimate(
        &self,
        order_quantity: Decimal,
        avg_daily_volume: Decimal,
        spread_bps: Decimal,
    ) -> SlippageEstimate {
        let participation = if avg_daily_volume > dec!(0) {
            order_quantity / avg_daily_volume
        } else {
            dec!(0.01)
        };

        let market_impact = self.impact_coefficient * participation.sqrt().unwrap_or(dec!(0)) * dec!(10000);
        let spread_cost = spread_bps / dec!(2);
        let total = self.base_slippage_bps + market_impact + spread_cost;

        SlippageEstimate {
            expected_slippage_bps: self.base_slippage_bps,
            market_impact_bps: market_impact,
            spread_cost_bps: spread_cost,
            total_cost_bps: total,
        }
    }
}

trait SqrtDecimal {
    fn sqrt(&self) -> Option<Decimal>;
}

impl SqrtDecimal for Decimal {
    fn sqrt(&self) -> Option<Decimal> {
        let f: f64 = self.to_string().parse().ok()?;
        if f < 0.0 {
            return None;
        }
        Decimal::from_f64_retain(f.sqrt())
    }
}
