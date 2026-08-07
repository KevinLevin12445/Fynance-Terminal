# AK-TERMINAL Architecture

## System Overview

```
┌─────────────────────────────────────────────────────────────────────────┐
│                        AK-TERMINAL Desktop (Tauri v2)                   │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌─────────────┐ │
│  │ React UI     │  │ TradingView  │  │ Plotly/3D    │  │ Command Bar │ │
│  │ Bloomberg UX │  │ Charts       │  │ Visuals      │  │ (GO)        │ │
│  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘  └──────┬──────┘ │
│         └─────────────────┴─────────────────┴─────────────────┘         │
│                                    │ IPC (Tauri Commands + Events)      │
└────────────────────────────────────┼────────────────────────────────────┘
                                     ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                         Rust Application Core (ak-core)                 │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐  ┌────────────────┐ │
│  │ Event Bus   │  │ API Gateway │  │ Scheduler   │  │ Strategy Engine│ │
│  │ (ak-events) │  │             │  │             │  │ (ak-strategy)  │ │
│  └──────┬──────┘  └──────┬──────┘  └──────┬──────┘  └───────┬────────┘ │
└─────────┼────────────────┼────────────────┼─────────────────┼──────────┘
          │                │                │                 │
    ┌─────┴─────┐    ┌─────┴─────┐    ┌─────┴─────┐   ┌─────┴─────┐
    ▼           ▼    ▼           ▼    ▼           ▼   ▼           ▼
┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐
│Portfolio│ │ Risk  │ │Execute │ │Research│ │ Intel  │ │ Vol    │ │ Yield  │
│ak-port  │ │ak-risk│ │ak-exec │ │ak-res  │ │ak-intel│ │ak-vol  │ │ak-yield│
└────┬───┘ └───┬────┘ └───┬────┘ └───┬────┘ └───┬────┘ └───┬────┘ └───┬────┘
     │         │          │          │          │          │          │
     └─────────┴──────────┴──────────┴──────────┴──────────┴──────────┘
                                    │
                    ┌───────────────┼───────────────┐
                    ▼               ▼               ▼
            ┌──────────────┐ ┌──────────────┐ ┌──────────────┐
            │ PostgreSQL   │ │ Redis PubSub │ │ Python       │
            │ (ak-db)      │ │ (events)     │ │ Analytics    │
            └──────────────┘ └──────────────┘ └──────────────┘
                    ▲
                    │
            ┌──────────────┐
            │ MT5 Bridge   │
            │ Market Data  │
            └──────────────┘
```

## Event Bus Design

### Topics

| Topic | Publisher | Subscribers |
|-------|-----------|-------------|
| `market.tick` | ak-market-data | ak-strategy, ak-risk, ak-volatility |
| `market.bar` | ak-market-data | ak-research, ak-intelligence |
| `order.new` | ak-execution | ak-portfolio, ak-risk, ak-reporting |
| `order.fill` | ak-execution | ak-portfolio, ak-risk |
| `portfolio.update` | ak-portfolio | ak-risk, frontend |
| `risk.alert` | ak-risk | frontend, ak-execution |
| `strategy.signal` | ak-strategy | ak-execution, ak-research |
| `backtest.complete` | ak-research | frontend, ak-reporting |
| `analytics.result` | python-engine | ak-core, frontend |

### Event Envelope

```json
{
  "id": "uuid",
  "topic": "market.tick",
  "timestamp": "2026-06-09T12:00:00Z",
  "source": "ak-market-data",
  "payload": {},
  "correlation_id": "uuid"
}
```

## Data Flow

### Real-Time Trading

```
MT5 → Market Data Adapter → Event Bus (market.tick)
  → Strategy Engine → signal → Execution Engine
  → Order Router → MT5 → fill → Portfolio → Risk Engine
  → UI (WebSocket/Tauri events)
```

### Research Pipeline

```
Historical Data → Backtest Runner → Walk-Forward Validator
  → Monte Carlo Validator → Metrics Store → Report Generator
  → Optimization Engine → Parameter Heatmap → UI
```

## Database Schema Domains

- `market` — instruments, ticks, bars, sessions
- `portfolio` — accounts, positions, P&L snapshots
- `execution` — orders, fills, slippage records
- `risk` — VaR runs, stress scenarios, limits
- `research` — backtests, walk-forward runs, strategies
- `analytics` — correlation matrices, vol surfaces, yield curves
- `system` — users, audit log, configuration

## API Contracts

REST (internal) + Tauri IPC commands mirror `api/contracts/*.json`.

Key endpoints:
- `GET /api/v1/portfolio/metrics`
- `POST /api/v1/risk/var`
- `POST /api/v1/execution/order`
- `POST /api/v1/research/backtest`
- `GET /api/v1/intelligence/correlation`
- `POST /api/v1/volatility/surface`
- `POST /api/v1/optimization/run`

## Deployment Architecture

```
┌─────────────────┐     ┌─────────────────┐     ┌─────────────────┐
│ Trader Desktop  │────▶│ Local Services  │────▶│ PostgreSQL      │
│ (Tauri App)     │     │ Rust + Python   │     │ (Docker/local)  │
└─────────────────┘     └─────────────────┘     └─────────────────┘
         │                       │
         │                       ▼
         │               ┌─────────────────┐
         └──────────────▶│ MT5 Terminal    │
                         │ (MetaTrader 5)  │
                         └─────────────────┘
```

Production: optional central PostgreSQL + Redis for multi-desk deployments.

## Testing Architecture

| Layer | Framework | Scope |
|-------|-----------|-------|
| Rust unit | cargo test | All crates |
| Rust integration | cargo test --test | DB, event bus |
| Python | pytest | Analytics engine |
| Frontend | vitest + RTL | Components |
| E2E | Playwright + Tauri | Critical flows |
| Performance | criterion (Rust) | Risk, execution |

## Monitoring Architecture

- **Metrics**: Prometheus exporters (`deploy/prometheus/`)
- **Logs**: structured JSON via `tracing` → Loki
- **Traces**: OpenTelemetry spans on order/risk paths
- **Alerts**: Grafana dashboards + PagerDuty webhooks
- **Health**: `/health` on sidecar HTTP server

## Strategy Framework

Universal `Strategy` trait supports Forex, Commodities, Indices, CFDs, Futures.

Validation pipeline measures target metrics without guaranteeing them.
