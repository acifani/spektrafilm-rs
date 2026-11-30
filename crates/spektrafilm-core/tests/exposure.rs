//! Changing only the film or print exposure gives the same pipeline as building
//! a new one.

use std::path::Path;

use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_gpu::cpu_backend::CpuBackend;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

/// Up, down past zero, and back to zero.
const EVS: [f32; 3] = [1.5, -2.0, 0.0];

/// `normalize_print_exposure` and `print_exposure_compensation`.
type Modes<'a> = &'a [(bool, bool)];
const ON_AND_OFF: Modes<'static> = &[(true, true), (true, false)];

fn build(film: &str, print: &str, params: &RuntimeParams) -> Pipeline {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let film = load_profile_by_name(&data, film).unwrap();
    let print = load_profile_by_name(&data, print).unwrap();
    Pipeline::new_with_spectral(film, print, params.clone(), &data).unwrap()
}

fn image() -> ImageBuf {
    let values = [
        0.01, 0.18, 0.9, 0.5, 0.1, 0.3, 0.18, 0.18, 0.18, 0.8, 0.7, 0.05,
    ];
    ImageBuf::from_data(4, 1, values.map(from_f64).to_vec())
}

fn bits(values: impl IntoIterator<Item = f64>) -> Vec<u64> {
    values.into_iter().map(f64::to_bits).collect()
}

fn pixels(pipeline: &Pipeline) -> Vec<u64> {
    let rendered = pipeline.process(image(), &CpuBackend);
    bits(rendered.data.into_iter().map(to_f64))
}

/// Besides the pixels, compare everything that setup calculates except the
/// output gamut table. Changing the exposure keeps that table.
fn assert_same(changed: &Pipeline, fresh: &Pipeline, case: &str) {
    let json = |pipeline: &Pipeline| serde_json::to_string(&pipeline.params).unwrap();
    let lut = |pipeline: &Pipeline| pipeline.tc_lut().map(|lut| bits(lut.data.iter().copied()));
    let light = |pipeline: &Pipeline| bits(pipeline.print_illuminant_slice().iter().copied());
    assert_eq!(json(changed), json(fresh), "{case}");
    assert_eq!(
        changed.print_exposure_factor().to_bits(),
        fresh.print_exposure_factor().to_bits(),
        "{case}"
    );
    assert_eq!(
        bits(changed.preflash_raw()),
        bits(fresh.preflash_raw()),
        "{case}"
    );
    assert_eq!(light(changed), light(fresh), "{case}");
    assert!(
        lut(changed) == lut(fresh),
        "{case}: different exposure table"
    );
    assert_eq!(pixels(changed), pixels(fresh), "{case}");
}

/// Check every EV in each mode.
fn check(film: &str, print: &str, modes: Modes<'_>, change: impl Fn(&mut RuntimeParams)) {
    for &(normalize, compensate) in modes {
        let mut params = RuntimeParams::default();
        params.film_render.grain.active = false;
        // These corrections also use the print exposure factor.
        params.scanner.white_correction = true;
        params.scanner.black_correction = true;
        params.enlarger.preflash_exposure = 0.02;
        change(&mut params);
        params.enlarger.normalize_print_exposure = normalize;
        params.enlarger.print_exposure_compensation = compensate;

        let mut changed = build(film, print, &params);
        for ev in EVS {
            let case = format!("{film} on {print}, {normalize}, {compensate}, {ev} EV");
            params.camera.exposure_compensation_ev = ev;
            let fresh = build(film, print, &params);

            // The comparison at the end must fail if anything is out of date:
            // the setting, the print exposure factor, or only the factor.
            assert_ne!(pixels(&changed), pixels(&fresh), "{case}");
            assert_eq!(
                changed.print_exposure_factor() != fresh.print_exposure_factor(),
                compensate,
                "{case}"
            );
            if compensate && !params.io.scan_film {
                let old_factor = changed.clone().with_params(fresh.params.clone());
                assert_ne!(pixels(&old_factor), pixels(&fresh), "{case}");
            }

            changed.set_exposure_compensation(ev);
            assert_same(&changed, &fresh, &case);
        }
    }
}

#[test]
fn negative_film_print() {
    let modes = [ON_AND_OFF, &[(false, true), (false, false)]].concat();
    check("kodak_gold_200", "kodak_portra_endura", &modes, |_| {});
}

#[test]
fn negative_film_scan() {
    check("kodak_gold_200", "kodak_gold_200", ON_AND_OFF, |params| {
        params.io.scan_film = true;
    });
}

#[test]
fn slide_film_scan() {
    check(
        "fujifilm_provia_100f",
        "fujifilm_provia_100f",
        ON_AND_OFF,
        |params| {
            params.io.scan_film = true;
        },
    );
}

#[test]
fn black_and_white_film_print() {
    check("kodak_doublex", "kodak_2302", ON_AND_OFF, |_| {});
}

#[test]
fn other_upsampling_methods() {
    for method in ["arctic2026alpha02", "mallett2019"] {
        check(
            "kodak_gold_200",
            "kodak_portra_endura",
            ON_AND_OFF,
            |params| {
                params.settings.rgb_to_raw_method = method.into();
            },
        );
    }
}

#[test]
fn pipeline_without_spectral_data() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let film = load_profile_by_name(&data, "kodak_gold_200").unwrap();
    let print = load_profile_by_name(&data, "kodak_portra_endura").unwrap();
    let mut params = RuntimeParams::default();
    params.film_render.grain.active = false;
    let mut changed = Pipeline::new(film.clone(), print.clone(), params.clone());
    changed.set_exposure_compensation(1.5);
    params.camera.exposure_compensation_ev = 1.5;
    let fresh = Pipeline::new(film, print, params);
    assert_eq!(
        changed.print_exposure_factor(),
        fresh.print_exposure_factor()
    );
    assert_eq!(pixels(&changed), pixels(&fresh));
}

#[test]
fn print_exposure_changes_match_a_new_pipeline() {
    type Change = fn(&mut RuntimeParams);
    let cases: [(&str, &str, Change); 3] = [
        ("kodak_gold_200", "kodak_portra_endura", |_| {}),
        ("kodak_gold_200", "kodak_portra_endura", |params| {
            params.enlarger.normalize_print_exposure = false;
            params.enlarger.print_exposure_compensation = false;
            params.enlarger.diffusion_filter.active = true;
        }),
        ("kodak_doublex", "kodak_2302", |_| {}),
    ];
    for (film, print, change) in cases {
        let mut params = RuntimeParams::default();
        params.film_render.grain.active = false;
        params.scanner.white_correction = true;
        params.scanner.black_correction = true;
        params.enlarger.preflash_exposure = 0.02;
        change(&mut params);
        let mut changed = build(film, print, &params);
        // The film exposure changes too, so this also checks both setters.
        for (exposure, ev) in [(0.5, 0.0), (2.0, 1.0), (1.0, 1.0)] {
            let case = format!("{film} on {print}, print exposure {exposure}, {ev} EV");
            params.enlarger.print_exposure = exposure;
            params.camera.exposure_compensation_ev = ev;
            let fresh = build(film, print, &params);

            changed.set_exposure_compensation(ev);
            assert_ne!(pixels(&changed), pixels(&fresh), "{case}");
            changed.set_print_exposure(exposure);
            assert_same(&changed, &fresh, &case);
        }
    }
}
