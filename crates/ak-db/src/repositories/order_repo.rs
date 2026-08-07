use ak_common::order::Order;
use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

pub struct OrderRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> OrderRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn insert(&self, order: &Order) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO execution.orders
                (id, account_id, instrument_id, symbol, side, order_type, quantity,
                 filled_quantity, limit_price, stop_price, status, algo, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
            ON CONFLICT (id) DO UPDATE SET
                filled_quantity = EXCLUDED.filled_quantity,
                status = EXCLUDED.status,
                updated_at = EXCLUDED.updated_at
            "#,
        )
        .bind(order.id)
        .bind(order.account_id)
        .bind(order.instrument_id)
        .bind(&order.symbol)
        .bind(format!("{:?}", order.side).to_lowercase())
        .bind(format!("{:?}", order.order_type).to_lowercase())
        .bind(order.quantity)
        .bind(order.filled_quantity)
        .bind(order.limit_price)
        .bind(order.stop_price)
        .bind(format!("{:?}", order.status).to_lowercase())
        .bind(order.algo.as_ref().map(|a| format!("{a:?}")))
        .bind(order.created_at)
        .bind(order.updated_at)
        .execute(self.pool)
        .await?;
        Ok(())
    }

    pub async fn find_by_id(&self, id: Uuid) -> Result<Option<Order>, sqlx::Error> {
        let row = sqlx::query_as::<_, OrderRow>(
            "SELECT * FROM execution.orders WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(self.pool)
        .await?;

        Ok(row.map(|r| r.into_order()))
    }

    pub async fn list_by_account(&self, account_id: Uuid) -> Result<Vec<Order>, sqlx::Error> {
        let rows = sqlx::query_as::<_, OrderRow>(
            "SELECT * FROM execution.orders WHERE account_id = $1 ORDER BY created_at DESC LIMIT 100",
        )
        .bind(account_id)
        .fetch_all(self.pool)
        .await?;

        Ok(rows.into_iter().map(|r| r.into_order()).collect())
    }
}

#[derive(sqlx::FromRow)]
struct OrderRow {
    id: Uuid,
    account_id: Uuid,
    instrument_id: Uuid,
    symbol: String,
    side: String,
    order_type: String,
    quantity: Decimal,
    filled_quantity: Decimal,
    limit_price: Option<Decimal>,
    stop_price: Option<Decimal>,
    status: String,
    algo: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl OrderRow {
    fn into_order(self) -> Order {
        use ak_common::order::{ExecutionAlgo, OrderSide, OrderStatus, OrderType};
        Order {
            id: self.id,
            account_id: self.account_id,
            instrument_id: self.instrument_id,
            symbol: self.symbol,
            side: if self.side == "buy" { OrderSide::Buy } else { OrderSide::Sell },
            order_type: match self.order_type.as_str() {
                "limit" => OrderType::Limit,
                "stop" => OrderType::Stop,
                _ => OrderType::Market,
            },
            quantity: self.quantity,
            filled_quantity: self.filled_quantity,
            limit_price: self.limit_price,
            stop_price: self.stop_price,
            status: match self.status.as_str() {
                "filled" => OrderStatus::Filled,
                "cancelled" => OrderStatus::Cancelled,
                "partial" => OrderStatus::PartiallyFilled,
                _ => OrderStatus::Submitted,
            },
            algo: self.algo.as_deref().map(|a| match a {
                "Vwap" => ExecutionAlgo::Vwap,
                "Twap" => ExecutionAlgo::Twap,
                _ => ExecutionAlgo::Market,
            }),
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}
