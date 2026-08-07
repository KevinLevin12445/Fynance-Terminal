use serde::{Deserialize, Serialize};

use crate::grid_search::ParamRange;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensitivityResult {
    pub parameters: Vec<ParameterSensitivity>,
    pub heatmap: Vec<SensitivityPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterSensitivity {
    pub name: String,
    pub base_value: f64,
    pub sensitivity: f64,
    pub elasticities: Vec<SensitivityPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensitivityPoint {
    pub param: String,
    pub value: f64,
    pub objective: f64,
    pub delta_pct: f64,
}

/// One-at-a-time sensitivity analysis with elasticity computation.
pub fn run_sensitivity_analysis<F>(ranges: &[ParamRange], objective_fn: F) -> SensitivityResult
where
    F: Fn(&serde_json::Value) -> f64,
{
    let base_params: serde_json::Value = {
        let mut map = serde_json::Map::new();
        for r in ranges {
            let mid = (r.min + r.max) / 2.0;
            map.insert(r.name.clone(), serde_json::json!(mid));
        }
        serde_json::Value::Object(map)
    };

    let base_objective = objective_fn(&base_params);
    let mut parameters = Vec::new();
    let mut heatmap = Vec::new();

    for range in ranges {
        let base_val = base_params
            .get(&range.name)
            .and_then(|v| v.as_f64())
            .unwrap_or(range.min);
        let steps = 11;
        let step_size = (range.max - range.min) / (steps - 1) as f64;
        let mut elasticities = Vec::new();
        let mut max_delta = 0.0_f64;

        for i in 0..steps {
            let val = range.min + step_size * i as f64;
            let mut trial = base_params.clone();
            if let Some(obj) = trial.as_object_mut() {
                obj.insert(range.name.clone(), serde_json::json!(val));
            }
            let objective = objective_fn(&trial);
            let delta_pct = if base_objective.abs() > 1e-10 {
                (objective - base_objective) / base_objective.abs() * 100.0
            } else {
                0.0
            };
            max_delta = max_delta.max(delta_pct.abs());
            let point = SensitivityPoint {
                param: range.name.clone(),
                value: val,
                objective,
                delta_pct,
            };
            elasticities.push(point.clone());
            heatmap.push(point);
        }

        let sensitivity = if base_val.abs() > 1e-10 {
            max_delta / base_val
        } else {
            max_delta
        };

        parameters.push(ParameterSensitivity {
            name: range.name.clone(),
            base_value: base_val,
            sensitivity,
            elasticities,
        });
    }

    SensitivityResult {
        parameters,
        heatmap,
    }
}
