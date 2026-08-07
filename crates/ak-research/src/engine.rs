use std::sync::Arc;

use ak_market_data::mt5_bridge::Mt5Bridge;
use reqwest::Client;
use serde_json::Value;

use crate::backtest::BacktestConfig;
use crate::execution_sim::ExecutionModel;
use crate::monte_carlo::{MonteCarloConfig, MonteCarloEngine, MonteCarloMethod};
use crate::param_sensitivity::{
    momentum_signals_parametric, ParamRange, ParamSensitivityConfig, ParamSensitivityEngine,
};
use crate::portfolio_backtest::{MultiAssetBacktestRequest, PortfolioBacktester};
use crate::tick_replay::TickReplayer;
use crate::validation::{StrategyValidator, ValidationTargets};
use crate::walk_forward::{WalkForwardConfig, WalkForwardValidator};

// `python_url` and `client` are reserved for Phase 9+ Python-analytics HTTP integration.
#[allow(dead_code)]
pub struct ResearchEngine {
    python_url: String,
    client: Client,
    mt5_bridge: Option<Arc<Mt5Bridge>>,
}

impl ResearchEngine {
    pub fn new(python_url: &str, mt5_bridge: Option<Arc<Mt5Bridge>>) -> Self {
        Self {
            python_url: python_url.to_string(),
            client: Client::new(),
            mt5_bridge,
        }
    }

    async fn fetch_mt5_ticks(&self, symbol: &str, count: u32) -> Option<Vec<crate::tick_replay::ReplayTick>> {
        let bridge = self.mt5_bridge.as_ref()?;
        let raw = bridge.get_tick_history(symbol, count).await.ok()?;
        Some(TickReplayer::from_mt5_json(&raw))
    }

    async fn fetch_mt5_closes(&self, symbol: &str, timeframe: &str, count: u32) -> Option<Vec<f64>> {
        let bridge = self.mt5_bridge.as_ref()?;
        let bars = bridge.get_bars(symbol, timeframe, count).await.ok()?;
        if bars.is_empty() {
            return None;
        }
        Some(
            bars.iter()
                .map(|b| b.close.to_string().parse::<f64>().unwrap_or(0.0))
                .collect(),
        )
    }

    fn momentum_signals(prices: &[f64], window: usize) -> Vec<i8> {
        prices
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                if i < window {
                    return 0;
                }
                let sma: f64 = prices[i - window..i].iter().sum::<f64>() / window as f64;
                if p > sma {
                    1
                } else if p < sma {
                    -1
                } else {
                    0
                }
            })
            .collect()
    }

    pub async fn run_backtest(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let config: BacktestConfig = serde_json::from_value(body.clone())?;
        let symbol = body
            .get("symbol")
            .and_then(|v| v.as_str())
            .ok_or("symbol required")?;
        let tick_count = body.get("tick_count").and_then(|v| v.as_u64()).unwrap_or(5000) as u32;
        let ticks_per_bar = body.get("ticks_per_bar").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        let risk_pct = body.get("risk_pct").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let execution: ExecutionModel = body
            .get("execution")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();

        if let Some(ticks) = self.fetch_mt5_ticks(symbol, tick_count).await {
            if !ticks.is_empty() {
                let replay = TickReplayer::aggregate_bars(&ticks, ticks_per_bar);
                let window = body.get("lookback").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                let closes: Vec<f64> = replay.bars.iter().map(|b| b.close).collect();
                let signals = Self::momentum_signals(&closes, window);
                let result = TickReplayer::replay_signals(
                    &replay.bars,
                    &signals,
                    config.initial_capital,
                    &execution,
                    risk_pct,
                );
                let returns: Vec<f64> = result
                    .equity_curve
                    .windows(2)
                    .map(|w| (w[1].equity - w[0].equity) / w[0].equity.max(1e-10))
                    .collect();
                let validation = StrategyValidator::monte_carlo_validate(
                    &returns,
                    &ValidationTargets::default(),
                    1000,
                );
                let mut response = serde_json::to_value(&result)?;
                response["validation"] = serde_json::to_value(&validation)?;
                response["data_source"] = serde_json::json!({
                    "provider": "mt5",
                    "mode": "tick_replay",
                    "symbol": symbol,
                    "tick_count": ticks.len(),
                    "bars": replay.bars.len(),
                    "avg_spread_bps": replay.avg_spread_bps,
                });
                return Ok(response);
            }
        }

        let timeframe = body.get("timeframe").and_then(|v| v.as_str()).unwrap_or("H1");
        let count = body.get("count").and_then(|v| v.as_u64()).unwrap_or(500) as u32;
        let prices = self
            .fetch_mt5_closes(symbol, timeframe, count)
            .await
            .ok_or("MT5 data unavailable for backtest")?;
        let window = body.get("lookback").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
        let signals = Self::momentum_signals(&prices, window);
        let result = crate::backtest::BacktestRunner::run_local(&config, &prices, &signals);
        let mut response = serde_json::to_value(&result)?;
        response["data_source"] = serde_json::json!({
            "provider": "mt5",
            "mode": "bar",
            "symbol": symbol,
            "timeframe": timeframe,
        });
        Ok(response)
    }

    pub async fn run_portfolio_backtest(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: MultiAssetBacktestRequest = serde_json::from_value(body.clone())?;
        let tick_count = body.get("tick_count").and_then(|v| v.as_u64()).unwrap_or(3000) as u32;
        let mut tick_data = Vec::new();
        for symbol in &req.symbols {
            if let Some(ticks) = self.fetch_mt5_ticks(symbol, tick_count).await {
                tick_data.push((symbol.clone(), ticks));
            }
        }
        if tick_data.is_empty() {
            return Err("no MT5 tick data for portfolio backtest".into());
        }
        let window = body.get("lookback").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
        let result = PortfolioBacktester::run(&req, &tick_data, |_, bars| {
            let closes: Vec<f64> = bars.iter().map(|b| b.close).collect();
            Self::momentum_signals(&closes, window)
        });
        Ok(serde_json::to_value(&result)?)
    }

    pub async fn run_walk_forward(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let config: WalkForwardConfig = serde_json::from_value(body.clone())?;
        let symbol = body
            .get("symbol")
            .and_then(|v| v.as_str())
            .ok_or("symbol required")?;
        let timeframe = body.get("timeframe").and_then(|v| v.as_str()).unwrap_or("H1");
        let count = body.get("count").and_then(|v| v.as_u64()).unwrap_or(1000) as u32;

        let prices = self
            .fetch_mt5_closes(symbol, timeframe, count)
            .await
            .ok_or("MT5 OHLC data unavailable for walk-forward")?;

        let signals: Vec<i8> = prices
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                if i > 0 && p > prices[i - 1] {
                    1
                } else if i > 0 && p < prices[i - 1] {
                    -1
                } else {
                    0
                }
            })
            .collect();

        let result = WalkForwardValidator::run(&config, &prices, &signals);
        let mut response = serde_json::to_value(&result)?;
        response["data_source"] = serde_json::json!({
            "provider": "mt5",
            "symbol": symbol,
            "timeframe": timeframe,
        });
        Ok(response)
    }

    // ── Monte Carlo ───────────────────────────────────────────────────────────

    pub async fn run_monte_carlo(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let symbol = body.get("symbol").and_then(|v| v.as_str()).unwrap_or("EURUSD");
        let timeframe = body.get("timeframe").and_then(|v| v.as_str()).unwrap_or("H1");
        let count = body.get("count").and_then(|v| v.as_u64()).unwrap_or(500) as u32;
        let n_sim = body.get("n_simulations").and_then(|v| v.as_u64()).unwrap_or(1000) as u32;
        let n_periods = body.get("n_periods").and_then(|v| v.as_u64()).unwrap_or(252) as u32;
        let init_cap = body.get("initial_capital").and_then(|v| v.as_f64()).unwrap_or(100_000.0);
        let method_str = body.get("method").and_then(|v| v.as_str()).unwrap_or("bootstrap");
        let ruin_thresh = body.get("risk_of_ruin_threshold").and_then(|v| v.as_f64()).unwrap_or(0.5);

        // Get historical returns from MT5 prices
        let prices = self
            .fetch_mt5_closes(symbol, timeframe, count)
            .await
            .unwrap_or_else(|| {
                // Fallback synthetic prices
                (0..count).map(|i| 1.1000 + i as f64 * 0.00001).collect()
            });

        let returns: Vec<f64> = prices
            .windows(2)
            .map(|w| (w[1] - w[0]) / w[0].max(1e-10))
            .collect();

        let method = if method_str == "gbm" { MonteCarloMethod::Gbm } else { MonteCarloMethod::Bootstrap };
        let config = MonteCarloConfig {
            method,
            n_simulations: n_sim.min(5000),
            n_periods,
            initial_capital: init_cap,
            risk_of_ruin_threshold: ruin_thresh,
            ..Default::default()
        };

        let result = MonteCarloEngine::run(&config, &returns);
        let mut resp = serde_json::to_value(&result)?;
        resp["data_source"] = serde_json::json!({
            "symbol": symbol,
            "timeframe": timeframe,
            "bars_used": prices.len(),
        });
        Ok(resp)
    }

    // ── Parameter Sensitivity ─────────────────────────────────────────────────

    pub async fn run_param_sensitivity(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let symbol = body.get("symbol").and_then(|v| v.as_str()).unwrap_or("EURUSD");
        let timeframe = body.get("timeframe").and_then(|v| v.as_str()).unwrap_or("H1");
        let count = body.get("count").and_then(|v| v.as_u64()).unwrap_or(500) as u32;
        let target_metric = body
            .get("target_metric")
            .and_then(|v| v.as_str())
            .unwrap_or("sharpe")
            .to_string();
        let init_cap = body.get("initial_capital").and_then(|v| v.as_f64()).unwrap_or(100_000.0);

        let prices = self
            .fetch_mt5_closes(symbol, timeframe, count)
            .await
            .unwrap_or_else(|| (0..count).map(|i| 1.0 + i as f64 * 0.0001).collect());

        // Build param ranges from request or use defaults
        let a_vals: Vec<f64> = body.get("param_a_values")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_else(|| vec![5.0, 10.0, 15.0, 20.0, 30.0, 50.0]);
        let b_vals: Option<Vec<f64>> = body.get("param_b_values")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let a_name = body.get("param_a_name").and_then(|v| v.as_str()).unwrap_or("fast_window").to_string();
        let b_name = body.get("param_b_name").and_then(|v| v.as_str()).unwrap_or("slow_window").to_string();

        let base_cfg = BacktestConfig {
            strategy_id: uuid::Uuid::new_v4(),
            symbol: symbol.into(),
            start_date: "2020-01-01".into(),
            end_date: "2025-12-31".into(),
            initial_capital: init_cap,
            parameters: serde_json::json!({}),
        };

        let cfg = ParamSensitivityConfig {
            base_config: base_cfg,
            param_a: ParamRange { name: a_name, values: a_vals },
            param_b: b_vals.map(|v| ParamRange { name: b_name, values: v }),
            target_metric,
        };

        let result = ParamSensitivityEngine::run(&cfg, &prices, &momentum_signals_parametric);
        Ok(serde_json::to_value(&result)?)
    }
}
