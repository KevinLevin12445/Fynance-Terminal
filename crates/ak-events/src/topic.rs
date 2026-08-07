use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventTopic {
    MarketTick,
    MarketBar,
    OrderNew,
    OrderFill,
    PortfolioUpdate,
    RiskAlert,
    StrategySignal,
    BacktestComplete,
    AnalyticsResult,
    YieldUpdate,
    VolatilityUpdate,
    SystemHealth,
}

impl EventTopic {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventTopic::MarketTick => "market.tick",
            EventTopic::MarketBar => "market.bar",
            EventTopic::OrderNew => "order.new",
            EventTopic::OrderFill => "order.fill",
            EventTopic::PortfolioUpdate => "portfolio.update",
            EventTopic::RiskAlert => "risk.alert",
            EventTopic::StrategySignal => "strategy.signal",
            EventTopic::BacktestComplete => "backtest.complete",
            EventTopic::AnalyticsResult => "analytics.result",
            EventTopic::YieldUpdate => "yield.update",
            EventTopic::VolatilityUpdate => "volatility.update",
            EventTopic::SystemHealth => "system.health",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "market.tick" => Some(EventTopic::MarketTick),
            "market.bar" => Some(EventTopic::MarketBar),
            "order.new" => Some(EventTopic::OrderNew),
            "order.fill" => Some(EventTopic::OrderFill),
            "portfolio.update" => Some(EventTopic::PortfolioUpdate),
            "risk.alert" => Some(EventTopic::RiskAlert),
            "strategy.signal" => Some(EventTopic::StrategySignal),
            "backtest.complete" => Some(EventTopic::BacktestComplete),
            "analytics.result" => Some(EventTopic::AnalyticsResult),
            "yield.update" => Some(EventTopic::YieldUpdate),
            "volatility.update" => Some(EventTopic::VolatilityUpdate),
            "system.health" => Some(EventTopic::SystemHealth),
            _ => None,
        }
    }
}
