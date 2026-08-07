use rand::prelude::*;
use serde::{Deserialize, Serialize};

use crate::grid_search::ParamRange;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BayesianResult {
    pub best_params: serde_json::Value,
    pub best_objective: f64,
    pub iterations: Vec<BayesianIteration>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BayesianIteration {
    pub iteration: u32,
    pub params: serde_json::Value,
    pub objective: f64,
}

fn sample_params(ranges: &[ParamRange], rng: &mut ThreadRng) -> serde_json::Value {
    let mut params = serde_json::Map::new();
    for range in ranges {
        let val = rng.gen_range(range.min..=range.max);
        params.insert(range.name.clone(), serde_json::json!(val));
    }
    serde_json::Value::Object(params)
}

fn params_to_vec(params: &serde_json::Value, ranges: &[ParamRange]) -> Vec<f64> {
    ranges
        .iter()
        .map(|r| {
            params
                .get(&r.name)
                .and_then(|v| v.as_f64())
                .unwrap_or(r.min)
        })
        .collect()
}

fn rbf_kernel(a: &[f64], b: &[f64], length_scale: f64) -> f64 {
    let dist_sq: f64 = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum();
    (-dist_sq / (2.0 * length_scale.powi(2))).exp()
}

fn gp_predict(
    x: &[f64],
    xs: &[Vec<f64>],
    ys: &[f64],
    length_scale: f64,
    noise: f64,
) -> (f64, f64) {
    if xs.is_empty() {
        return (0.0, 1.0);
    }
    let n = xs.len();
    let mut k_star = vec![0.0; n];
    for i in 0..n {
        k_star[i] = rbf_kernel(x, &xs[i], length_scale);
    }
    let k_star_star = rbf_kernel(x, x, length_scale) + noise;

    let mean: f64 = ys.iter().sum::<f64>() / n as f64;
    let centered: Vec<f64> = ys.iter().map(|y| y - mean).collect();

    let mut k_inv_k_star = 0.0;
    let mut k_star_k_inv_k_star = 0.0;
    for i in 0..n {
        let weight = k_star[i] / (rbf_kernel(&xs[i], &xs[i], length_scale) + noise);
        k_inv_k_star += weight * centered[i];
        k_star_k_inv_k_star += k_star[i] * weight * k_star[i];
    }

    let mu = mean + k_inv_k_star;
    let var = (k_star_star - k_star_k_inv_k_star).max(1e-8);
    (mu, var.sqrt())
}

fn expected_improvement(mu: f64, sigma: f64, best: f64, xi: f64) -> f64 {
    if sigma < 1e-10 {
        return 0.0;
    }
    let imp = mu - best - xi;
    let z = imp / sigma;
    let phi = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
    let cdf = 0.5 * (1.0 + erf(z / std::f64::consts::SQRT_2));
    imp * cdf + sigma * phi
}

fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let poly = t * (0.254829592
        + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    let result = 1.0 - poly * (-x * x).exp();
    if x >= 0.0 { result } else { -result }
}

/// Gaussian-process Bayesian optimization with Expected Improvement acquisition.
pub fn run_bayesian_optimization<F>(
    ranges: &[ParamRange],
    objective_fn: F,
    max_iterations: u32,
) -> BayesianResult
where
    F: Fn(&serde_json::Value) -> f64,
{
    let mut rng = thread_rng();
    let n_init = (ranges.len() * 3).max(5).min(max_iterations as usize);
    let mut iterations = Vec::new();
    let mut observed_xs: Vec<Vec<f64>> = Vec::new();
    let mut observed_ys: Vec<f64> = Vec::new();
    let mut best_params = serde_json::json!({});
    let mut best_objective = f64::NEG_INFINITY;

    for i in 0..max_iterations {
        let params = if i < n_init as u32 {
            sample_params(ranges, &mut rng)
        } else {
            let mut best_ei = f64::NEG_INFINITY;
            let mut candidate = sample_params(ranges, &mut rng);
            for _ in 0..200 {
                let trial = sample_params(ranges, &mut rng);
                let x = params_to_vec(&trial, ranges);
                let (mu, sigma) = gp_predict(&x, &observed_xs, &observed_ys, 0.5, 1e-6);
                let ei = expected_improvement(mu, sigma, best_objective, 0.01);
                if ei > best_ei {
                    best_ei = ei;
                    candidate = trial;
                }
            }
            candidate
        };

        let objective = objective_fn(&params);
        observed_xs.push(params_to_vec(&params, ranges));
        observed_ys.push(objective);

        if objective > best_objective {
            best_objective = objective;
            best_params = params.clone();
        }

        iterations.push(BayesianIteration {
            iteration: i,
            params,
            objective,
        });
    }

    BayesianResult {
        best_params,
        best_objective,
        iterations,
    }
}
