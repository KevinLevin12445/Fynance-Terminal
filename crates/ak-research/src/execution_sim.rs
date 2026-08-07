use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionModel {
    pub spread_bps: f64,
    pub variable_spread: bool,
    pub commission_per_lot: f64,
    pub swap_long_per_day: f64,
    pub swap_short_per_day: f64,
    pub slippage_bps: f64,
    pub partial_fill_pct: f64,
    pub contract_size: f64,
    pub lot_size: f64,
}

impl Default for ExecutionModel {
    fn default() -> Self {
        Self {
            spread_bps: 1.0,
            variable_spread: true,
            commission_per_lot: 7.0,
            swap_long_per_day: 0.0,
            swap_short_per_day: 0.0,
            slippage_bps: 0.5,
            partial_fill_pct: 1.0,
            contract_size: 100_000.0,
            lot_size: 0.01,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulatedFill {
    pub price: f64,
    pub quantity: f64,
    pub spread_cost: f64,
    pub commission: f64,
    pub slippage_cost: f64,
    pub swap_cost: f64,
    pub partial: bool,
}

pub struct ExecutionSimulator;

impl ExecutionSimulator {
    pub fn simulate_entry(
        model: &ExecutionModel,
        side: i8,
        mid_price: f64,
        quantity: f64,
        bar_spread_bps: Option<f64>,
    ) -> SimulatedFill {
        let spread_bps = if model.variable_spread {
            bar_spread_bps.unwrap_or(model.spread_bps)
        } else {
            model.spread_bps
        };
        let half_spread = mid_price * spread_bps / 20_000.0;
        let slip = mid_price * model.slippage_bps / 10_000.0;
        let fill_price = if side > 0 {
            mid_price + half_spread + slip
        } else {
            mid_price - half_spread - slip
        };
        let fill_qty = quantity * model.partial_fill_pct;
        let lots = fill_qty / model.lot_size;
        let spread_cost = half_spread * 2.0 * fill_qty;
        let commission = lots * model.commission_per_lot;
        let slippage_cost = slip * fill_qty;

        SimulatedFill {
            price: fill_price,
            quantity: fill_qty,
            spread_cost,
            commission,
            slippage_cost,
            swap_cost: 0.0,
            partial: model.partial_fill_pct < 1.0,
        }
    }

    pub fn simulate_exit(
        model: &ExecutionModel,
        side: i8,
        mid_price: f64,
        quantity: f64,
        hold_days: f64,
        bar_spread_bps: Option<f64>,
    ) -> SimulatedFill {
        let mut fill = Self::simulate_entry(model, -side, mid_price, quantity, bar_spread_bps);
        let swap_rate = if side > 0 {
            model.swap_long_per_day
        } else {
            model.swap_short_per_day
        };
        fill.swap_cost = swap_rate * hold_days * fill.quantity;
        fill
    }
}
