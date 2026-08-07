use sqlx::PgPool;
use uuid::Uuid;

use ak_common::instrument::Instrument;

pub struct InstrumentRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> InstrumentRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn find_by_symbol(&self, symbol: &str) -> Result<Option<Instrument>, sqlx::Error> {
        let _ = symbol;
        let _ = self.pool;
        Ok(None)
    }

    pub async fn list_active(&self) -> Result<Vec<Instrument>, sqlx::Error> {
        Ok(vec![])
    }

    pub async fn find_by_id(&self, _id: Uuid) -> Result<Option<Instrument>, sqlx::Error> {
        Ok(None)
    }
}
