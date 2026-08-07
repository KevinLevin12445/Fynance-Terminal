"""FastAPI analytics server for AK-TERMINAL."""

from fastapi import FastAPI
from pydantic import BaseModel
import numpy as np

from ak_analytics.portfolio import compute_portfolio_metrics
from ak_analytics.risk import compute_var
from ak_analytics.research import run_backtest
from ak_analytics.optimization import run_optimization
from ak_analytics.ai import generate_explanation

app = FastAPI(title="AK-TERMINAL Analytics", version="0.1.0")


class PortfolioRequest(BaseModel):
    returns: list[float]
    benchmark_returns: list[float]
    risk_free_rate: float = 0.05
    periods_per_year: float = 252.0


class VarRequest(BaseModel):
    returns: list[float]
    confidence: float = 0.99
    method: str = "historical"
    simulations: int = 10000
    horizon_days: int = 1


class BacktestRequest(BaseModel):
    strategy_id: str
    symbol: str
    start_date: str
    end_date: str
    initial_capital: float
    parameters: dict = {}


class OptimizationRequest(BaseModel):
    method: str
    parameter_space: list[dict]
    max_iterations: int = 50


class AiRequest(BaseModel):
    type: str
    context: str
    system_prompt: str = ""


@app.get("/health")
def health():
    return {"status": "healthy", "service": "ak-analytics"}


@app.post("/api/v1/portfolio/metrics")
def portfolio_metrics(req: PortfolioRequest):
    return compute_portfolio_metrics(
        req.returns, req.benchmark_returns, req.risk_free_rate, req.periods_per_year
    )


@app.post("/api/v1/risk/var")
def risk_var(req: VarRequest):
    return compute_var(req.returns, req.confidence, req.method, req.simulations, req.horizon_days)


@app.post("/api/v1/research/backtest")
def research_backtest(req: BacktestRequest):
    return run_backtest(req.model_dump())


@app.post("/api/v1/optimization/run")
def optimization_run(req: OptimizationRequest):
    return run_optimization(req.method, req.parameter_space, req.max_iterations)


@app.post("/api/v1/ai/explain")
def ai_explain(req: AiRequest):
    return generate_explanation(req.type, req.context, req.system_prompt)


def main():
    import uvicorn
    uvicorn.run("ak_analytics.server:app", host="127.0.0.1", port=8765, reload=False)


if __name__ == "__main__":
    main()
