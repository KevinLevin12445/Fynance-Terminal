use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::str::FromStr;
use tracing::info;

#[derive(Clone)]
pub struct DatabasePool {
    pool: PgPool,
}

impl DatabasePool {
    pub async fn connect(database_url: &str) -> Result<Self, sqlx::Error> {
        // Force lc_messages=en_US.UTF-8 as a PostgreSQL startup parameter.
        //
        // On Windows the system locale is often Spanish_Colombia.1252 (or
        // similar Windows-1252 encoding).  PostgreSQL sends its error messages
        // in that encoding, including authentication errors.  sqlx expects
        // strict UTF-8 when reading ErrorResponse frames and panics with
        // "non-UTF-8 string" before we ever see the real auth error.
        //
        // Sending lc_messages in the StartupMessage forces the server to reply
        // in UTF-8 from the very first error it emits.
        let opts = PgConnectOptions::from_str(database_url)?
            .options([("lc_messages", "en_US.UTF-8")]);

        let pool = PgPoolOptions::new()
            .max_connections(20)
            .connect_with(opts)
            .await?;

        info!("connected to PostgreSQL");
        Ok(Self { pool })
    }

    pub fn inner(&self) -> &PgPool {
        &self.pool
    }

    /// Live liveness probe — distinct from "was a pool constructed at
    /// startup".  A pool can have been built successfully and later go
    /// dark (container stopped, network blip, host sleep/resume) while
    /// `Option<Arc<DatabasePool>>` would still read as `Some`.  Callers
    /// that report connectivity status (health/preflight endpoints) must
    /// use this rather than presence-of-pool, or "online" status goes
    /// stale the moment Postgres actually drops.
    ///
    /// Bounded to 2s so a dead connection can never make /health hang.
    pub async fn ping(&self) -> bool {
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            sqlx::query("SELECT 1").execute(&self.pool),
        )
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
    }
}
