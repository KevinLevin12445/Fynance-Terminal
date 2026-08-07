# AK-TERMINAL

Institutional quantitative trading workstation — Bloomberg Terminal inspired desktop platform.

## Stack

| Layer | Technology |
|-------|------------|
| Desktop Shell | Tauri v2 |
| Frontend | React, TypeScript, TradingView Charts, Plotly, Three.js |
| Backend | Rust (workspace crates) |
| Analytics | Python 3.11+ |
| Database | PostgreSQL 16 |
| Market Data | MT5, CFD, Futures, Forex, Indices, Commodities |

## Quick Start

### Windows (no Docker)

Docker is **optional**. The desktop app runs without PostgreSQL/Redis for local development.

```powershell
# One-shot setup
.\scripts\setup-windows.ps1

# Or manually:
cargo build --workspace   # first build: 15-30 min on Windows

# Python analytics
cd analytics/python
python -m venv .venv
.\.venv\Scripts\Activate.ps1
pip install -r requirements.txt

# Desktop app
cd apps/desktop
npm install
npm run tauri dev
```

### With Docker (optional)

If Docker Desktop is installed:

```powershell
docker compose up -d postgres redis
```

Without Docker, install [PostgreSQL 16 for Windows](https://www.postgresql.org/download/windows/) and apply `database/migrations/001_initial_schema.sql` manually when you need persistence.

## Modules

1. **Portfolio Analytics** — Sharpe, Sortino, Calmar, Alpha, Beta, Treynor, IR
2. **Risk Engine** — VaR, CVaR, Monte Carlo, Risk of Ruin, Stress Testing
3. **Execution Engine** — VWAP, TWAP, Slippage, Position Sizing
4. **Quant Research** — Backtesting, Walk-Forward, Cross-Validation
5. **Market Intelligence** — Correlation Matrix, Dynamic Correlation
6. **Yield Analytics** — Yield Curve, Anomaly Detection, Regime Detection
7. **Volatility Lab** — IV Surface, HV/RV, Volatility Cones
8. **AI Research Assistant** — Strategy/Risk/Trade explanations
9. **Reporting** — MT5-style institutional reports
10. **Optimization** — Grid Search, Bayesian, Parameter Heatmaps

## Validation Targets (measured, not guaranteed)

- Win Rate ≥ 56%
- Sharpe Ratio > 1.5
- Max Drawdown < 2%
- Risk of Ruin < 1%

See `ARCHITECTURE.md` for system design, data flows, and deployment.
