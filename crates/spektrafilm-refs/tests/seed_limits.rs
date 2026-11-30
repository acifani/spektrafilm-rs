#![cfg(feature = "precision-f64")]

//! Manual seed-variation report for statistical cases.
//!
//! Run with:
//! `cargo test -p spektrafilm-refs --features precision-f64 --test seed_limits -- --ignored --nocapture`
//!
//! Grain channel streams use `base + 0`, `base + 1`, and `base + 2`, so seeds
//! closer than 3 share a stream. Both sets therefore step by 3. The fitting set
//! chooses the per-case limits. The validation set and the default seeds
//! (grain 0, glare 42) must stay inside those limits.

use std::path::{Path, PathBuf};

use spektrafilm_math::precision::to_f64;
use spektrafilm_refs::case::{self, CaseSpec, StatLimits};
use spektrafilm_refs::engine;

/// Fitting seeds, at least 3 apart.
pub const FITTING_SEEDS: [u32; 10] = [1, 4, 7, 10, 13, 16, 19, 22, 25, 28];
/// Validation seeds, at least 3 apart and disjoint from the fitting set.
pub const VALIDATION_SEEDS: [u32; 10] = [31, 34, 37, 40, 43, 46, 49, 52, 55, 58];

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn seeded(mut case: CaseSpec, seed: u32) -> CaseSpec {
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

fn render_seeds(case: &CaseSpec, seeds: &[u32]) -> Vec<Vec<f64>> {
    seeds
        .iter()
        .map(|&seed| render(&seeded(case.clone(), seed)))
        .collect()
}

fn pairwise_maxima(rendered: &[Vec<f64>]) -> (f64, f64) {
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
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let StatLimits { mean, std } = case.stat_limits.expect("statistical limits");
        let fitting = render_seeds(&case, &FITTING_SEEDS);
        let validation = render_seeds(&case, &VALIDATION_SEEDS);
        let default = render(&case);
        let (fitting_mean, fitting_std) = pairwise_maxima(&fitting);
        let (validation_mean, validation_std) = pairwise_maxima(&validation);
        let (default_mean, default_std) = fitting
            .iter()
            .chain(validation.iter())
            .map(|other| pairwise_max(&default, other))
            .fold((0.0f64, 0.0f64), |(mean, std), (other_mean, other_std)| {
                (mean.max(other_mean), std.max(other_std))
            });
        println!(
            "{name}: limits mean={mean:.3} std={std:.3}; fitting max mean={fitting_mean:.6} std={fitting_std:.6}; validation max mean={validation_mean:.6} std={validation_std:.6}; default ({}, {}) max mean={default_mean:.6} std={default_std:.6}",
            case.params.film_render.grain.seed, case.params.print_render.glare.seed
        );
        assert!(fitting_mean <= mean, "{name} fitting mean exceeds limit");
        assert!(fitting_std <= std, "{name} fitting std exceeds limit");
        assert!(
            validation_mean <= mean,
            "{name} validation mean exceeds limit"
        );
        assert!(validation_std <= std, "{name} validation std exceeds limit");
        assert!(
            default_mean <= mean,
            "{name} default-seed mean exceeds limit"
        );
        assert!(default_std <= std, "{name} default-seed std exceeds limit");
    }
}
