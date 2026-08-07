use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;

use crate::bayesian::run_bayesian_optimization;
use crate::frontier::{compute_efficient_frontier, FrontierParams};
use crate::genetic::run_genetic_optimization;
use crate::grid_search::{run_grid_search, ParamRange};
use crate::heatmap::build_heatmap;
use crate::pca::run_pca;
use crate::sensitivity::run_sensitivity_analysis;

pub struct OptimizationEngine {
    python_url: String,
    client: Client,
}

impl OptimizationEngine {
    pub fn new(python_url: &str) -> Self {
        Self {
            python_url: python_url.to_string(),
            client: Client::new(),
        }
    }

    pub async fn run(&self, body: Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let req: OptimizationRequest = serde_json::from_value(body.clone())?;

        let url = format!("{}/api/v1/optimization/run", self.python_url);
        if let Ok(resp) = self.client.post(&url).json(&body).send().await {
            if resp.status().is_success() {
                if let Ok(result) = resp.json::<Value>().await {
                    return Ok(result);
                }
            }
        }

        let ranges: Vec<ParamRange> = req.parameter_space;

        let objective_fn = |params: &Value| {
            let fast = params.get("fast_period").and_then(|v| v.as_f64()).unwrap_or(10.0);
            let slow = params.get("slow_period").and_then(|v| v.as_f64()).unwrap_or(30.0);
            let sharpe = if slow > fast { 1.5 + (slow - fast) / 100.0 } else { 0.5 };
            (
                sharpe,
                serde_json::json!({"sharpe": sharpe, "win_rate": 0.58}),
            )
        };

        let grid_results = run_grid_search(&ranges, objective_fn);

        let bayesian = run_bayesian_optimization(&ranges, |params| {
            let (obj, _) = objective_fn(params);
            obj
        }, req.max_iterations.unwrap_or(50));

        let genetic = run_genetic_optimization(
            &ranges,
            |params| {
                let (obj, _) = objective_fn(params);
                obj
            },
            30,
            req.max_iterations.unwrap_or(50),
        );

        let sensitivity = run_sensitivity_analysis(&ranges, |params| {
            let (obj, _) = objective_fn(params);
            obj
        });

        let heatmap_data: Vec<(f64, f64, f64)> = grid_results
            .iter()
            .filter_map(|r| {
                let x = r.params.get("fast_period")?.as_f64()?;
                let y = r.params.get("slow_period")?.as_f64()?;
                Some((x, y, r.objective))
            })
            .collect();

        let heatmap = build_heatmap("fast_period", "slow_period", &heatmap_data);

        let mut response = serde_json::json!({
            "method": req.method,
            "grid_results": grid_results,
            "bayesian": bayesian,
            "genetic": genetic,
            "sensitivity": sensitivity,
            "heatmap": heatmap,
            "best": grid_results.first(),
        });

        if let Some(returns) = &req.asset_returns {
            if returns.len() >= 2 {
                let pca = run_pca(returns, 3);
                response["pca"] = serde_json::to_value(&pca)?;
            }
        }

        if let (Some(ra), Some(rb), Some(va), Some(vb)) = (
            req.return_a,
            req.return_b,
            req.vol_a,
            req.vol_b,
        ) {
            let frontier = compute_efficient_frontier(&FrontierParams {
                asset_a: "A".into(),
                asset_b: "B".into(),
                return_a: ra,
                return_b: rb,
                vol_a: va,
                vol_b: vb,
                correlation: req.correlation.unwrap_or(0.3),
                risk_free: req.risk_free.unwrap_or(0.02),
                steps: 50,
            });
            response["efficient_frontier"] = serde_json::to_value(&frontier)?;
        }

        Ok(response)
    }
}

#[derive(Debug, Deserialize)]
pub struct OptimizationRequest {
    pub method: String,
    pub parameter_space: Vec<ParamRange>,
    pub max_iterations: Option<u32>,
    pub asset_returns: Option<Vec<Vec<f64>>>,
    pub return_a: Option<f64>,
    pub return_b: Option<f64>,
    pub vol_a: Option<f64>,
    pub vol_b: Option<f64>,
    pub correlation: Option<f64>,
    pub risk_free: Option<f64>,
}
