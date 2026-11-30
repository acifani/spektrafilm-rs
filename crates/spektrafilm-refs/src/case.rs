//! The engine cases rendered for reference images.
//!
//! Every case builds decoded linear sRGB input in memory. No file, decoder, or
//! RAW reader is involved. Basic color and black-and-white cases stay at 16x16.
//! Spatial effects use 128x128 input at a 4.5 mm film format (Minox), so one
//! pixel is about 35 um and the um-scale kernels span several pixels. The photo
//! tier repeats the color patterns at 2048x1365, so the approved set also covers
//! effects at export scale.
//!
//! Each effect case is paired with a sensitivity twin that keeps the same input,
//! size, film, print, and film format. Most twins turn every effect off; the
//! random-effect twin keeps the repeatable settings so only grain and glare
//! differ. The sensitivity test in `tests/sensitivity.rs` renders those twins
//! and proves that every effect is measurable.
//!
//! The engine default RNG seeds are grain 0 and glare 42. `CaseSpec::grain_seed`
//! and `CaseSpec::glare_seed` return the effective values, and the manifest
//! records them even when the serialized params omit the defaults.

use anyhow::{Result, bail};
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;

use crate::compare::CompareMode;

pub const WIDTH: u32 = 16;
pub const HEIGHT: u32 = 16;

/// Spatial-effect cases use a larger input so um-scale kernels are visible.
pub const LARGE_WIDTH: u32 = 128;
pub const LARGE_HEIGHT: u32 = 128;

/// Photo-sized cases repeat the color patterns over a full frame.
///
/// A photo-sized f64 render is too slow to repeat for every change, so the
/// approved-reference check hashes these files and renders only the small
/// cases. The photo tier still proves that the same patterns hold at export
/// scale when the set is generated.
pub const PHOTO_WIDTH: u32 = 2048;
pub const PHOTO_HEIGHT: u32 = 1365;

/// Minox film format. At 128x128, one pixel is about 35 um.
pub const MINOX_FORMAT_MM: f32 = 4.5;
/// A second small format for the film-format sensitivity pair.
pub const NINE_MM_FORMAT_MM: f32 = 9.0;

/// Test-only grain setting: fewer, larger grains so the effect is measurable.
pub const STRONG_GRAIN_AREA_UM2: f64 = 20.0;
/// Test-only glare settings: stronger and wider than the engine default.
pub const STRONG_GLARE_PERCENT: f32 = 0.45;
pub const STRONG_GLARE_BLUR: f32 = 2.0;
/// Test-only camera lens blur. At 4.5 mm and 128x128 this is about 3.4 px.
pub const CAMERA_LENS_BLUR_UM: f32 = 120.0;
/// Test-only highlight boost for the combined repeatable-effects case.
pub const HIGHLIGHT_BOOST_EV: f32 = 2.0;
/// Standalone highlight-boost case. A 3 EV boost over a wider range (measured
/// 9 8-bit steps against its effects-off twin) leaves room for a one-step
/// engine error under A5; the default 0.3 range measured only 3 steps.
pub const HIGHLIGHT_BOOST_CASE_EV: f32 = 3.0;
pub const HIGHLIGHT_BOOST_CASE_RANGE: f32 = 1.0;

/// Seed-variation limits in 8-bit units, measured from the fitting seeds
/// `[1, 4, ..., 28]` and checked against the validation seeds `[31, 34, ..., 58]`
/// and the default engine seeds (grain 0, glare 42). Seeds step by 3 because
/// the grain channels use `seed + 0/1/2`.
///
/// Glare: fitting mean 0.016/std 0.012, validation 0.020/0.010, default
/// 0.020/0.009. The mean limit is half an 8-bit step: it is far above the
/// measured seed variation, below A5's 2-step repeatable tolerance, and well
/// below the 1.41-unit mean shift from missing glare. Glare's real spatial
/// standard deviation (~0.14 units) is above the std limit.
///
/// Glare's mean limit also fails the constant-average candidate: its mean stays
/// fixed and its std delta (0.150) exceeds the 0.05 std limit.
///
/// Grain: fitting mean 1.104/std 0.602, validation 1.525/0.680, default
/// 2.047/0.552. Grain plus all effects: fitting 1.195/0.598, validation
/// 1.126/0.502, default 1.224/0.370. Limits round up from those measurements.
///
/// The combined grain-and-glare limit stays above missing glare (mean 1.39 to
/// 1.42) because grain seed variation already reaches 1.22 there. The glare-only
/// case is therefore the required detector for missing glare; the combined case
/// checks that the effects coexist. See `tests/stat_limits.rs`.
pub const PRINT_GLARE_MEAN_LIMIT: f64 = 0.5;
pub const PRINT_GLARE_STD_LIMIT: f64 = 0.05;
pub const GRAIN_MEAN_LIMIT: f64 = 2.5;
pub const GRAIN_STD_LIMIT: f64 = 1.0;
pub const GRAIN_GLARE_MEAN_LIMIT: f64 = 1.5;
pub const GRAIN_GLARE_STD_LIMIT: f64 = 1.0;

pub const GOLD_200: &str = "kodak_gold_200";
pub const PORTRA_ENDURA: &str = "kodak_portra_endura";
pub const DOUBLE_X: &str = "kodak_doublex";
pub const KODAK_2302: &str = "kodak_2302";

/// Input pattern built in code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pattern {
    Flat(f64),
    Gradient,
    HardEdge,
    HighlightPatches,
    SaturatedPatches,
    BrightPatches,
    EdgeHighlights,
}

/// Per-case statistical limits in 8-bit units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatLimits {
    pub mean: f64,
    pub std: f64,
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
    /// Required for statistical cases; `None` for pixel cases.
    pub stat_limits: Option<StatLimits>,
}

impl CaseSpec {
    pub fn file_name(&self) -> String {
        format!("{}.f64", self.name)
    }

    /// Effective grain RNG seed base, including the engine default 0.
    pub fn grain_seed(&self) -> u32 {
        self.params.film_render.grain.seed
    }

    /// Effective glare RNG seed for the stage this case uses: film glare on the
    /// scan-film path, print glare otherwise. Includes the default 42.
    pub fn glare_seed(&self) -> u32 {
        if self.scan_film {
            self.params.film_render.glare.seed
        } else {
            self.params.print_render.glare.seed
        }
    }

    /// True when the case is no larger than the spatial-effect input.
    ///
    /// The approved-reference check renders small cases on every change and
    /// verifies the photo-sized files by hash only.
    pub fn is_small(&self) -> bool {
        self.width <= LARGE_WIDTH && self.height <= LARGE_HEIGHT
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
        make_large_case(
            "hard_edge_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            minox_format,
        ),
        make_large_case(
            "flat_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Flat(0.18),
            CompareMode::Pixel,
            minox_format,
        ),
        make_large_case(
            "halation_4p5_128",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                minox_format(params);
                params.film_render.halation.active = true;
            },
        ),
        make_large_case(
            "halation_9p0_128",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                params.camera.film_format_mm = NINE_MM_FORMAT_MM;
                params.film_render.halation.active = true;
            },
        ),
        make_large_case(
            "highlight_boost_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::BrightPatches,
            CompareMode::Pixel,
            |params| {
                minox_format(params);
                params.film_render.halation.boost_ev = HIGHLIGHT_BOOST_CASE_EV;
                params.film_render.halation.boost_range = HIGHLIGHT_BOOST_CASE_RANGE;
            },
        ),
        make_large_case(
            "dir_couplers_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                minox_format(params);
                params.film_render.dir_couplers.active = true;
            },
        ),
        with_stat_limits(
            make_large_case(
                "print_glare_128_4p5",
                GOLD_200,
                PORTRA_ENDURA,
                Pattern::Flat(0.18),
                CompareMode::Statistical,
                |params| {
                    minox_format(params);
                    strong_print_glare(params);
                },
            ),
            PRINT_GLARE_MEAN_LIMIT,
            PRINT_GLARE_STD_LIMIT,
        ),
        make_case(
            "scanner_lens_blur_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                params.scanner.lens_blur = 1.0;
                params.scanner.unsharp_mask = [0.0, 0.0];
            },
        ),
        make_case(
            "scanner_unsharp_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                params.scanner.lens_blur = 0.0;
                params.scanner.unsharp_mask = [0.7, 0.7];
            },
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
        make_large_case(
            "enlarger_diffusion_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                minox_format(params);
                params.enlarger.diffusion_filter.active = true;
            },
        ),
        make_large_case(
            "camera_diffusion_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                minox_format(params);
                params.camera.diffusion_filter.active = true;
            },
        ),
        make_large_case(
            "camera_lens_blur_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |params| {
                minox_format(params);
                params.camera.lens_blur_um = CAMERA_LENS_BLUR_UM;
            },
        ),
        make_case(
            "exposure_plus1_gradient",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Gradient,
            CompareMode::Pixel,
            |params| {
                // Keep this case a real +1 EV exposure. Print exposure
                // compensation (on by default) normalizes the extra EV away,
                // which left only a 3-step change. Turning it off keeps the
                // +1 EV and measures 52 steps against its twin.
                params.camera.exposure_compensation_ev = 1.0;
                params.enlarger.print_exposure_compensation = false;
            },
        ),
        make_large_case(
            "all_effects_128_4p5",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::EdgeHighlights,
            CompareMode::Pixel,
            |params| {
                minox_format(params);
                all_repeatable_effects(params);
            },
        ),
        with_stat_limits(
            make_large_case(
                "grain_flat_128_4p5",
                GOLD_200,
                PORTRA_ENDURA,
                Pattern::Flat(0.18),
                CompareMode::Statistical,
                |params| {
                    minox_format(params);
                    strong_grain(params);
                },
            ),
            GRAIN_MEAN_LIMIT,
            GRAIN_STD_LIMIT,
        ),
        with_stat_limits(
            make_large_case(
                "grain_glare_all_effects_128_4p5",
                GOLD_200,
                PORTRA_ENDURA,
                Pattern::Flat(0.18),
                CompareMode::Statistical,
                |params| {
                    minox_format(params);
                    all_repeatable_effects(params);
                    strong_grain(params);
                    strong_print_glare(params);
                },
            ),
            GRAIN_GLARE_MEAN_LIMIT,
            GRAIN_GLARE_STD_LIMIT,
        ),
        // Photo tier: the same repeatable color patterns at export scale. These
        // stay in the approved set so a generation covers the full frame, but
        // the per-change check verifies them by hash instead of rendering them.
        make_photo_case(
            "photo_flat",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Flat(0.18),
            CompareMode::Pixel,
            |_| {},
        ),
        make_photo_case(
            "photo_gradient",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::Gradient,
            CompareMode::Pixel,
            |_| {},
        ),
        make_photo_case(
            "photo_hard_edge",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HardEdge,
            CompareMode::Pixel,
            |_| {},
        ),
        make_photo_case(
            "photo_highlight_patches",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::HighlightPatches,
            CompareMode::Pixel,
            |_| {},
        ),
        make_photo_case(
            "photo_saturated_patches",
            GOLD_200,
            PORTRA_ENDURA,
            Pattern::SaturatedPatches,
            CompareMode::Pixel,
            |_| {},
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

/// Clone a case with every effect switched off. The input, size, film, print,
/// and film format stay the same, so it is the sensitivity twin for one effect.
pub fn effects_off_twin(case: &CaseSpec) -> CaseSpec {
    let mut twin = case.clone();
    twin.name = "effects_off_twin";
    effects_off(&mut twin.params);
    twin.params.camera.exposure_compensation_ev = 0.0;
    twin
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
                Pattern::BrightPatches => {
                    let value = match (x < width / 2, y < height / 2) {
                        (true, true) => 0.18,
                        (false, true) => 1.0,
                        (true, false) => 2.0,
                        (false, false) => 2.2,
                    };
                    [value, value, value]
                }
                Pattern::EdgeHighlights => {
                    if x < width / 2 {
                        [0.05, 0.05, 0.05]
                    } else if y >= height * 3 / 8 && y < height * 5 / 8 {
                        [2.0, 2.0, 2.0]
                    } else {
                        [0.9, 0.9, 0.9]
                    }
                }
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
    make_case_sized(name, WIDTH, HEIGHT, film, print, pattern, mode, configure)
}

fn make_large_case(
    name: &'static str,
    film: &'static str,
    print: &'static str,
    pattern: Pattern,
    mode: CompareMode,
    configure: fn(&mut RuntimeParams),
) -> CaseSpec {
    make_case_sized(
        name,
        LARGE_WIDTH,
        LARGE_HEIGHT,
        film,
        print,
        pattern,
        mode,
        configure,
    )
}

fn make_photo_case(
    name: &'static str,
    film: &'static str,
    print: &'static str,
    pattern: Pattern,
    mode: CompareMode,
    configure: fn(&mut RuntimeParams),
) -> CaseSpec {
    make_case_sized(
        name,
        PHOTO_WIDTH,
        PHOTO_HEIGHT,
        film,
        print,
        pattern,
        mode,
        configure,
    )
}

#[allow(clippy::too_many_arguments)]
fn make_case_sized(
    name: &'static str,
    width: u32,
    height: u32,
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
        width,
        height,
        film,
        print,
        scan_film,
        mode,
        pattern,
        params,
        stat_limits: None,
    }
}

fn with_stat_limits(case: CaseSpec, mean: f64, std: f64) -> CaseSpec {
    debug_assert_eq!(case.mode, CompareMode::Statistical);
    CaseSpec {
        stat_limits: Some(StatLimits { mean, std }),
        ..case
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

fn minox_format(params: &mut RuntimeParams) {
    params.camera.film_format_mm = MINOX_FORMAT_MM;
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
    params.camera.lens_blur_um = 0.0;
    params.scanner.lens_blur = 0.0;
    params.scanner.unsharp_mask = [0.0, 0.0];
}

fn all_repeatable_effects(params: &mut RuntimeParams) {
    params.film_render.halation.active = true;
    params.film_render.halation.boost_ev = HIGHLIGHT_BOOST_EV;
    params.film_render.dir_couplers.active = true;
    params.camera.diffusion_filter.active = true;
    params.enlarger.diffusion_filter.active = true;
    params.camera.lens_blur_um = CAMERA_LENS_BLUR_UM;
    params.scanner.lens_blur = 1.0;
    params.scanner.unsharp_mask = [0.7, 0.7];
    params.camera.exposure_compensation_ev = 1.0;
}

fn strong_grain(params: &mut RuntimeParams) {
    params.film_render.grain.active = true;
    params.film_render.grain.agx_particle_area_um2 = STRONG_GRAIN_AREA_UM2;
}

fn strong_print_glare(params: &mut RuntimeParams) {
    params.print_render.glare.active = true;
    params.print_render.glare.percent = STRONG_GLARE_PERCENT;
    params.print_render.glare.blur = STRONG_GLARE_BLUR;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cases_have_unique_names_and_expected_coverage() {
        let cases = all_cases();
        assert_eq!(cases.len(), 29);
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
        assert!(
            cases
                .iter()
                .any(|case| case.params.camera.diffusion_filter.active)
        );
        assert_eq!(
            cases
                .iter()
                .filter(|case| case.mode == CompareMode::Statistical)
                .count(),
            3
        );
        assert!(find_case("flat_018").expect("small case").is_small());
        assert!(
            find_case("hard_edge_128_4p5")
                .expect("large case")
                .is_small()
        );
        assert!(!find_case("photo_flat").expect("photo case").is_small());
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
        assert_eq!(params.camera.lens_blur_um, 0.0);
        assert!(!params.camera.auto_exposure);
        assert_eq!(params.camera.exposure_compensation_ev, 0.0);
        assert_eq!(params.camera.film_format_mm, 35.0);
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
                "print_glare_128_4p5",
                "grain_flat_128_4p5",
                "grain_glare_all_effects_128_4p5"
            ]
        );
        for name in statistical {
            let case = find_case(name).expect("statistical case");
            let limits = case.stat_limits.expect("statistical limits");
            assert!(limits.mean > 0.0 && limits.std > 0.0, "{name}");
        }
        assert_eq!(find_case("flat_018").expect("pixel case").stat_limits, None);
    }

    #[test]
    fn repeatable_combined_case_excludes_random_effects() {
        let case = find_case("all_effects_128_4p5").expect("combined case");
        let params = &case.params;
        assert!(params.film_render.halation.active);
        assert_eq!(params.film_render.halation.boost_ev, HIGHLIGHT_BOOST_EV);
        assert!(params.film_render.dir_couplers.active);
        assert!(params.camera.diffusion_filter.active);
        assert!(params.enlarger.diffusion_filter.active);
        assert_eq!(params.camera.lens_blur_um, CAMERA_LENS_BLUR_UM);
        assert_eq!(params.scanner.lens_blur, 1.0);
        assert_eq!(params.scanner.unsharp_mask, [0.7, 0.7]);
        assert_eq!(params.camera.exposure_compensation_ev, 1.0);
        assert_eq!(params.camera.film_format_mm, MINOX_FORMAT_MM);
        assert!(!params.film_render.grain.active);
        assert!(!params.film_render.glare.active);
        assert!(!params.print_render.glare.active);
    }

    #[test]
    fn combined_case_uses_edge_highlights() {
        let case = find_case("all_effects_128_4p5").expect("combined case");
        assert_eq!(case.pattern, Pattern::EdgeHighlights);
    }

    #[test]
    fn statistical_cases_use_flat_inputs() {
        for name in ["print_glare_128_4p5", "grain_glare_all_effects_128_4p5"] {
            let case = find_case(name).expect("statistical case");
            assert_eq!(case.pattern, Pattern::Flat(0.18), "{name}");
        }
    }

    #[test]
    fn spatial_effect_cases_use_the_large_input_and_minox_format() {
        for name in [
            "hard_edge_128_4p5",
            "flat_128_4p5",
            "halation_4p5_128",
            "dir_couplers_128_4p5",
            "print_glare_128_4p5",
            "enlarger_diffusion_128_4p5",
            "camera_diffusion_128_4p5",
            "camera_lens_blur_128_4p5",
            "highlight_boost_128_4p5",
            "all_effects_128_4p5",
            "grain_flat_128_4p5",
            "grain_glare_all_effects_128_4p5",
        ] {
            let case = find_case(name).expect("case");
            assert_eq!(case.width, LARGE_WIDTH, "{name}");
            assert_eq!(case.height, LARGE_HEIGHT, "{name}");
            assert_eq!(case.params.camera.film_format_mm, MINOX_FORMAT_MM, "{name}");
        }
        let nine = find_case("halation_9p0_128").expect("9 mm case");
        assert_eq!(nine.width, LARGE_WIDTH);
        assert_eq!(nine.params.camera.film_format_mm, NINE_MM_FORMAT_MM);
    }

    #[test]
    fn scanner_effects_are_covered_separately_and_together() {
        let lens = find_case("scanner_lens_blur_hard_edge").expect("lens blur case");
        assert_eq!(lens.params.scanner.lens_blur, 1.0);
        assert_eq!(lens.params.scanner.unsharp_mask, [0.0, 0.0]);

        let unsharp = find_case("scanner_unsharp_hard_edge").expect("unsharp case");
        assert_eq!(unsharp.params.scanner.lens_blur, 0.0);
        assert_eq!(unsharp.params.scanner.unsharp_mask, [0.7, 0.7]);

        let combined = find_case("scanner_blur_hard_edge").expect("combined scanner case");
        assert_eq!(combined.params.scanner.lens_blur, 1.0);
        assert_eq!(combined.params.scanner.unsharp_mask, [0.7, 0.7]);
    }

    #[test]
    fn camera_diffusion_case_enables_the_camera_filter() {
        let case = find_case("camera_diffusion_128_4p5").expect("camera diffusion case");
        assert!(case.params.camera.diffusion_filter.active);
        assert!(!case.params.enlarger.diffusion_filter.active);
    }

    #[test]
    fn camera_lens_blur_case_enables_only_camera_blur() {
        let case = find_case("camera_lens_blur_128_4p5").expect("camera lens blur case");
        assert_eq!(case.params.camera.lens_blur_um, CAMERA_LENS_BLUR_UM);
        assert_eq!(case.params.scanner.lens_blur, 0.0);
        assert_eq!(case.params.scanner.unsharp_mask, [0.0, 0.0]);
        assert!(!case.params.camera.diffusion_filter.active);
    }

    #[test]
    fn highlight_boost_case_uses_bright_input_without_halation() {
        let case = find_case("highlight_boost_128_4p5").expect("highlight boost case");
        assert_eq!(case.pattern, Pattern::BrightPatches);
        assert_eq!(
            case.params.film_render.halation.boost_ev,
            HIGHLIGHT_BOOST_CASE_EV
        );
        assert_eq!(
            case.params.film_render.halation.boost_range,
            HIGHLIGHT_BOOST_CASE_RANGE
        );
        assert!(!case.params.film_render.halation.active);
        assert_eq!(case.params.camera.lens_blur_um, 0.0);
    }

    #[test]
    fn exposure_case_keeps_one_ev_and_skips_print_normalization() {
        let case = find_case("exposure_plus1_gradient").expect("exposure case");
        assert_eq!(case.params.camera.exposure_compensation_ev, 1.0);
        assert!(!case.params.enlarger.print_exposure_compensation);
        assert!(case.params.enlarger.normalize_print_exposure);
        assert!(!case.params.camera.auto_exposure);
    }

    #[test]
    fn strong_test_effects_are_recorded() {
        let grain = find_case("grain_flat_128_4p5").expect("grain case");
        assert!(grain.params.film_render.grain.active);
        assert_eq!(
            grain.params.film_render.grain.agx_particle_area_um2,
            STRONG_GRAIN_AREA_UM2
        );
        let glare = find_case("print_glare_128_4p5").expect("glare case");
        assert!(glare.params.print_render.glare.active);
        assert_eq!(
            glare.params.print_render.glare.percent,
            STRONG_GLARE_PERCENT
        );
        assert_eq!(glare.params.print_render.glare.blur, STRONG_GLARE_BLUR);
    }

    #[test]
    fn inputs_are_built_without_a_decoder() {
        let case = find_case("hard_edge_128_4p5").expect("hard edge case");
        let image = input_image(&case);
        assert_eq!(image.width, LARGE_WIDTH);
        assert_eq!(image.height, LARGE_HEIGHT);
        assert_eq!(image.data.len(), (LARGE_WIDTH * LARGE_HEIGHT * 3) as usize);
        assert!(image.data.iter().all(|value| value.is_finite()));
        assert_ne!(image.get(0, 0), image.get(LARGE_WIDTH - 1, 0));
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
