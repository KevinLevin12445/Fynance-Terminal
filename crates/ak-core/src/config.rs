use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub database_url: String,
    pub redis_url: Option<String>,
    pub python_analytics_url: String,
    pub mt5_enabled: bool,
    pub mt5_host: String,
    pub mt5_port: u16,
    pub log_level: String,
    pub risk_limits: RiskLimitsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskLimitsConfig {
    pub max_position_size_pct: f64,
    pub max_daily_drawdown_pct: f64,
    pub max_var_pct: f64,
    pub max_leverage: f64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            // DATABASE_URL env var MUST be set in production. The fallback
            // below is for local development only (matches docker-compose.yml).
            database_url: std::env::var("DATABASE_URL").unwrap_or_else(|_| {
                tracing::warn!("DATABASE_URL not set — using local development default (NOT for production)");
                "postgres://ak_terminal:ak_terminal_dev@localhost:5432/ak_terminal".into()
            }),
            redis_url: std::env::var("REDIS_URL").ok(),
            python_analytics_url: std::env::var("PYTHON_ANALYTICS_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8765".into()),
            mt5_enabled: true,
            mt5_host: "127.0.0.1".into(),
            mt5_port: 8228,
            log_level: "info".into(),
            risk_limits: RiskLimitsConfig {
                max_position_size_pct: 5.0,
                max_daily_drawdown_pct: 2.0,
                max_var_pct: 1.0,
                max_leverage: 10.0,
            },
        }
    }
}
