use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcaResult {
    pub explained_variance: Vec<f64>,
    pub cumulative_variance: Vec<f64>,
    pub components: Vec<Vec<f64>>,
    pub factor_loadings: Vec<Vec<f64>>,
}

pub fn run_pca(data: &[Vec<f64>], n_components: usize) -> PcaResult {
    let n_assets = data.len();
    let n_obs = data.first().map(|r| r.len()).unwrap_or(0);
    if n_assets == 0 || n_obs == 0 {
        return PcaResult {
            explained_variance: vec![],
            cumulative_variance: vec![],
            components: vec![],
            factor_loadings: vec![],
        };
    }

    let means: Vec<f64> = data
        .iter()
        .map(|series| series.iter().sum::<f64>() / n_obs as f64)
        .collect();

    let mut cov = vec![vec![0.0_f64; n_assets]; n_assets];
    for i in 0..n_assets {
        for j in 0..n_assets {
            let c: f64 = (0..n_obs)
                .map(|t| (data[i][t] - means[i]) * (data[j][t] - means[j]))
                .sum::<f64>()
                / n_obs as f64;
            cov[i][j] = c;
        }
    }

    let k = n_components.min(n_assets);
    let mut components = Vec::new();
    let mut explained = Vec::new();

    for c in 0..k {
        let mut vec = vec![0.0_f64; n_assets];
        vec[c % n_assets] = 1.0;
        for _ in 0..50 {
            let mut new_vec = vec![0.0_f64; n_assets];
            for i in 0..n_assets {
                for j in 0..n_assets {
                    new_vec[i] += cov[i][j] * vec[j];
                }
            }
            let norm: f64 = new_vec.iter().map(|x| x * x).sum::<f64>().sqrt();
            if norm > 1e-10 {
                for v in &mut new_vec {
                    *v /= norm;
                }
            }
            vec = new_vec;
        }
        let eigenvalue: f64 = (0..n_assets)
            .map(|i| vec[i] * (0..n_assets).map(|j| cov[i][j] * vec[j]).sum::<f64>())
            .sum();
        components.push(vec);
        explained.push(eigenvalue.max(0.0));
    }

    let total_var: f64 = explained.iter().sum();
    let explained_variance: Vec<f64> = if total_var > 0.0 {
        explained.iter().map(|e| e / total_var).collect()
    } else {
        explained
    };

    let mut cumulative = Vec::new();
    let mut acc = 0.0;
    for &e in &explained_variance {
        acc += e;
        cumulative.push(acc);
    }

    let factor_loadings: Vec<Vec<f64>> = components
        .iter()
        .enumerate()
        .map(|(ci, comp)| {
            comp.iter()
                .map(|&loading| loading * explained_variance.get(ci).copied().unwrap_or(0.0).sqrt())
                .collect()
        })
        .collect();

    PcaResult {
        explained_variance,
        cumulative_variance: cumulative,
        components,
        factor_loadings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_pca_on_returns() {
        let data = vec![
            vec![0.01, -0.02, 0.015, 0.005, -0.01],
            vec![0.008, -0.015, 0.012, 0.003, -0.008],
        ];
        let result = run_pca(&data, 2);
        assert_eq!(result.components.len(), 2);
    }
}
