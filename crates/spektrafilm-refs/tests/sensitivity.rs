#![cfg(feature = "precision-f64")]

//! Manual sensitivity report for the effect cases.
//!
//! Run with:
//! `cargo test -p spektrafilm-refs --features precision-f64 --test sensitivity -- --ignored --nocapture`
//!
//! Each row compares an effect case with a twin that keeps the same input,
//! size, film, print, and film format. Most twins turn every effect off; the
//! random-effect twin keeps the repeatable settings so only grain and glare
//! differ. Pixel cases must reach their per-row 8-bit step target (at least one
//! step, or six for the highlight-boost and +1 EV cases). Statistical cases
//! must exceed a 1.0 8-bit effect-detection threshold in mean or standard
//! deviation; quantiles are printed as diagnostics only. The check command uses
//! separate per-case seed-variation limits.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use spektrafilm_math::precision::to_f64;
use spektrafilm_refs::case::{self, CaseSpec};
use spektrafilm_refs::compare::{self, ImageView};
use spektrafilm_refs::engine;

struct Rendered {
    width: u32,
    height: u32,
    values: Vec<f64>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate is inside the repository")
        .to_path_buf()
}

fn render(case: &CaseSpec, data_dir: &Path) -> Rendered {
    let rendered = engine::render_case(case, data_dir)
        .unwrap_or_else(|error| panic!("rendering {}: {error:#}", case.name));
    Rendered {
        width: rendered.image.width,
        height: rendered.image.height,
        values: rendered
            .image
            .data
            .iter()
            .map(|&value| to_f64(value))
            .collect(),
    }
}

fn view(rendered: &Rendered) -> ImageView<'_> {
    ImageView::new(rendered.width, rendered.height, &rendered.values).expect("valid image")
}

#[test]
#[ignore = "manual sensitivity report"]
fn sensitivity_report() {
    let data_dir = repo_root().join("data");
    let mut rendered: HashMap<&'static str, Rendered> = HashMap::new();

    for name in [
        "flat_018",
        "hard_edge",
        "gradient",
        "scanner_blur_hard_edge",
        "exposure_plus1_gradient",
        "hard_edge_128_4p5",
        "flat_128_4p5",
        "halation_4p5_128",
        "halation_9p0_128",
        "dir_couplers_128_4p5",
        "print_glare_128_4p5",
        "scanner_lens_blur_hard_edge",
        "scanner_unsharp_hard_edge",
        "scanner_blur_hard_edge",
        "enlarger_diffusion_128_4p5",
        "camera_diffusion_128_4p5",
        "camera_lens_blur_128_4p5",
        "highlight_boost_128_4p5",
        "all_effects_128_4p5",
        "grain_flat_128_4p5",
        "grain_glare_all_effects_128_4p5",
    ] {
        let case = case::find_case(name).unwrap_or_else(|| panic!("missing case {name}"));
        rendered.insert(name, render(&case, &data_dir));
    }

    let nine_mm = case::find_case("halation_9p0_128").expect("9 mm halation case");
    let nine_mm_off = render(&case::effects_off_twin(&nine_mm), &data_dir);
    let highlight_boost = case::find_case("highlight_boost_128_4p5").expect("highlight boost case");
    let highlight_boost_off = render(&case::effects_off_twin(&highlight_boost), &data_dir);
    let exposure = case::find_case("exposure_plus1_gradient").expect("exposure case");
    let exposure_off = render(&case::effects_off_twin(&exposure), &data_dir);
    let all_effects = case::find_case("all_effects_128_4p5").expect("combined case");
    let all_effects_off = render(&case::effects_off_twin(&all_effects), &data_dir);
    let mut grain_glare_repeatable =
        case::find_case("grain_glare_all_effects_128_4p5").expect("grain/glare case");
    grain_glare_repeatable.name = "grain_glare_repeatable_twin";
    grain_glare_repeatable.params.film_render.grain.active = false;
    grain_glare_repeatable.params.film_render.glare.active = false;
    grain_glare_repeatable.params.print_render.glare.active = false;
    let grain_glare_repeatable = render(&grain_glare_repeatable, &data_dir);

    let pairs: Vec<(&str, &str, Twin, u8)> = vec![
        (
            "halation_4p5_128",
            "halation_4p5_128",
            Twin::Named("hard_edge_128_4p5"),
            1,
        ),
        (
            "halation_9p0_128",
            "halation_9p0_128",
            Twin::Rendered(&nine_mm_off),
            1,
        ),
        (
            "format_9p0_vs_4p5",
            "halation_9p0_128",
            Twin::Named("halation_4p5_128"),
            1,
        ),
        (
            "dir_couplers_128_4p5",
            "dir_couplers_128_4p5",
            Twin::Named("hard_edge_128_4p5"),
            1,
        ),
        (
            "print_glare_128_4p5",
            "print_glare_128_4p5",
            Twin::Named("flat_128_4p5"),
            1,
        ),
        (
            "scanner_lens_blur_hard_edge",
            "scanner_lens_blur_hard_edge",
            Twin::Named("hard_edge"),
            1,
        ),
        (
            "scanner_unsharp_hard_edge",
            "scanner_unsharp_hard_edge",
            Twin::Named("hard_edge"),
            1,
        ),
        (
            "scanner_blur_hard_edge",
            "scanner_blur_hard_edge",
            Twin::Named("hard_edge"),
            1,
        ),
        (
            "enlarger_diffusion_128_4p5",
            "enlarger_diffusion_128_4p5",
            Twin::Named("hard_edge_128_4p5"),
            1,
        ),
        (
            "camera_diffusion_128_4p5",
            "camera_diffusion_128_4p5",
            Twin::Named("hard_edge_128_4p5"),
            1,
        ),
        (
            "camera_lens_blur_128_4p5",
            "camera_lens_blur_128_4p5",
            Twin::Named("hard_edge_128_4p5"),
            1,
        ),
        (
            "highlight_boost_128_4p5",
            "highlight_boost_128_4p5",
            Twin::Rendered(&highlight_boost_off),
            6,
        ),
        (
            "exposure_plus1_gradient",
            "exposure_plus1_gradient",
            Twin::Rendered(&exposure_off),
            6,
        ),
        (
            "all_effects_128_4p5",
            "all_effects_128_4p5",
            Twin::Rendered(&all_effects_off),
            1,
        ),
        (
            "grain_flat_128_4p5",
            "grain_flat_128_4p5",
            Twin::Named("flat_128_4p5"),
            1,
        ),
        (
            "grain_glare_all_effects_128_4p5",
            "grain_glare_all_effects_128_4p5",
            Twin::Rendered(&grain_glare_repeatable),
            1,
        ),
    ];

    println!("{:<36} {:<28} {:<10} result", "effect case", "twin", "mode");
    let mut failures = Vec::new();
    for (label, effect_name, twin, min_steps) in pairs {
        let effect_case = case::find_case(effect_name).expect("effect case");
        let effect = rendered.get(effect_name).expect("rendered effect");
        let (twin_name, twin_rendered, twin_format) = match &twin {
            Twin::Named(name) => (
                *name,
                rendered.get(name).expect("rendered twin"),
                case::find_case(name)
                    .expect("twin case")
                    .params
                    .camera
                    .film_format_mm,
            ),
            Twin::Rendered(value) => (
                "generated_twin",
                *value,
                effect_case.params.camera.film_format_mm,
            ),
        };
        assert_eq!(effect.width, twin_rendered.width, "{label}");
        assert_eq!(effect.height, twin_rendered.height, "{label}");
        if label != "format_9p0_vs_4p5" {
            assert_eq!(
                effect_case.params.camera.film_format_mm, twin_format,
                "{label} film format"
            );
        }

        match effect_case.mode {
            compare::CompareMode::Pixel => {
                let report =
                    compare::compare_pixels(view(twin_rendered), view(effect), 0, u16::MAX)
                        .expect("compare");
                let target_met = report.metrics.max_8bit_step >= min_steps;
                println!(
                    "{:<36} {:<28} {:<10} max_abs={:.9e} max_8bit_step={} target={} at={}",
                    label,
                    twin_name,
                    "pixel",
                    report.metrics.max_abs_diff,
                    report.metrics.max_8bit_step,
                    min_steps,
                    report
                        .max_8bit_step_location
                        .map(|l| l.to_string())
                        .unwrap_or_else(|| "none".into())
                );
                if !target_met {
                    failures.push(label.to_string());
                }
            }
            compare::CompareMode::Statistical => {
                let report =
                    compare::compare_statistics(view(twin_rendered), view(effect), 1.0, 1.0)
                        .expect("compare");
                let max_mean = report
                    .delta
                    .iter()
                    .map(|d| d.mean.abs())
                    .fold(0.0, f64::max);
                let max_std = report.delta.iter().map(|d| d.std.abs()).fold(0.0, f64::max);
                let max_p01 = report.delta.iter().map(|d| d.p01.abs()).fold(0.0, f64::max);
                let max_p50 = report.delta.iter().map(|d| d.p50.abs()).fold(0.0, f64::max);
                let max_p99 = report.delta.iter().map(|d| d.p99.abs()).fold(0.0, f64::max);
                let target_met = report.max_abs_delta > 1.0;
                println!(
                    "{:<36} {:<28} {:<10} mean={:.6} std={:.6} p01={:.6} p50={:.6} p99={:.6} max={:.6}",
                    label,
                    twin_name,
                    "statistical",
                    max_mean,
                    max_std,
                    max_p01,
                    max_p50,
                    max_p99,
                    report.max_abs_delta
                );
                if !target_met {
                    failures.push(label.to_string());
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "sensitivity targets not met: {failures:?}"
    );
}

enum Twin<'a> {
    Named(&'static str),
    Rendered(&'a Rendered),
}
