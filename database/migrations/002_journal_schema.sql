-- AK-TERMINAL Trading Journal Schema
-- Domain: journal — Trade logs, notes, tags, performance attribution

CREATE SCHEMA IF NOT EXISTS journal;

-- ============================================================
-- TRADE JOURNAL ENTRIES
-- ============================================================

CREATE TABLE journal.trades (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    -- Identity
    ticket        BIGINT,                        -- MT5 deal ticket (nullable for manual entries)
    symbol        VARCHAR(32) NOT NULL,
    side          VARCHAR(8)  NOT NULL,          -- 'buy' | 'sell'
    volume        NUMERIC(18, 8) NOT NULL,
    -- Price & P&L
    open_price    NUMERIC(18, 8) NOT NULL,
    close_price   NUMERIC(18, 8),
    open_time     TIMESTAMPTZ NOT NULL,
    close_time    TIMESTAMPTZ,
    profit        NUMERIC(18, 8) NOT NULL DEFAULT 0,
    commission    NUMERIC(18, 8) NOT NULL DEFAULT 0,
    swap          NUMERIC(18, 8) NOT NULL DEFAULT 0,
    -- Context
    strategy      VARCHAR(64),                   -- strategy attribution label
    setup         VARCHAR(128),                  -- trade setup description
    account_id    UUID REFERENCES portfolio.accounts(id),
    -- Journal fields
    notes         TEXT,
    tags          TEXT[]       NOT NULL DEFAULT '{}',
    rating        SMALLINT,                      -- 1-5 trade quality self-rating
    outcome       VARCHAR(16),                   -- 'win' | 'loss' | 'breakeven'
    error_type    VARCHAR(64),                   -- 'early_exit' | 'late_entry' | 'wrong_direction' | 'no_error'
    screenshot_paths TEXT[]   NOT NULL DEFAULT '{}',
    -- Metadata
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_journal_trades_symbol    ON journal.trades(symbol);
CREATE INDEX idx_journal_trades_open_time ON journal.trades(open_time DESC);
CREATE INDEX idx_journal_trades_strategy  ON journal.trades(strategy);
CREATE INDEX idx_journal_trades_outcome   ON journal.trades(outcome);

-- ============================================================
-- TRADE NOTES (free-form journal entries not tied to a trade)
-- ============================================================

CREATE TABLE journal.notes (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    title       VARCHAR(256)  NOT NULL,
    content     TEXT          NOT NULL DEFAULT '',
    tags        TEXT[]        NOT NULL DEFAULT '{}',
    trade_id    UUID          REFERENCES journal.trades(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ   NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ   NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_journal_notes_trade   ON journal.notes(trade_id);
CREATE INDEX idx_journal_notes_created ON journal.notes(created_at DESC);

-- ============================================================
-- MONTHLY PERFORMANCE CACHE
-- (materialized on write, refresh on journal.trade insert)
-- ============================================================

CREATE TABLE journal.monthly_performance (
    id              UUID    PRIMARY KEY DEFAULT gen_random_uuid(),
    year            SMALLINT NOT NULL,
    month           SMALLINT NOT NULL,
    account_id      UUID    REFERENCES portfolio.accounts(id),
    gross_profit    NUMERIC(18, 8) NOT NULL DEFAULT 0,
    gross_loss      NUMERIC(18, 8) NOT NULL DEFAULT 0,
    net_profit      NUMERIC(18, 8) NOT NULL DEFAULT 0,
    commission      NUMERIC(18, 8) NOT NULL DEFAULT 0,
    total_trades    INTEGER NOT NULL DEFAULT 0,
    winning_trades  INTEGER NOT NULL DEFAULT 0,
    losing_trades   INTEGER NOT NULL DEFAULT 0,
    win_rate        NUMERIC(5, 4)  NOT NULL DEFAULT 0,
    profit_factor   NUMERIC(10, 4),
    max_drawdown    NUMERIC(10, 4),
    best_trade      NUMERIC(18, 8),
    worst_trade     NUMERIC(18, 8),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (year, month, account_id)
);

-- ============================================================
-- BEHAVIORAL METRICS
-- (psychology & discipline tracking)
-- ============================================================

CREATE TABLE journal.behavioral_metrics (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    date          DATE NOT NULL UNIQUE,
    discipline_score  SMALLINT,          -- 1-10 self-rating
    emotional_state   VARCHAR(32),       -- 'focused' | 'stressed' | 'fomo' | 'revenge'
    followed_plan     BOOLEAN,
    overtraded        BOOLEAN NOT NULL DEFAULT FALSE,
    notes             TEXT,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_behavioral_date ON journal.behavioral_metrics(date DESC);

-- ============================================================
-- STRATEGY ATTRIBUTION
-- ============================================================

CREATE TABLE journal.strategies (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(128) NOT NULL UNIQUE,
    description TEXT,
    asset_class VARCHAR(32),
    timeframe   VARCHAR(8),
    active      BOOLEAN NOT NULL DEFAULT TRUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Seed common strategies
INSERT INTO journal.strategies (name, description, asset_class, timeframe) VALUES
('Trend Follow',      'Trend-following with momentum filters', 'multi', 'H4'),
('Mean Reversion',    'Z-score based mean reversion', 'forex', 'H1'),
('Breakout',          'Session high/low breakout', 'multi', 'H1'),
('Order Flow',        'Volume delta and footprint analysis', 'multi', 'M15'),
('Scalp',             'Short-term scalp on M1/M5', 'forex', 'M5'),
('Carry Trade',       'Interest rate differential carry', 'forex', 'D1'),
('Volatility Arb',    'Implied vs realized vol arbitrage', 'multi', 'H1');
