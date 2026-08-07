use rand::prelude::*;
use serde::{Deserialize, Serialize};

use crate::grid_search::ParamRange;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneticResult {
    pub best_params: serde_json::Value,
    pub best_objective: f64,
    pub generations: Vec<GeneticGeneration>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneticGeneration {
    pub generation: u32,
    pub best_objective: f64,
    pub avg_objective: f64,
    pub best_params: serde_json::Value,
}

fn random_individual(ranges: &[ParamRange], rng: &mut ThreadRng) -> serde_json::Value {
    let mut params = serde_json::Map::new();
    for range in ranges {
        let val = rng.gen_range(range.min..=range.max);
        params.insert(range.name.clone(), serde_json::json!(val));
    }
    serde_json::Value::Object(params)
}

fn crossover(
    a: &serde_json::Value,
    b: &serde_json::Value,
    ranges: &[ParamRange],
    rng: &mut ThreadRng,
) -> serde_json::Value {
    let mut params = serde_json::Map::new();
    for range in ranges {
        let va = a.get(&range.name).and_then(|v| v.as_f64()).unwrap_or(range.min);
        let vb = b.get(&range.name).and_then(|v| v.as_f64()).unwrap_or(range.min);
        let val = if rng.gen_bool(0.5) { va } else { vb };
        params.insert(range.name.clone(), serde_json::json!(val));
    }
    serde_json::Value::Object(params)
}

fn mutate(
    individual: &serde_json::Value,
    ranges: &[ParamRange],
    rng: &mut ThreadRng,
    rate: f64,
) -> serde_json::Value {
    let mut params = individual.as_object().cloned().unwrap_or_default();
    for range in ranges {
        if rng.gen_bool(rate) {
            let delta = (range.max - range.min) * 0.1;
            let current = params
                .get(&range.name)
                .and_then(|v| v.as_f64())
                .unwrap_or(range.min);
            let val = (current + rng.gen_range(-delta..=delta)).clamp(range.min, range.max);
            params.insert(range.name.clone(), serde_json::json!(val));
        }
    }
    serde_json::Value::Object(params)
}

/// Genetic algorithm optimizer for strategy parameter search.
pub fn run_genetic_optimization<F>(
    ranges: &[ParamRange],
    objective_fn: F,
    population_size: usize,
    generations: u32,
) -> GeneticResult
where
    F: Fn(&serde_json::Value) -> f64,
{
    let mut rng = thread_rng();
    let pop_size = population_size.max(10);
    let mut population: Vec<(serde_json::Value, f64)> = (0..pop_size)
        .map(|_| {
            let ind = random_individual(ranges, &mut rng);
            let obj = objective_fn(&ind);
            (ind, obj)
        })
        .collect();

    let mut gen_history = Vec::new();
    let mut best_params = population[0].0.clone();
    let mut best_objective = population[0].1;

    for gen in 0..generations {
        population.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        if population[0].1 > best_objective {
            best_objective = population[0].1;
            best_params = population[0].0.clone();
        }

        let avg: f64 = population.iter().map(|(_, o)| o).sum::<f64>() / pop_size as f64;
        gen_history.push(GeneticGeneration {
            generation: gen,
            best_objective: population[0].1,
            avg_objective: avg,
            best_params: population[0].0.clone(),
        });

        let elite_count = pop_size / 5;
        let mut next_gen: Vec<(serde_json::Value, f64)> =
            population[..elite_count].to_vec();

        while next_gen.len() < pop_size {
            let p1 = &population[rng.gen_range(0..elite_count * 2)].0;
            let p2 = &population[rng.gen_range(0..elite_count * 2)].0;
            let child = mutate(&crossover(p1, p2, ranges, &mut rng), ranges, &mut rng, 0.15);
            let obj = objective_fn(&child);
            next_gen.push((child, obj));
        }
        population = next_gen;
    }

    GeneticResult {
        best_params,
        best_objective,
        generations: gen_history,
    }
}
