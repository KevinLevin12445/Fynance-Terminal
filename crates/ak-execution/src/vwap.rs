use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VwapSlice {
    pub slice_index: u32,
    pub target_quantity: Decimal,
    pub target_time: String,
    pub executed_quantity: Decimal,
    pub vwap_price: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VwapSchedule {
    pub total_quantity: Decimal,
    pub slices: Vec<VwapSlice>,
    pub duration_minutes: u32,
}

pub struct VwapExecutor;

impl VwapExecutor {
    pub fn create_schedule(
        total_quantity: Decimal,
        duration_minutes: u32,
        num_slices: u32,
    ) -> VwapSchedule {
        let slice_qty = total_quantity / Decimal::from(num_slices);
        let interval = duration_minutes / num_slices;

        let slices: Vec<VwapSlice> = (0..num_slices)
            .map(|i| VwapSlice {
                slice_index: i,
                target_quantity: slice_qty,
                target_time: format!("T+{}min", i * interval),
                executed_quantity: dec!(0),
                vwap_price: None,
            })
            .collect();

        VwapSchedule {
            total_quantity,
            slices,
            duration_minutes,
        }
    }

    pub fn compute_vwap(prices: &[Decimal], volumes: &[Decimal]) -> Decimal {
        if prices.is_empty() || volumes.is_empty() {
            return dec!(0);
        }

        let mut pv_sum = dec!(0);
        let mut v_sum = dec!(0);

        for (p, v) in prices.iter().zip(volumes.iter()) {
            pv_sum += *p * *v;
            v_sum += *v;
        }

        if v_sum > dec!(0) {
            pv_sum / v_sum
        } else {
            dec!(0)
        }
    }
}
