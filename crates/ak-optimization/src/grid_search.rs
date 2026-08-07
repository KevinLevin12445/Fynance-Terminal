use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamRange {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridSearchResult {
    pub params: serde_json::Value,
    pub objective: f64,
    pub metrics: serde_json::Value,
}

pub fn generate_grid(ranges: &[ParamRange]) -> Vec<serde_json::Value> {
    if ranges.is_empty() {
        return vec![];
    }

    let first_values: Vec<f64> = {
        let mut vals = Vec::new();
        let mut v = ranges[0].min;
        while v <= ranges[0].max + 1e-10 {
            vals.push(v);
            v += ranges[0].step;
        }
        vals
    };

    let first_name = ranges[0].name.clone();
    let rest = generate_grid(&ranges[1..]);
    if rest.is_empty() {
        return first_values
            .into_iter()
            .map(|v| serde_json::json!({ first_name.clone(): v }))
            .collect();
    }

    let mut combos = Vec::new();
    for v in &first_values {
        for r in &rest {
            let mut obj = r.as_object().cloned().unwrap_or_default();
            obj.insert(ranges[0].name.clone(), serde_json::json!(v));
            combos.push(serde_json::Value::Object(obj));
        }
    }
    combos
}

pub fn run_grid_search<F>(
    ranges: &[ParamRange],
    objective_fn: F,
) -> Vec<GridSearchResult>
where
    F: Fn(&serde_json::Value) -> (f64, serde_json::Value),
{
    let grid = generate_grid(ranges);
    let mut results: Vec<GridSearchResult> = grid
        .iter()
        .map(|params| {
            let (objective, metrics) = objective_fn(params);
            GridSearchResult {
                params: params.clone(),
                objective,
                metrics,
            }
        })
        .collect();

    results.sort_by(|a, b| b.objective.partial_cmp(&a.objective).unwrap_or(std::cmp::Ordering::Equal));
    results
}
