# AK-TERMINAL Project Structure

```
ak-terminal/
├── README.md
├── ARCHITECTURE.md
├── STRUCTURE.md
├── Cargo.toml                    # Rust workspace
├── docker-compose.yml
├── .gitignore
│
├── api/contracts/                # JSON Schema API contracts
│   ├── portfolio.json
│   └── risk.json
│
├── apps/desktop/                 # Tauri v2 + React frontend
│   ├── package.json
│   ├── vite.config.ts
│   ├── index.html
│   └── src/
│       ├── App.tsx
│       ├── main.tsx
│       ├── api/client.ts
│       ├── styles/terminal.css
│       └── components/
│           ├── panels/           # 10 module panels
│           ├── ChartPanel.tsx    # TradingView lightweight-charts
│           └── ...
│   └── src-tauri/
│       ├── Cargo.toml
│       ├── tauri.conf.json
│       └── src/
│           ├── lib.rs
│           ├── main.rs
│           ├── commands.rs
│           └── state.rs
│
├── crates/                       # Rust backend modules
│   ├── ak-common/                # Shared types
│   ├── ak-events/                # Event bus
│   ├── ak-core/                  # Application core + API gateway
│   ├── ak-db/                    # PostgreSQL layer
│   ├── ak-market-data/           # MT5 adapter
│   ├── ak-portfolio/             # Portfolio analytics
│   ├── ak-risk/                  # Risk engine
│   ├── ak-execution/             # VWAP/TWAP/Slippage
│   ├── ak-research/              # Backtesting/validation
│   ├── ak-intelligence/          # Correlation engine
│   ├── ak-yield/                 # Yield curve analytics
│   ├── ak-volatility/            # Vol lab
│   ├── ak-strategy/              # Universal strategy framework
│   ├── ak-reporting/             # MT5 reports
│   ├── ak-optimization/          # Grid/Bayesian opt
│   └── ak-ai/                    # AI assistant
│
├── analytics/python/             # Python analytics engine
│   ├── requirements.txt
│   └── ak_analytics/
│       ├── server.py             # FastAPI on :8765
│       ├── portfolio.py
│       ├── risk.py
│       ├── research.py
│       ├── optimization.py
│       └── ai.py
│
├── database/migrations/
│   └── 001_initial_schema.sql
│
├── deploy/
│   └── prometheus/prometheus.yml
│
└── tests/
    └── rust/integration_test.rs
```

## Module → Crate Mapping

| Module | Rust Crate | Python | Frontend Panel |
|--------|-----------|--------|----------------|
| Portfolio Analytics | ak-portfolio | portfolio.py | PortfolioPanel |
| Risk Engine | ak-risk | risk.py | RiskPanel |
| Execution Engine | ak-execution | — | ExecutionPanel |
| Quant Research | ak-research | research.py | ResearchPanel |
| Market Intelligence | ak-intelligence | — | IntelligencePanel |
| Yield Analytics | ak-yield | — | YieldPanel |
| Volatility Lab | ak-volatility | — | VolatilityPanel |
| AI Assistant | ak-ai | ai.py | AiPanel |
| Reporting | ak-reporting | — | ReportingPanel |
| Optimization | ak-optimization | optimization.py | OptimizationPanel |
