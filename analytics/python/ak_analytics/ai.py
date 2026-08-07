"""AI Research Assistant — strategy, risk, and trade explanations."""


def generate_explanation(explanation_type: str, context: str, system_prompt: str = "") -> dict:
    templates = {
        "strategy": (
            f"Strategy Analysis ({context}):\n\n"
            "This strategy generates signals based on configured parameters. "
            "It is suitable for trending market regimes with defined risk controls. "
            "Validate via walk-forward and Monte Carlo modules before live deployment. "
            "Target metrics (Sharpe > 1.5, Win Rate >= 56%, Max DD < 2%, RoR < 1%) "
            "are measurement targets — not performance guarantees."
        ),
        "risk": (
            f"Risk Assessment ({context}):\n\n"
            "Current risk exposure should be evaluated against VaR/CVaR limits. "
            "Monitor drawdown trajectory and Risk of Ruin probability. "
            "If VaR exceeds configured thresholds, reduce position sizes or hedge."
        ),
        "trade_review": (
            f"Trade Review ({context}):\n\n"
            "Evaluate execution against VWAP/TWAP benchmarks. "
            "Assess slippage relative to model estimates. "
            "Confirm trade alignment with strategy rules and risk parameters."
        ),
    }

    explanation = templates.get(explanation_type, f"Analysis for: {context}")

    return {
        "explanation": explanation,
        "source": "ak_analytics",
        "disclaimer": (
            "AI explanations are analytical aids, not investment advice. "
            "Past performance does not guarantee future results."
        ),
    }
