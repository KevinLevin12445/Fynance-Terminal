use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterHeatmap {
    pub param_x: String,
    pub param_y: String,
    pub x_values: Vec<f64>,
    pub y_values: Vec<f64>,
    pub z_objectives: Vec<Vec<f64>>,
}

pub fn build_heatmap(
    param_x: &str,
    param_y: &str,
    results: &[(f64, f64, f64)],
) -> ParameterHeatmap {
    let mut x_set: Vec<f64> = results.iter().map(|(x, _, _)| *x).collect();
    let mut y_set: Vec<f64> = results.iter().map(|(_, y, _)| *y).collect();
    x_set.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    y_set.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    x_set.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
    y_set.dedup_by(|a, b| (*a - *b).abs() < 1e-10);

    let mut z = vec![vec![0.0_f64; x_set.len()]; y_set.len()];
    for &(x, y, obj) in results {
        if let (Some(xi), Some(yi)) = (
            x_set.iter().position(|&v| (v - x).abs() < 1e-10),
            y_set.iter().position(|&v| (v - y).abs() < 1e-10),
        ) {
            z[yi][xi] = obj;
        }
    }

    ParameterHeatmap {
        param_x: param_x.into(),
        param_y: param_y.into(),
        x_values: x_set,
        y_values: y_set,
        z_objectives: z,
    }
}
