//! The small engine cases rendered for reference images.
//!
//! Every case builds decoded linear sRGB input in memory. No file, decoder, or
//! RAW reader is involved. Cases cover colour and black-and-white stock, print
//! and film-scan paths, each repeatable effect, a hard edge, film format, and
//! grain as a statistical case.

use anyhow::{Result, bail};
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;

use crate::compare::CompareMode;

pub const WIDTH: u32 = 16;
pub const HEIGHT: u32 = 16;

pub const GOLD_200: &str = "kodak_gold_200";
pub const PORTRA_ENDURA: &str = "kodak_portra_endura";
pub const DOUBLE_X: &str = "kodak_doublex";
pub const KODAK_2302: &str = "kodak_2302";

/// Input pattern built in code.
#[derive(Debug, Clone, Copy)]
pub enum Pattern {
    Flat(f64),
    Gradient,
    HardEdge,
    HighlightPatches,
    SaturatedPatches,
}

/// One engine case and the settings that define it.
#[derive(Debug, Clone)]
pub struct CaseSpec {
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    pub film: &'static str,
    pub print: &'static str,
    pub scan_film: bool,
    pub mode: CompareMode,
    pub pattern: Pattern,
    pub params: RuntimeParams,
}

impl CaseSpec {
    pub fn file_name(&self) -> String {
        format!("{}.f64", self.name)
    }
}

/// All cases in a stable order.
pub fn all_cases() -> Vec<CaseSpec> {
    vec![
        make_case(
            "flat_018",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Flat(0.18),
            CompareMode::Pixel,
            |_| {},
        ),
        make_case(
            "gradient",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Gradient,
            CompareMode::Pixel,
            |_| {},
        ),
        make_case(
            "hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |_| {},
        ),
        make_case(
            "highlight_patches",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HighlightPatches,
            CompareMode::Pixel,
            |_| {},
        ),
        make_case(
            "saturated_patches",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::SaturatedPatches,
            CompareMode::Pixel,
            |_| {},
        ),
        make_case(
            "scan_film_flat",
            GOLD_200,
            GOLD_200,
            Pattern::Flat(0.18),
            CompareMode::Pixel,
            |params| params.io.scan_film = true,
        ),
        make_case(
            "bw_flat",
            DOUBLE_X,
            KODAK_2302,
            Pattern::Flat(0.18),
            CompareMode::Pixel,
            |_| {},
        ),
        make_case(
            "halation_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| params.film_render.halation.active = true,
        ),
        make_case(
            "dir_couplers_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| params.film_render.dir_couplers.active = true,
        ),
        make_case(
            "print_glare_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Statistical,
            |params| params.print_render.glare.active = true,
        ),
        make_case(
            "scanner_blur_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                params.scanner.lens_blur = 1.0;
                params.scanner.unsharp_mask = [0.7, 0.7];
            },
        ),
        make_case(
            "enlarger_diffusion_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| params.enlarger.diffusion_filter.active = true,
        ),
        make_case(
            "exposure_plus1_flat",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Flat(0.18),
            CompareMode::Pixel,
            |params| params.camera.exposure_compensation_ev = 1.0,
        ),
        make_case(
            "format_6x7_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| params.camera.film_format_mm = 70.0,
        ),
        make_case(
            "all_effects_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            all_repeatable_effects,
        ),
        make_case(
            "grain_flat",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Flat(0.18),
            CompareMode::Statistical,
            |params| params.film_render.grain.active = true,
        ),
        make_case(
            "grain_all_effects_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Statistical,
            |params| {
                all_repeatable_effects(params);
                params.film_render.grain.active = true;
                params.print_render.glare.active = true;
            },
        ),
    ]
}

/// Select cases by name in canonical order.
///
/// An empty selection means every case. Unknown names are an error.
pub fn select_cases(names: &[String]) -> Result<Vec<CaseSpec>> {
    let available = all_cases();
    if names.is_empty() {
        return Ok(available);
    }
    let mut selected = Vec::new();
    for case in available {
        if names.iter().any(|name| name == case.name) {
            selected.push(case);
        }
    }
    for name in names {
        if !selected.iter().any(|case| case.name == name) {
            bail!(
                "unknown case {name:?}; available cases: {}",
                all_cases()
                    .iter()
                    .map(|case| case.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    Ok(selected)
}

pub fn find_case(name: &str) -> Option<CaseSpec> {
    all_cases().into_iter().find(|case| case.name == name)
}

/// Build the decoded linear-sRGB input for a case.
pub fn input_image(case: &CaseSpec) -> ImageBuf {
    let width = case.width;
    let height = case.height;
    let mut data = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for y in 0..height {
        for x in 0..width {
            let rgb = match case.pattern {
                Pattern::Flat(value) => [value, value, value],
                Pattern::Gradient => {
                    let t = x as f64 / (width.max(2) - 1) as f64;
                    [t, t, t]
                }
                Pattern::HardEdge => {
                    if x < width / 2 {
                        [0.05, 0.05, 0.05]
                    } else {
                        [0.9, 0.9, 0.9]
                    }
                }
                Pattern::HighlightPatches => {
                    let value = match (x < width / 2, y < height / 2) {
                        (true, true) => 0.0,
                        (false, true) => 0.5,
                        (true, false) => 0.9,
                        (false, false) => 1.5,
                    };
                    [value, value, value]
                }
                Pattern::SaturatedPatches => match (x < width / 2, y < height / 2) {
                    (true, true) => [1.0, 0.0, 0.0],
                    (false, true) => [0.0, 1.0, 0.0],
                    (true, false) => [0.0, 0.0, 1.0],
                    (false, false) => [1.0, 1.0, 0.0],
                },
            };
            data.extend(rgb.into_iter().map(from_f64));
        }
    }
    ImageBuf::from_data(width, height, data)
}

fn make_case(
    name: &'static str,
    film: &'static str,
    print: &'static str,
    pattern: Pattern,
    mode: CompareMode,
    configure: fn(&mut RuntimeParams),
) -> CaseSpec {
    let mut params = base_params();
    configure(&mut params);
    let scan_film = params.io.scan_film;
    CaseSpec {
        name,
        width: WIDTH,
        height: HEIGHT,
        film,
        print,
        scan_film,
        mode,
        pattern,
        params,
    }
}

/// Settings shared by every case: decoded linear sRGB in, sRGB out, no auto
/// exposure, and no effects unless the case enables one.
pub fn base_params() -> RuntimeParams {
    let mut params = RuntimeParams::default();
    params.io.input_color_space = "sRGB".to_string();
    params.io.input_cctf_decoding = false;
    params.io.output_color_space = "sRGB".to_string();
    params.io.output_cctf_encoding = true;
    params.io.upscale_factor = 1.0;
    params.camera.auto_exposure = false;
    params.camera.exposure_compensation_ev = 0.0;
    params.camera.lens_blur_um = 0.0;
    effects_off(&mut params);
    params
}

fn effects_off(params: &mut RuntimeParams) {
    params.film_render.grain.active = false;
    params.film_render.halation.active = false;
    params.film_render.halation.boost_ev = 0.0;
    params.film_render.dir_couplers.active = false;
    params.film_render.glare.active = false;
    params.print_render.glare.active = false;
    params.camera.diffusion_filter.active = false;
    params.enlarger.diffusion_filter.active = false;
    params.scanner.lens_blur = 0.0;
    params.scanner.unsharp_mask = [0.0, 0.0];
}

fn all_repeatable_effects(params: &mut RuntimeParams) {
    params.film_render.halation.active = true;
    params.film_render.dir_couplers.active = true;
    params.enlarger.diffusion_filter.active = true;
    params.scanner.lens_blur = 1.0;
    params.scanner.unsharp_mask = [0.7, 0.7];
    params.camera.exposure_compensation_ev = 1.0;
    params.camera.film_format_mm = 70.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cases_have_unique_names_and_expected_coverage() {
        let cases = all_cases();
        assert_eq!(cases.len(), 17);
        let mut names: Vec<&str> = cases.iter().map(|case| case.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), cases.len());
        assert!(cases.iter().any(|case| case.scan_film));
        assert!(cases.iter().any(|case| case.film == DOUBLE_X));
        assert!(
            cases
                .iter()
                .any(|case| case.params.film_render.grain.active)
        );
        assert_eq!(
            cases
                .iter()
                .filter(|case| case.mode == CompareMode::Statistical)
                .count(),
            3
        );
    }

    #[test]
    fn base_params_disable_every_effect() {
        let params = base_params();
        assert!(!params.film_render.grain.active);
        assert!(!params.film_render.halation.active);
        assert_eq!(params.film_render.halation.boost_ev, 0.0);
        assert!(!params.film_render.dir_couplers.active);
        assert!(!params.film_render.glare.active);
        assert!(!params.print_render.glare.active);
        assert!(!params.camera.diffusion_filter.active);
        assert!(!params.enlarger.diffusion_filter.active);
        assert_eq!(params.scanner.lens_blur, 0.0);
        assert_eq!(params.scanner.unsharp_mask, [0.0, 0.0]);
        assert!(!params.camera.auto_exposure);
        assert_eq!(params.camera.exposure_compensation_ev, 0.0);
        assert_eq!(params.io.input_color_space, "sRGB");
        assert!(!params.io.input_cctf_decoding);
        assert_eq!(params.io.upscale_factor, 1.0);
        assert_eq!(params.io.output_gamut_compress.algorithm, "cam16ucs");
    }

    #[test]
    fn statistical_cases_are_grain_and_glare() {
        let cases = all_cases();
        let statistical: Vec<&str> = cases
            .iter()
            .filter(|case| case.mode == CompareMode::Statistical)
            .map(|case| case.name)
            .collect();
        assert_eq!(
            statistical,
            vec![
                "print_glare_hard_edge",
                "grain_flat",
                "grain_all_effects_hard_edge"
            ]
        );
    }

    #[test]
    fn repeatable_combined_case_excludes_random_effects() {
        let case = find_case("all_effects_hard_edge").expect("combined case");
        let params = &case.params;
        assert!(params.film_render.halation.active);
        assert!(params.film_render.dir_couplers.active);
        assert!(params.enlarger.diffusion_filter.active);
        assert_eq!(params.scanner.lens_blur, 1.0);
        assert_eq!(params.scanner.unsharp_mask, [0.7, 0.7]);
        assert_eq!(params.camera.exposure_compensation_ev, 1.0);
        assert_eq!(params.camera.film_format_mm, 70.0);
        assert!(!params.film_render.grain.active);
        assert!(!params.film_render.glare.active);
        assert!(!params.print_render.glare.active);
    }

    #[test]
    fn inputs_are_built_without_a_decoder() {
        let case = find_case("hard_edge").expect("hard edge case");
        let image = input_image(&case);
        assert_eq!(image.width, WIDTH);
        assert_eq!(image.height, HEIGHT);
        assert_eq!(image.data.len(), (WIDTH * HEIGHT * 3) as usize);
        assert!(image.data.iter().all(|value| value.is_finite()));
        assert_ne!(image.get(0, 0), image.get(WIDTH - 1, 0));
    }

    #[test]
    fn selection_keeps_canonical_order_and_rejects_unknown_names() {
        let selected =
            select_cases(&["hard_edge".to_string(), "flat_018".to_string()]).expect("known cases");
        assert_eq!(selected[0].name, "flat_018");
        assert_eq!(selected[1].name, "hard_edge");
        assert!(select_cases(&["missing".to_string()]).is_err());
    }
}
