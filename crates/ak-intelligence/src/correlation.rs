use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationMatrix {
    pub symbols: Vec<String>,
    pub matrix: Vec<Vec<f64>>,
    pub method: String,
    pub window_days: u32,
}

pub fn pearson_correlation(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len().min(y.len());
    if n < 2 {
        return 0.0;
    }

    let mean_x = x[..n].iter().sum::<f64>() / n as f64;
    let mean_y = y[..n].iter().sum::<f64>() / n as f64;

    let mut cov = 0.0_f64;
    let mut var_x = 0.0_f64;
    let mut var_y = 0.0_f64;

    for i in 0..n {
        let dx = x[i] - mean_x;
        let dy = y[i] - mean_y;
        cov += dx * dy;
        var_x += dx * dx;
        var_y += dy * dy;
    }

    let denom = (var_x * var_y).sqrt();
    if denom > 1e-10 { cov / denom } else { 0.0 }
}

pub fn compute_correlation_matrix(
    symbols: &[String],
    returns: &[Vec<f64>],
    method: &str,
    window_days: u32,
) -> CorrelationMatrix {
    let n = symbols.len();
    let mut matrix = vec![vec![0.0_f64; n]; n];

    for i in 0..n {
        matrix[i][i] = 1.0;
        for j in (i + 1)..n {
            let corr = if method == "spearman" {
                spearman_correlation(&returns[i], &returns[j])
            } else {
                pearson_correlation(&returns[i], &returns[j])
            };
            matrix[i][j] = corr;
            matrix[j][i] = corr;
        }
    }

    CorrelationMatrix {
        symbols: symbols.to_vec(),
        matrix,
        method: method.into(),
        window_days,
    }
}

fn spearman_correlation(x: &[f64], y: &[f64]) -> f64 {
    let rank_x = to_ranks(x);
    let rank_y = to_ranks(y);
    pearson_correlation(&rank_x, &rank_y)
}

fn to_ranks(data: &[f64]) -> Vec<f64> {
    let mut indexed: Vec<(usize, f64)> = data.iter().copied().enumerate().collect();
    indexed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut ranks = vec![0.0_f64; data.len()];
    for (rank, (idx, _)) in indexed.iter().enumerate() {
        ranks[*idx] = (rank + 1) as f64;
    }
    ranks
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeatmapData {
    pub x_labels: Vec<String>,
    pub y_labels: Vec<String>,
    pub z_values: Vec<Vec<f64>>,
    pub colorscale: String,
}

impl CorrelationMatrix {
    pub fn to_heatmap(&self) -> HeatmapData {
        HeatmapData {
            x_labels: self.symbols.clone(),
            y_labels: self.symbols.clone(),
            z_values: self.matrix.clone(),
            colorscale: "RdBu".into(),
        }
    }
}
