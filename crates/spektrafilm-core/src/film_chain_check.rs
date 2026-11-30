//! Finds settings that the engine would ignore or replace without saying so.
//!
//! `Pipeline::process` accepts these settings, and uses a default in their
//! place or leaves them out. `Pipeline::film_chain` returns an error instead.

use crate::params::RuntimeParams;
use crate::profile::Profile;
use crate::stages::filming::AUTO_EXPOSURE_METHODS;

const COLOR_SPACES: [&str; 6] = [
    "sRGB",
    "ProPhoto RGB",
    "Rec. 2020",
    "Rec2020",
    "ITU-R BT.2020",
    "ACES2065-1",
];

/// The illuminants for film exposure and for viewing.
const ILLUMINANTS: [&str; 3] = ["D50", "D55", "D65"];

/// Return an error that names the first such setting. This also checks the
/// illuminants in the film and paper profiles.
pub(crate) fn check(film: &Profile, print: &Profile, params: &RuntimeParams) -> Result<(), String> {
    for (setting, value) in [
        ("io.input_color_space", &params.io.input_color_space),
        ("io.output_color_space", &params.io.output_color_space),
    ] {
        known("color space", setting, value, &COLOR_SPACES)?;
    }
    known(
        "illuminant",
        "the film's reference_illuminant",
        &film.info.reference_illuminant,
        &ILLUMINANTS,
    )?;
    let scanned = if params.io.scan_film { film } else { print };
    known(
        "illuminant",
        "the scanned film or paper's viewing_illuminant",
        &scanned.info.viewing_illuminant,
        &ILLUMINANTS,
    )?;
    if params.camera.auto_exposure {
        known(
            "metering method",
            "camera.auto_exposure_method",
            &params.camera.auto_exposure_method,
            &AUTO_EXPOSURE_METHODS,
        )?;
    }

    let mut filters = vec![("camera", &params.camera.diffusion_filter)];
    if !params.io.scan_film {
        known(
            "illuminant",
            "enlarger.illuminant",
            &params.enlarger.illuminant,
            &["TH-KG3", "D50", "D55", "D65"],
        )?;
        filters.push(("enlarger", &params.enlarger.diffusion_filter));
        let corrected = params.scanner.white_correction || params.scanner.black_correction;
        if corrected && !print.is_negative() {
            return Err(
                "the scanner's white and black correction does not support positive paper".into(),
            );
        }
    }
    for (stage, filter) in filters {
        let family = &filter.filter_family;
        if filter.active && !spektrafilm_model::diffusion::is_filter_family(family) {
            return Err(format!(
                "unsupported diffusion filter in {stage}.diffusion_filter.filter_family: {family:?}"
            ));
        }
    }

    for (setting, value) in [
        ("io.upscale_factor", params.io.upscale_factor),
        ("camera.film_format_mm", params.camera.film_format_mm),
    ] {
        if !value.is_finite() || value <= 0.0 {
            return Err(format!("{setting} must be more than 0, not {value}"));
        }
    }

    // The engine reads none of these. A value that is not the default would
    // look as if it had an effect.
    let default = RuntimeParams::default();
    let (grain, default_grain) = (&params.film_render.grain, &default.film_render.grain);
    let unused = [
        (
            "camera.filter_uv",
            params.camera.filter_uv != default.camera.filter_uv,
        ),
        (
            "camera.filter_ir",
            params.camera.filter_ir != default.camera.filter_ir,
        ),
        (
            "enlarger.lens_blur",
            params.enlarger.lens_blur != default.enlarger.lens_blur,
        ),
        (
            "film_render.grain.sublayers_active",
            grain.sublayers_active != default_grain.sublayers_active,
        ),
        (
            "film_render.grain.agx_particle_scale_layers",
            grain.agx_particle_scale_layers != default_grain.agx_particle_scale_layers,
        ),
        (
            "film_render.grain.blur_dye_clouds_um",
            grain.blur_dye_clouds_um != default_grain.blur_dye_clouds_um,
        ),
        (
            "film_render.grain.micro_structure",
            grain.micro_structure != default_grain.micro_structure,
        ),
        ("io.crop", params.io.crop),
        ("io.input_cctf_decoding", params.io.input_cctf_decoding),
        (
            "settings.apply_hanatos2025_adaptation_surface",
            params.settings.apply_hanatos2025_adaptation_surface,
        ),
        (
            "settings.spectral_gaussian_blur",
            params.settings.spectral_gaussian_blur != default.settings.spectral_gaussian_blur,
        ),
    ];
    match unused.iter().find(|(_, changed)| *changed) {
        Some((setting, _)) => Err(format!("the film engine does not support {setting} yet")),
        None => Ok(()),
    }
}

fn known(kind: &str, setting: &str, value: &str, values: &[&str]) -> Result<(), String> {
    if values.contains(&value) {
        Ok(())
    } else {
        Err(format!("unsupported {kind} in {setting}: {value:?}"))
    }
}
