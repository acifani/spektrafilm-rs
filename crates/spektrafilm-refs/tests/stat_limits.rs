#![cfg(feature = "precision-f64")]

//! Real-render checks for per-case statistical limits.
//!
//! Grain channel streams use `base + 0/1/2`, so the independent seeds used here
//! are at least 3 apart. The per-case limits themselves are measured by the
//! ignored `seed_limits` report from a separate fitting set.
//!
//! The random-effect cases split the detection work. The glare-only case is the
//! required detector for missing glare: the combined grain-and-glare case has a
//! mean limit (1.5) set by grain seed variation (measured up to 1.22), and
//! missing glare moves its mean by about 1.43. That is too close to the noise to
//! separate reliably, so the combined case checks that the effects coexist and
//! the glare-only case checks that glare is present at all.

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
    render_unseeded(&seeded(case.clone(), seed))
}

/// Render the case with its own configured seeds (grain 0, glare 42).
fn render_unseeded(case: &CaseSpec) -> Vec<f64> {
    let rendered = engine::render_case(case, &data_dir()).expect("render");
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

/// Scale each channel's spread around its mean so its standard deviation
/// changes by `std_delta` while its mean stays the same.
fn with_std_delta(case: &CaseSpec, values: &[f64], std_delta: f64) -> Vec<f64> {
    let pixels = (case.width as usize) * (case.height as usize);
    let mut out = values.to_vec();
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
        let std = variance.sqrt();
        let scale = (std + std_delta) / std;
        for pixel in 0..pixels {
            let index = pixel * 3 + channel;
            out[index] = (mean + (values[index] * 255.0 - mean) * scale) / 255.0;
        }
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
        let default = render_unseeded(&case);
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
fn spread_change_just_below_each_std_limit_passes() {
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let reference = render(&case, 1);
        let case_limits = limits(&case);
        let target = case_limits.std * 0.98;
        let candidate = with_std_delta(&case, &reference, target);
        let report = compare_case(&case, &reference, &candidate);
        println!(
            "{name}: std delta {:.6} against limit {:.6}, mean delta {:.6}",
            report.max_std_delta, case_limits.std, report.max_mean_delta
        );
        assert!(
            (report.max_std_delta - target).abs() < 1e-9,
            "{name}: expected std delta {target}, got {}",
            report.max_std_delta
        );
        assert!(
            report.max_std_delta < case_limits.std,
            "{name}: {} >= limit {}",
            report.max_std_delta,
            case_limits.std
        );
        assert!(report.passed, "{name}: {:?}", report.failure_reasons());
    }
}

#[test]
fn spread_change_just_above_each_std_limit_fails() {
    for name in [
        "print_glare_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).expect("case");
        let reference = render(&case, 1);
        let case_limits = limits(&case);
        let target = case_limits.std * 1.02;
        let candidate = with_std_delta(&case, &reference, target);
        let report = compare_case(&case, &reference, &candidate);
        println!(
            "{name}: std delta {:.6} against limit {:.6}, mean delta {:.6}",
            report.max_std_delta, case_limits.std, report.max_mean_delta
        );
        assert!(
            (report.max_std_delta - target).abs() < 1e-9,
            "{name}: expected std delta {target}, got {}",
            report.max_std_delta
        );
        assert!(
            report.max_std_delta > case_limits.std,
            "{name}: {} <= limit {}",
            report.max_std_delta,
            case_limits.std
        );
        assert!(!report.passed, "{name}: spread change passed");
        assert_eq!(
            report.worst.map(|worst| worst.metric),
            Some(compare::StatMetric::Std),
            "{name}: mean should not be the limiting metric"
        );
    }
}

#[test]
fn glare_spread_of_0_049_passes_and_0_051_fails() {
    let case = case::find_case("print_glare_128_4p5").expect("glare case");
    let reference = render(&case, 1);
    let case_limits = limits(&case);
    assert_eq!(case_limits.mean, 0.5);
    assert_eq!(case_limits.std, 0.05);

    let below = with_std_delta(&case, &reference, 0.049);
    let below_report = compare_case(&case, &reference, &below);
    println!(
        "glare spread +0.049: std delta {:.9}, limit {:.3}, passed={}",
        below_report.max_std_delta, case_limits.std, below_report.passed
    );
    assert!((below_report.max_std_delta - 0.049).abs() < 1e-9);
    assert!(below_report.passed, "{:?}", below_report.failure_reasons());

    let above = with_std_delta(&case, &reference, 0.051);
    let above_report = compare_case(&case, &reference, &above);
    println!(
        "glare spread +0.051: std delta {:.9}, limit {:.3}, passed={}",
        above_report.max_std_delta, case_limits.std, above_report.passed
    );
    assert!((above_report.max_std_delta - 0.051).abs() < 1e-9);
    assert!(!above_report.passed);
}

#[test]
fn missing_glare_fails_the_glare_only_case() {
    let case = seeded(
        case::find_case("print_glare_128_4p5").expect("glare case"),
        1,
    );
    let reference = render_unseeded(&case);
    let mut without_glare = case.clone();
    without_glare.params.print_render.glare.active = false;
    let candidate = render_unseeded(&without_glare);
    let report = compare_case(&case, &reference, &candidate);
    println!(
        "missing glare (glare-only): mean delta {:.6}, std delta {:.6}, limits mean {:.3} std {:.3}",
        report.max_mean_delta,
        report.max_std_delta,
        limits(&case).mean,
        limits(&case).std
    );
    assert!(!report.passed);
    assert!(
        report.max_mean_delta > limits(&case).mean,
        "missing glare mean delta {} <= limit {}",
        report.max_mean_delta,
        limits(&case).mean
    );

    // The combined case cannot separate the same change from grain seed
    // variation; this prints the gap that the doc comment explains.
    let combined = seeded(
        case::find_case("grain_glare_all_effects_128_4p5").expect("combined case"),
        1,
    );
    let combined_reference = render_unseeded(&combined);
    let mut combined_without_glare = combined.clone();
    combined_without_glare.params.print_render.glare.active = false;
    let combined_candidate = render_unseeded(&combined_without_glare);
    let combined_report = compare_case(&combined, &combined_reference, &combined_candidate);
    println!(
        "missing glare (combined): mean delta {:.6} against limit {:.3}, std delta {:.6}",
        combined_report.max_mean_delta,
        limits(&combined).mean,
        combined_report.max_std_delta
    );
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
