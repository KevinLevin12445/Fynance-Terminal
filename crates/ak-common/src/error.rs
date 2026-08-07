use thiserror::Error;

#[derive(Debug, Error)]
pub enum AkError {
    #[error("database error: {0}")]
    Database(String),

    #[error("market data error: {0}")]
    MarketData(String),

    #[error("execution error: {0}")]
    Execution(String),

    #[error("risk limit breached: {0}")]
    RiskLimit(String),

    #[error("validation failed: {0}")]
    Validation(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("internal error: {0}")]
    Internal(String),
}

pub type AkResult<T> = Result<T, AkError>;
