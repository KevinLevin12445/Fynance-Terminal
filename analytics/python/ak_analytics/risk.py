"""Risk analytics — VaR, CVaR, Monte Carlo."""

import numpy as np


def compute_var(
    returns: list[float],
    confidence: float = 0.99,
    method: str = "historical",
    simulations: int = 10000,
    horizon_days: int = 1,
) -> dict:
    r = np.array(returns)
    if len(r) == 0:
        return {"var": 0.0, "cvar": 0.0, "confidence": confidence, "method": method}

    if method == "parametric":
        mean, std = r.mean(), r.std()
        from scipy.stats import norm
        z = norm.ppf(1 - confidence)
        var = -(mean - z * std)
        cvar = -(mean - std * norm.pdf(z) / (1 - confidence))
    elif method == "monte_carlo":
        mean, std = r.mean(), r.std()
        simulated = np.random.normal(mean, std, (simulations, horizon_days)).sum(axis=1)
        var = -np.percentile(simulated, (1 - confidence) * 100)
        tail = simulated[simulated <= -var]
        cvar = -tail.mean() if len(tail) > 0 else var
    else:
        sorted_r = np.sort(r)
        idx = int((1 - confidence) * len(sorted_r))
        var = -sorted_r[max(idx, 0)]
        tail_count = max(int((1 - confidence) * len(sorted_r)), 1)
        cvar = -sorted_r[:tail_count].mean()

    return {
        "var": float(var),
        "cvar": float(cvar),
        "confidence": confidence,
        "method": method,
        "horizon_days": horizon_days,
    }
