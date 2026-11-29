#![cfg(feature = "precision-f64")]

//! Real-render checks for per-case statistical limits.
//!
//! Grain channel streams use `base + 0/1/2`, so independent seeds in these
//! checks are at least 3 apart.

use std::path::{Path, PathBuf};

use spektrafilm_math::precision::to_f64;
use spektrafilm_refs::case::{self, CaseSpec, StatLimits};
use spektrafilm_refs::compare::{self, ImageView};
use spektrafilm_refs::engine;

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

fn render(case: &CaseSpec, seed: u32) -> Vec<f64> {
    let rendered = engine::render_case(&seeded(case.clone(), seed), &data_dir()).expect("render");
    rendered
        .image
        .data
        .iter()
        .map(|&value| to_f64(value))
        .collect()
}

fn limits(case: &CaseSpec) -> StatLimits {
    case.stat_limits.expect("statistical case limits")
}

fn compare_case(
    case: &CaseSpec,
    reference: &[f64],
    candidate: &[f64],
) -> compare::StatisticalReport {
    compare::compare_statistics(
        ImageView::new(case.width, case.height, reference).expect("reference view"),
        ImageView::new(case.width, case.height, candidate).expect("candidate view"),
        limits(case).mean,
        limits(case).std,
    )
    .expect("compare")
}

fn constant_average(case: &CaseSpec, values: &[f64]) -> Vec<f64> {
    let mut means = [0.0f64; 3];
    for (index, value) in values.iter().enumerate() {
        means[index % 3] += value;
    }
    let pixels = (case.width as usize) * (case.height as usize);
    for mean in &mut means {
        *mean /= pixels as f64;
    }
    let mut out = Vec::with_capacity(values.len());
    for _ in 0..pixels {
        out.extend(means);
    }
    out
}

fn shifted(values: &[f64], delta: f64) -> Vec<f64> {
    values.iter().map(|value| value + delta).collect()
}

#[test]
fn independent_seed_sets_pass_at_the_per_case_limits() {
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let a = render(&case, 1);
        let b = render(&case, 4);
        let report = compare_case(&case, &a, &b);
        assert!(report.passed, "{name}: {:?}", report.failure_reasons());
    }
}

#[test]
fn default_engine_seeds_pass_against_an_independent_seed() {
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let default = engine::render_case(&case, &data_dir()).expect("render");
        let default: Vec<f64> = default.image.data.iter().map(|&v| to_f64(v)).collect();
        let other = render(&case, 31);
        let report = compare_case(&case, &default, &other);
        assert!(
            report.passed,
            "{name}: default seeds 0/42 against seed 31: {:?}",
            report.failure_reasons()
        );
    }
}

#[test]
fn real_mean_change_fails() {
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let reference = render(&case, 1);
        let candidate = shifted(&reference, 3.0 / 255.0);
        let report = compare_case(&case, &reference, &candidate);
        let case_limits = limits(&case);
        assert!(!report.passed, "{name}: mean change did not fail");
        assert!(
            report.max_mean_delta > case_limits.mean,
            "{name}: mean delta {} <= limit {}",
            report.max_mean_delta,
            case_limits.mean
        );
    }
}

#[test]
fn real_spread_change_fails() {
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let reference = render(&case, 1);
        let candidate = constant_average(&case, &reference);
        let report = compare_case(&case, &reference, &candidate);
        let case_limits = limits(&case);
        assert!(!report.passed, "{name}: spread change did not fail");
        assert!(
            report.max_std_delta > case_limits.std,
            "{name}: std delta {} <= limit {}",
            report.max_std_delta,
            case_limits.std
        );
    }
}

#[test]
fn constant_glare_same_average_fails_on_spread() {
    let case = case::find_case("print_glare_128_4p5").expect("glare case");
    let reference = render(&case, 1);
    let candidate = constant_average(&case, &reference);
    let report = compare_case(&case, &reference, &candidate);
    let case_limits = limits(&case);
    println!(
        "glare constant-average: mean_delta={:.6}, std_delta={:.6}, limits mean={:.3} std={:.3}",
        report.max_mean_delta, report.max_std_delta, case_limits.mean, case_limits.std
    );
    assert!(!report.passed);
    assert!(report.max_mean_delta <= case_limits.mean);
    assert!(report.max_std_delta > case_limits.std);
}
