use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwapSlice {
    pub slice_index: u32,
    pub quantity: Decimal,
    pub execute_at_offset_secs: u64,
    pub executed: bool,
    pub fill_price: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwapSchedule {
    pub total_quantity: Decimal,
    pub slices: Vec<TwapSlice>,
    pub interval_secs: u64,
}

pub struct TwapExecutor;

impl TwapExecutor {
    pub fn create_schedule(
        total_quantity: Decimal,
        duration_secs: u64,
        num_slices: u32,
    ) -> TwapSchedule {
        let slice_qty = total_quantity / Decimal::from(num_slices);
        let interval = duration_secs / num_slices as u64;

        let slices: Vec<TwapSlice> = (0..num_slices)
            .map(|i| TwapSlice {
                slice_index: i,
                quantity: slice_qty,
                execute_at_offset_secs: i as u64 * interval,
                executed: false,
                fill_price: None,
            })
            .collect();

        TwapSchedule {
            total_quantity,
            slices,
            interval_secs: interval,
        }
    }
}
