//! `Pipeline::film_chain` refuses settings and profile values that the engine
//! would otherwise replace or ignore. This test needs no GPU.

use std::path::{Path, PathBuf};

use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn build(film: &str, print: &str, params: RuntimeParams) -> Pipeline {
    let film = load_profile_by_name(&data(), film).unwrap();
    let print = load_profile_by_name(&data(), print).unwrap();
    Pipeline::new_with_spectral(film, print, params, &data()).unwrap()
}

/// Quick to build, because it needs no color table.
fn mallett() -> RuntimeParams {
    let mut params = RuntimeParams::default();
    params.settings.rgb_to_raw_method = "mallett2019".into();
    params
}

fn film_chain(pipeline: &Pipeline) -> Result<(), String> {
    let image = ImageBuf::from_data(4, 2, vec![from_f64(0.18); 24]);
    pipeline.film_chain(&image, |_| ())
}

#[track_caller]
fn assert_names(pipeline: &Pipeline, name: &str) {
    let error = film_chain(pipeline).expect_err(name);
    assert!(error.contains(name), "expected {name}, got: {error}");
}

#[test]
fn default_settings_and_a_film_scan_are_accepted() {
    let mut params = mallett();
    film_chain(&build(
        "kodak_portra_400",
        "kodak_portra_endura",
        params.clone(),
    ))
    .unwrap();
    params.io.scan_film = true;
    film_chain(&build("kodak_portra_400", "kodak_portra_endura", params)).unwrap();
}

#[test]
fn settings_that_would_be_replaced_or_ignored_are_errors() {
    type Change = fn(&mut RuntimeParams);
    let changes: [(&str, Change); 24] = [
        ("io.input_color_space", |p| {
            p.io.input_color_space = "x".into()
        }),
        ("io.output_color_space", |p| {
            p.io.output_color_space = "x".into()
        }),
        ("enlarger.illuminant", |p| {
            p.enlarger.illuminant = "x".into()
        }),
        ("camera.auto_exposure_method", |p| {
            p.camera.auto_exposure_method = "x".into()
        }),
        ("camera.diffusion_filter", |p| {
            p.camera.diffusion_filter.active = true;
            p.camera.diffusion_filter.filter_family = "x".into();
        }),
        ("enlarger.diffusion_filter", |p| {
            p.enlarger.diffusion_filter.active = true;
            p.enlarger.diffusion_filter.filter_family = "x".into();
        }),
        ("io.output_gamut_compress", |p| {
            p.io.output_gamut_compress.algorithm = "jzazbz".into()
        }),
        ("io.output_gamut_compress", |p| {
            p.io.output_color_space = "ProPhoto RGB".into()
        }),
        ("density curves", |p| {
            p.print_render.density_curves_morph.active = true;
            p.print_render.density_curves_morph.gamma_factor = 0.0;
        }),
        ("io.upscale_factor", |p| p.io.upscale_factor = 0.0),
        ("camera.film_format_mm", |p| p.camera.film_format_mm = 0.0),
        ("scanner lens blur", |p| p.scanner.lens_blur = 90.0),
        ("unsharp mask blur", |p| {
            p.scanner.unsharp_mask = [f32::INFINITY, 1.0]
        }),
        ("camera.filter_uv", |p| p.camera.filter_uv[0] = 1.0),
        ("camera.filter_ir", |p| p.camera.filter_ir[0] = 1.0),
        ("enlarger.lens_blur", |p| p.enlarger.lens_blur = 1.0),
        ("grain.sublayers_active", |p| {
            p.film_render.grain.sublayers_active = false
        }),
        ("grain.agx_particle_scale_layers", |p| {
            p.film_render.grain.agx_particle_scale_layers[0] = 9.0
        }),
        ("grain.blur_dye_clouds_um", |p| {
            p.film_render.grain.blur_dye_clouds_um = 9.0
        }),
        ("grain.micro_structure", |p| {
            p.film_render.grain.micro_structure[0] = 9.0
        }),
        ("io.crop", |p| p.io.crop = true),
        ("io.input_cctf_decoding", |p| {
            p.io.input_cctf_decoding = true
        }),
        ("adaptation_surface", |p| {
            p.settings.apply_hanatos2025_adaptation_surface = true
        }),
        ("spectral_gaussian_blur", |p| {
            p.settings.spectral_gaussian_blur = 1.0
        }),
    ];
    let pipeline = build("kodak_portra_400", "kodak_portra_endura", mallett());
    for (name, change) in changes {
        let mut params = pipeline.params.clone();
        change(&mut params);
        assert_names(&pipeline.clone().with_params(params), name);
    }
}

/// The engine does not have these illuminants, so it would use D55 or D50.
#[test]
fn profiles_with_an_unknown_illuminant_are_errors() {
    for film in ["kodak_vision3_200t", "kodak_vision3_500t"] {
        assert_names(
            &build(film, "kodak_portra_endura", mallett()),
            "reference_illuminant: \"T\"",
        );
    }
    for print in ["kodak_2383", "kodak_2393"] {
        let mut params = mallett();
        assert_names(
            &build("kodak_portra_400", print, params.clone()),
            "viewing_illuminant: \"K75P\"",
        );
        // A film scan does not use the paper.
        params.io.scan_film = true;
        film_chain(&build("kodak_portra_400", print, params)).unwrap();
    }
}

#[test]
fn missing_print_filter_data_is_an_error_unless_it_is_turned_off() {
    let (film, print) = ("kodak_doublex", "kodak_portra_endura");
    let mut params = mallett();
    assert_names(
        &build(film, print, params.clone()),
        "neutral_print_filters_from_database",
    );
    params.settings.neutral_print_filters_from_database = false;
    film_chain(&build(film, print, params)).unwrap();
}

#[test]
fn a_pipeline_without_spectral_data_is_an_error() {
    let full = build("kodak_portra_400", "kodak_portra_endura", mallett());
    let bare = Pipeline::new(full.film, full.print, full.params);
    assert_names(&bare, "new_with_spectral");
}
