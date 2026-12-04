#![cfg(all(
    feature = "precision-f64",
    feature = "gpu-tests",
    not(target_family = "wasm")
))]

//! Render the approved engine cases with the GPU backend and record how far
//! their preview is from the native f64 reference.
//!
//! These checks need a GPU adapter. A software adapter is enough. They do not
//! apply the A5 limits yet: ticket 14 records the differences first. Pixel
//! cases print the A5 step that applies and whether the case meets it.

use std::path::Path;

use spektrafilm_gpu::cpu_backend::CpuBackend;
use spektrafilm_gpu::test_support::{device, read_preview};
use spektrafilm_gpu::wgpu_backend::WgpuBackend;
use spektrafilm_refs::case;
use spektrafilm_refs::compare::{self, CompareMode, ImageView};
use spektrafilm_refs::engine;
use spektrafilm_refs::manifest::Manifest;
use spektrafilm_refs::refs_file;

fn bytes_to_values(bytes: &[u8]) -> Vec<f64> {
    bytes.iter().map(|byte| f64::from(*byte) / 255.0).collect()
}

/// Render one case to a preview texture and return its RGB bytes.
fn render_preview(case: &case::CaseSpec, data: &Path) -> Vec<u8> {
    let pipeline = engine::build_pipeline(case, data).expect("build the case pipeline");
    let (device, queue) = device(case.width, case.height);
    let backend = WgpuBackend::from_device(device.clone(), queue.clone());
    let mut preview = None;
    let pending = pipeline
        .film_chain(&case::input_image(case), |chain| {
            backend.start_preview(chain, &mut preview)
        })
        .expect("start the film chain")
        .expect("start the preview");
    pollster::block_on(pending.finish()).expect("finish the preview");
    read_preview(&device, &queue, preview.as_ref().expect("preview texture"))
}

fn effects_on(case: &case::CaseSpec) -> bool {
    let params = &case.params;
    params.film_render.grain.active
        || params.film_render.halation.active
        || params.film_render.dir_couplers.active
        || params.film_render.glare.active
        || params.print_render.glare.active
        || params.scanner.unsharp_mask != [0.0, 0.0]
}

#[test]
fn gpu_preview_matches_the_approved_references() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let references = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../references");
    let manifest = Manifest::read(&references.join("manifest.json")).expect("read the manifest");
    let expected = manifest
        .cases
        .iter()
        .filter(|entry| references.join(&entry.file).is_file())
        .count();
    let mut checked = 0;
    let mut worst = (0u8, String::new());

    for entry in &manifest.cases {
        let reference_path = references.join(&entry.file);
        if !reference_path.is_file() {
            println!("{}: skipped, no saved reference file", entry.name);
            continue;
        }
        let Some(case) = case::find_case(&entry.name) else {
            panic!("{} is in the manifest but not in this build", entry.name);
        };
        let reference = refs_file::read(&reference_path, entry.width, entry.height)
            .expect("read the reference");
        let candidate = bytes_to_values(&render_preview(&case, &data));
        let reference = ImageView::new(entry.width, entry.height, &reference).expect("reference");
        let candidate = ImageView::new(entry.width, entry.height, &candidate).expect("candidate");
        match entry.mode {
            CompareMode::Pixel => {
                let allowed = if effects_on(&case) { 2 } else { 1 };
                let report = compare::compare_pixels(reference, candidate, allowed, u16::MAX)
                    .expect("compare the images");
                println!(
                    "{}: max_8bit_step={} allowed={} a5={} mean_abs={:.6} matching={:.4}",
                    entry.name,
                    report.metrics.max_8bit_step,
                    allowed,
                    if report.passed { "pass" } else { "fail" },
                    report.metrics.mean_abs_diff,
                    report.metrics.matching_share
                );
                if report.metrics.max_8bit_step > worst.0 {
                    worst = (report.metrics.max_8bit_step, entry.name.clone());
                }
                // A gross rendering error, not the A5 limit, which is printed
                // above and left open.
                assert!(
                    report.metrics.matching_share > 0.5,
                    "{} matches only {:.4} of the reference values",
                    entry.name,
                    report.metrics.matching_share
                );
            }
            CompareMode::Statistical => {
                let mean = entry.stat_mean_limit.expect("statistical mean limit");
                let std = entry.stat_std_limit.expect("statistical std limit");
                let report = compare::compare_statistics(reference, candidate, mean, std)
                    .expect("compare the statistics");
                println!(
                    "{}: statistical a4={} max_mean_delta={:.6} max_std_delta={:.6}",
                    entry.name,
                    if report.passed { "pass" } else { "fail" },
                    report.max_mean_delta,
                    report.max_std_delta
                );
            }
        }
        checked += 1;
    }
    assert_eq!(checked, expected, "every saved reference must run");
    println!("worst pixel case: {} at {} steps", worst.1, worst.0);
}

#[test]
fn gpu_preview_matches_photo_sized_cases() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    for name in [
        "photo_flat",
        "photo_gradient",
        "photo_hard_edge",
        "photo_highlight_patches",
        "photo_saturated_patches",
    ] {
        let case = case::find_case(name).expect("photo case");
        compare_with_cpu(&case, &data, false);
    }
    let mut halation = case::find_case("photo_hard_edge").expect("photo_hard_edge");
    halation.params.film_render.halation.active = true;
    compare_with_cpu(&halation, &data, true);
}

fn compare_with_cpu(case: &case::CaseSpec, data: &Path, halation: bool) {
    let pipeline = engine::build_pipeline(case, data).expect("build the case pipeline");
    let input = case::input_image(case);
    let cpu = pipeline.process(input.clone(), &CpuBackend);
    let candidate = bytes_to_values(&render_preview(case, data));
    let report = compare::compare_pixels(
        ImageView::new(case.width, case.height, &cpu.data).expect("CPU view"),
        ImageView::new(case.width, case.height, &candidate).expect("GPU view"),
        16,
        u16::MAX,
    )
    .expect("compare the images");
    println!(
        "{} {}x{}: max_8bit_step={} mean_abs={:.6} matching={:.4}",
        if halation {
            "photo-sized halation"
        } else {
            case.name
        },
        case.width,
        case.height,
        report.metrics.max_8bit_step,
        report.metrics.mean_abs_diff,
        report.metrics.matching_share
    );
    // A gross rendering error, not the A5 limit.
    assert!(
        report.metrics.matching_share > 0.5,
        "{} matches only {:.4} of the CPU values",
        case.name,
        report.metrics.matching_share
    );
}
