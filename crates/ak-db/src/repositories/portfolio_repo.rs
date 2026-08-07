use ak_common::order::Position;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PortfolioRepository<'a> {
    #[allow(dead_code)]
    pool: &'a PgPool,
}

impl<'a> PortfolioRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn get_positions(&self, _account_id: Uuid) -> Result<Vec<Position>, sqlx::Error> {
        Ok(vec![])
    }

    pub async fn upsert_position(&self, _position: &Position) -> Result<(), sqlx::Error> {
        Ok(())
    }
}
