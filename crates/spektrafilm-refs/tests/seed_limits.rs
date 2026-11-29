#![cfg(feature = "precision-f64")]

//! Manual seed-variation report for statistical cases.
//!
//! Run with:
//! `cargo test -p spektrafilm-refs --features precision-f64 --test seed_limits -- --ignored --nocapture`
//!
//! Seeds 1..=10 are the fitting set used to choose the per-case limits. Seeds
//! 11..=20 are the validation set and must stay inside those limits.

use std::path::{Path, PathBuf};

use spektrafilm_math::precision::to_f64;
use spektrafilm_refs::case::{self, CaseSpec, StatLimits};
use spektrafilm_refs::engine;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn seeded(mut case: CaseSpec, seed: u64) -> CaseSpec {
    if case.params.film_render.grain.active {
        case.params.film_render.grain.seed = seed;
    }
    if case.params.film_render.glare.active {
        case.params.film_render.glare.seed = seed;
    }
    if case.params.print_render.glare.active {
        case.params.print_render.glare.seed = seed;
    }
    case
}

fn render(case: &CaseSpec) -> Vec<f64> {
    let rendered = engine::render_case(case, &data_dir()).expect("render");
    rendered
        .image
        .data
        .iter()
        .map(|&value| to_f64(value))
        .collect()
}

fn stats(values: &[f64]) -> ([f64; 3], [f64; 3]) {
    let mut means = [0.0; 3];
    let mut stds = [0.0; 3];
    for channel in 0..3 {
        let samples: Vec<f64> = values
            .iter()
            .skip(channel)
            .step_by(3)
            .map(|value| value * 255.0)
            .collect();
        let mean = samples.iter().sum::<f64>() / samples.len() as f64;
        let variance = samples
            .iter()
            .map(|value| {
                let diff = value - mean;
                diff * diff
            })
            .sum::<f64>()
            / samples.len() as f64;
        means[channel] = mean;
        stds[channel] = variance.sqrt();
    }
    (means, stds)
}

fn pairwise_max(a: &[f64], b: &[f64]) -> (f64, f64) {
    let (a_mean, a_std) = stats(a);
    let (b_mean, b_std) = stats(b);
    let mean = (0..3)
        .map(|channel| (a_mean[channel] - b_mean[channel]).abs())
        .fold(0.0, f64::max);
    let std = (0..3)
        .map(|channel| (a_std[channel] - b_std[channel]).abs())
        .fold(0.0, f64::max);
    (mean, std)
}

fn measure(name: &str, seeds: &[u64]) -> (f64, f64) {
    let case = case::find_case(name).unwrap_or_else(|| panic!("missing case {name}"));
    let rendered: Vec<Vec<f64>> = seeds
        .iter()
        .map(|&seed| render(&seeded(case.clone(), seed)))
        .collect();
    let mut mean = 0.0f64;
    let mut std = 0.0f64;
    for i in 0..rendered.len() {
        for j in (i + 1)..rendered.len() {
            let (m, s) = pairwise_max(&rendered[i], &rendered[j]);
            mean = mean.max(m);
            std = std.max(s);
        }
    }
    (mean, std)
}

#[test]
#[ignore = "manual seed-variation report"]
fn seed_limits_report() {
    let early: Vec<u64> = (1..=10).collect();
    let late: Vec<u64> = (11..=20).collect();
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let StatLimits { mean, std } = case.stat_limits.expect("statistical limits");
        let (early_mean, early_std) = measure(name, &early);
        let (late_mean, late_std) = measure(name, &late);
        println!(
            "{name}: limits mean={mean:.3} std={std:.3}; seeds 1..=10 max mean={early_mean:.6} std={early_std:.6}; seeds 11..=20 max mean={late_mean:.6} std={late_std:.6}"
        );
        assert!(early_mean <= mean, "{name} fitting mean exceeds limit");
        assert!(early_std <= std, "{name} fitting std exceeds limit");
        assert!(late_mean <= mean, "{name} validation mean exceeds limit");
        assert!(late_std <= std, "{name} validation std exceeds limit");
    }
}
