-- AK-TERMINAL Initial Schema
-- Domains: market, portfolio, execution, risk, research, analytics, system

CREATE EXTENSION IF NOT EXISTS "uuid-ossp";
CREATE EXTENSION IF NOT EXISTS "pgcrypto";

-- ============================================================
-- MARKET
-- ============================================================

CREATE SCHEMA IF NOT EXISTS market;

CREATE TABLE market.instruments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    symbol VARCHAR(32) NOT NULL UNIQUE,
    name VARCHAR(128) NOT NULL,
    asset_class VARCHAR(32) NOT NULL,
    base_currency VARCHAR(8) NOT NULL,
    quote_currency VARCHAR(8) NOT NULL,
    tick_size NUMERIC(18, 8) NOT NULL,
    lot_size NUMERIC(18, 8) NOT NULL,
    contract_size NUMERIC(18, 8) NOT NULL DEFAULT 1,
    exchange VARCHAR(64),
    mt5_symbol VARCHAR(64),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE market.bars (
    id BIGSERIAL PRIMARY KEY,
    instrument_id UUID NOT NULL REFERENCES market.instruments(id),
    symbol VARCHAR(32) NOT NULL,
    timeframe VARCHAR(8) NOT NULL,
    open NUMERIC(18, 8) NOT NULL,
    high NUMERIC(18, 8) NOT NULL,
    low NUMERIC(18, 8) NOT NULL,
    close NUMERIC(18, 8) NOT NULL,
    volume NUMERIC(18, 8) NOT NULL DEFAULT 0,
    timestamp TIMESTAMPTZ NOT NULL,
    UNIQUE (instrument_id, timeframe, timestamp)
);

CREATE INDEX idx_bars_instrument_time ON market.bars(instrument_id, timeframe, timestamp DESC);

CREATE TABLE market.ticks (
    id BIGSERIAL PRIMARY KEY,
    instrument_id UUID NOT NULL REFERENCES market.instruments(id),
    symbol VARCHAR(32) NOT NULL,
    bid NUMERIC(18, 8) NOT NULL,
    ask NUMERIC(18, 8) NOT NULL,
    last NUMERIC(18, 8),
    volume NUMERIC(18, 8),
    timestamp TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_ticks_instrument_time ON market.ticks(instrument_id, timestamp DESC);

-- ============================================================
-- PORTFOLIO
-- ============================================================

CREATE SCHEMA IF NOT EXISTS portfolio;

CREATE TABLE portfolio.accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(128) NOT NULL,
    currency VARCHAR(8) NOT NULL DEFAULT 'USD',
    equity NUMERIC(18, 8) NOT NULL DEFAULT 0,
    balance NUMERIC(18, 8) NOT NULL DEFAULT 0,
    margin_used NUMERIC(18, 8) NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE portfolio.positions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES portfolio.accounts(id),
    instrument_id UUID NOT NULL REFERENCES market.instruments(id),
    symbol VARCHAR(32) NOT NULL,
    quantity NUMERIC(18, 8) NOT NULL,
    avg_entry_price NUMERIC(18, 8) NOT NULL,
    unrealized_pnl NUMERIC(18, 8) NOT NULL DEFAULT 0,
    realized_pnl NUMERIC(18, 8) NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (account_id, instrument_id)
);

CREATE TABLE portfolio.pnl_snapshots (
    id BIGSERIAL PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES portfolio.accounts(id),
    equity NUMERIC(18, 8) NOT NULL,
    daily_pnl NUMERIC(18, 8) NOT NULL,
    cumulative_pnl NUMERIC(18, 8) NOT NULL,
    timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================
-- EXECUTION
-- ============================================================

CREATE SCHEMA IF NOT EXISTS execution;

CREATE TABLE execution.orders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES portfolio.accounts(id),
    instrument_id UUID NOT NULL REFERENCES market.instruments(id),
    symbol VARCHAR(32) NOT NULL,
    side VARCHAR(8) NOT NULL,
    order_type VARCHAR(16) NOT NULL,
    quantity NUMERIC(18, 8) NOT NULL,
    filled_quantity NUMERIC(18, 8) NOT NULL DEFAULT 0,
    limit_price NUMERIC(18, 8),
    stop_price NUMERIC(18, 8),
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    algo VARCHAR(16),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE execution.fills (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES execution.orders(id),
    instrument_id UUID NOT NULL REFERENCES market.instruments(id),
    symbol VARCHAR(32) NOT NULL,
    side VARCHAR(8) NOT NULL,
    quantity NUMERIC(18, 8) NOT NULL,
    price NUMERIC(18, 8) NOT NULL,
    slippage_bps NUMERIC(10, 4) NOT NULL DEFAULT 0,
    commission NUMERIC(18, 8) NOT NULL DEFAULT 0,
    timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================
-- RISK
-- ============================================================

CREATE SCHEMA IF NOT EXISTS risk;

CREATE TABLE risk.var_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES portfolio.accounts(id),
    method VARCHAR(32) NOT NULL,
    confidence NUMERIC(5, 4) NOT NULL,
    horizon_days INTEGER NOT NULL,
    var_value NUMERIC(18, 8) NOT NULL,
    cvar_value NUMERIC(18, 8),
    parameters JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE risk.stress_scenarios (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(128) NOT NULL,
    description TEXT,
    shocks JSONB NOT NULL,
    result_pnl NUMERIC(18, 8),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE risk.limits (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES portfolio.accounts(id),
    limit_type VARCHAR(32) NOT NULL,
    threshold NUMERIC(18, 8) NOT NULL,
    current_value NUMERIC(18, 8) NOT NULL DEFAULT 0,
    breached BOOLEAN NOT NULL DEFAULT FALSE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================
-- RESEARCH
-- ============================================================

CREATE SCHEMA IF NOT EXISTS research;

CREATE TABLE research.strategies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(128) NOT NULL,
    description TEXT,
    asset_classes TEXT[] NOT NULL,
    parameters JSONB NOT NULL DEFAULT '{}',
    version INTEGER NOT NULL DEFAULT 1,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE research.backtest_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    strategy_id UUID NOT NULL REFERENCES research.strategies(id),
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    initial_capital NUMERIC(18, 8) NOT NULL,
    metrics JSONB NOT NULL DEFAULT '{}',
    equity_curve JSONB NOT NULL DEFAULT '[]',
    trades JSONB NOT NULL DEFAULT '[]',
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ
);

CREATE TABLE research.walk_forward_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    strategy_id UUID NOT NULL REFERENCES research.strategies(id),
    in_sample_days INTEGER NOT NULL,
    out_sample_days INTEGER NOT NULL,
    folds INTEGER NOT NULL,
    results JSONB NOT NULL DEFAULT '[]',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================
-- ANALYTICS
-- ============================================================

CREATE SCHEMA IF NOT EXISTS analytics;

CREATE TABLE analytics.correlation_matrices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    symbols TEXT[] NOT NULL,
    matrix JSONB NOT NULL,
    window_days INTEGER NOT NULL,
    method VARCHAR(32) NOT NULL DEFAULT 'pearson',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE analytics.volatility_surfaces (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    underlying VARCHAR(32) NOT NULL,
    surface_data JSONB NOT NULL,
    model VARCHAR(32) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE analytics.yield_curves (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    currency VARCHAR(8) NOT NULL,
    tenors NUMERIC[] NOT NULL,
    yields NUMERIC[] NOT NULL,
    regime VARCHAR(32),
    anomalies JSONB NOT NULL DEFAULT '[]',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE analytics.optimization_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    strategy_id UUID REFERENCES research.strategies(id),
    method VARCHAR(32) NOT NULL,
    parameter_space JSONB NOT NULL,
    results JSONB NOT NULL DEFAULT '[]',
    best_params JSONB,
    heatmap JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================
-- SYSTEM
-- ============================================================

CREATE SCHEMA IF NOT EXISTS system;

CREATE TABLE system.users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username VARCHAR(64) NOT NULL UNIQUE,
    display_name VARCHAR(128) NOT NULL,
    role VARCHAR(32) NOT NULL DEFAULT 'trader',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE system.audit_log (
    id BIGSERIAL PRIMARY KEY,
    user_id UUID REFERENCES system.users(id),
    action VARCHAR(64) NOT NULL,
    entity_type VARCHAR(64) NOT NULL,
    entity_id UUID,
    details JSONB NOT NULL DEFAULT '{}',
    timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE system.config (
    key VARCHAR(128) PRIMARY KEY,
    value JSONB NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Seed default instruments
INSERT INTO market.instruments (symbol, name, asset_class, base_currency, quote_currency, tick_size, lot_size, contract_size, mt5_symbol) VALUES
('EURUSD', 'Euro / US Dollar', 'forex', 'EUR', 'USD', 0.00001, 0.01, 100000, 'EURUSD'),
('GBPUSD', 'British Pound / US Dollar', 'forex', 'GBP', 'USD', 0.00001, 0.01, 100000, 'GBPUSD'),
('USDJPY', 'US Dollar / Japanese Yen', 'forex', 'USD', 'JPY', 0.001, 0.01, 100000, 'USDJPY'),
('XAUUSD', 'Gold / US Dollar', 'commodity', 'XAU', 'USD', 0.01, 0.01, 100, 'XAUUSD'),
('US500', 'S&P 500 Index', 'index', 'USD', 'USD', 0.01, 0.1, 1, 'US500'),
('USOIL', 'WTI Crude Oil', 'commodity', 'USD', 'USD', 0.01, 0.01, 1000, 'USOIL'),
('BTCUSD', 'Bitcoin / US Dollar', 'crypto', 'BTC', 'USD', 0.01, 0.01, 1, 'BTCUSD'),
('ETHUSD', 'Ethereum / US Dollar', 'crypto', 'ETH', 'USD', 0.01, 0.01, 1, 'ETHUSD'),
('LTCUSD', 'Litecoin / US Dollar', 'crypto', 'LTC', 'USD', 0.01, 0.01, 1, 'LTCUSD'),
('BCHUSD', 'Bitcoin Cash / US Dollar', 'crypto', 'BCH', 'USD', 0.01, 0.01, 1, 'BCHUSD'),
('BNBUSD', 'Binance Coin / US Dollar', 'crypto', 'BNB', 'USD', 0.01, 0.01, 1, 'BNBUSD'),
('SOLUSD', 'Solana / US Dollar', 'crypto', 'SOL', 'USD', 0.001, 0.01, 1, 'SOLUSD'),
('DOTUSD', 'Polkadot / US Dollar', 'crypto', 'DOT', 'USD', 0.001, 0.01, 1, 'DOTUSD'),
('ADAUSD', 'Cardano / US Dollar', 'crypto', 'ADA', 'USD', 0.0001, 0.01, 1, 'ADAUSD'),
('XRPUSD', 'Ripple / US Dollar', 'crypto', 'XRP', 'USD', 0.0001, 0.01, 1, 'XRPUSD'),
('DOGEUSD', 'Dogecoin / US Dollar', 'crypto', 'DOGE', 'USD', 0.00001, 0.01, 1, 'DOGEUSD');

INSERT INTO portfolio.accounts (name, currency, equity, balance) VALUES
('Primary Trading Account', 'USD', 1000000, 1000000);
