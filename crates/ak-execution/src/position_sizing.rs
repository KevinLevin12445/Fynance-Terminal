use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionSizeResult {
    pub quantity: Decimal,
    pub risk_amount: Decimal,
    pub risk_pct: Decimal,
    pub method: String,
}

pub struct PositionSizer;

impl PositionSizer {
    /// Fixed fractional position sizing based on risk per trade.
    pub fn fixed_fractional(
        account_equity: Decimal,
        risk_pct: Decimal,
        entry_price: Decimal,
        stop_loss_price: Decimal,
    ) -> PositionSizeResult {
        let risk_amount = account_equity * risk_pct / dec!(100);
        let risk_per_unit = (entry_price - stop_loss_price).abs();

        let quantity = if risk_per_unit > dec!(0) {
            risk_amount / risk_per_unit
        } else {
            dec!(0)
        };

        PositionSizeResult {
            quantity,
            risk_amount,
            risk_pct,
            method: "fixed_fractional".into(),
        }
    }

    /// Kelly criterion position sizing (fractional Kelly recommended).
    pub fn kelly(
        account_equity: Decimal,
        win_rate: f64,
        avg_win: f64,
        avg_loss: f64,
        kelly_fraction: f64,
        entry_price: Decimal,
    ) -> PositionSizeResult {
        let b = if avg_loss > 0.0 { avg_win / avg_loss } else { 1.0 };
        let p = win_rate;
        let q = 1.0 - p;
        let kelly = (b * p - q) / b;
        let adjusted = (kelly * kelly_fraction).clamp(0.0, 0.25);

        let risk_pct = Decimal::from_f64_retain(adjusted * 100.0).unwrap_or(dec!(1));
        let risk_amount = account_equity * risk_pct / dec!(100);
        let quantity = if entry_price > dec!(0) {
            risk_amount / entry_price
        } else {
            dec!(0)
        };

        PositionSizeResult {
            quantity,
            risk_amount,
            risk_pct,
            method: "kelly".into(),
        }
    }
}
