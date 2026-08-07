"""Portfolio analytics — Quant Guild inspired production metrics."""

import numpy as np


def compute_portfolio_metrics(
    returns: list[float],
    benchmark_returns: list[float],
    risk_free_rate: float = 0.05,
    periods_per_year: float = 252.0,
) -> dict:
    r = np.array(returns)
    b = np.array(benchmark_returns[: len(r)])

    if len(r) == 0:
        return _empty_metrics()

    mean = r.mean()
    std = r.std()
    vol = std * np.sqrt(periods_per_year)
    excess = mean * periods_per_year - risk_free_rate
    sharpe = excess / vol if vol > 0 else 0.0

    downside = r[r < 0]
    downside_std = downside.std() * np.sqrt(periods_per_year) if len(downside) > 0 else 0.0
    sortino = excess / downside_std if downside_std > 0 else 0.0

    cumulative = np.cumprod(1 + r)
    peak = np.maximum.accumulate(cumulative)
    drawdown = (peak - cumulative) / peak
    max_dd = drawdown.max()

    ann_return = mean * periods_per_year
    calmar = ann_return / max_dd if max_dd > 0 else 0.0

    rf_per = risk_free_rate / periods_per_year
    excess_r = r - rf_per
    excess_b = b - rf_per
    cov = np.cov(excess_r, excess_b)[0, 1] if len(b) > 1 else 0.0
    var_b = excess_b.var() if len(b) > 1 else 0.0
    beta = cov / var_b if var_b > 0 else 0.0
    alpha = (excess_r.mean() - beta * excess_b.mean()) * periods_per_year
    treynor = excess / beta if abs(beta) > 1e-10 else 0.0

    tracking = np.std(r - b) * np.sqrt(periods_per_year) if len(b) == len(r) else 0.0
    active = ann_return - b.mean() * periods_per_year
    ir = active / tracking if tracking > 0 else 0.0

    wins = (r > 0).sum()
    win_rate = wins / len(r)
    gross_profit = r[r > 0].sum()
    gross_loss = abs(r[r < 0].sum())
    pf = gross_profit / gross_loss if gross_loss > 0 else float("inf")

    return {
        "sharpe_ratio": float(sharpe),
        "sortino_ratio": float(sortino),
        "calmar_ratio": float(calmar),
        "alpha": float(alpha),
        "beta": float(beta),
        "treynor_ratio": float(treynor),
        "information_ratio": float(ir),
        "total_return": float(cumulative[-1] - 1),
        "annualized_return": float(ann_return),
        "max_drawdown": float(max_dd),
        "volatility": float(vol),
        "win_rate": float(win_rate),
        "profit_factor": float(pf),
    }


def _empty_metrics() -> dict:
    return {k: 0.0 for k in [
        "sharpe_ratio", "sortino_ratio", "calmar_ratio", "alpha", "beta",
        "treynor_ratio", "information_ratio", "total_return", "annualized_return",
        "max_drawdown", "volatility", "win_rate", "profit_factor",
    ]}
