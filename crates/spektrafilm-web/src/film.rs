//! The film simulation that the editor uses.

use std::collections::HashMap;

use spektrafilm_core::neutral_filters;
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_core::spectral_service::HANATOS2025_FILE;
use spektrafilm_core::stages::filming::{input_colorspace_to_xyz, measure_autoexposure_ev};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f32;
use spektrafilm_photo::{DecodedPhoto, PhotoColorSpace};

use crate::photo::Reduced;

/// The film that the desktop app starts with.
const FILM: &str = "kodak_gold_200";
/// The paper that matches `FILM`. It is fixed here so that its film profile
/// can download at the same time as the film's.
const PAPER: &str = "kodak_portra_endura";

/// Film data files by name, for example `profiles/kodak_gold_200.json`.
pub type Files = HashMap<String, Vec<u8>>;

/// The files that `Film::new` needs with the default settings. web.mjs copies
/// them to the site.
pub fn required_files() -> [String; 4] {
    [
        format!("profiles/{FILM}.json"),
        format!("profiles/{PAPER}.json"),
        neutral_filters::FILE.into(),
        HANATOS2025_FILE.into(),
    ]
}

pub struct Film {
    files: Files,
    pub pipeline: Pipeline,
    /// The `settings_key` of the settings that `pipeline` was built with.
    key: String,
}

impl Film {
    /// Prepare the film and paper. If a file is missing or damaged, the error
    /// names it.
    pub fn new(files: Files, params: &RuntimeParams) -> Result<Self, String> {
        let pipeline = build(&files, params)?;
        let key = settings_key(params)?;
        Ok(Self {
            files,
            pipeline,
            key,
        })
    }

    /// Change the settings. If anything but the film and print exposure is
    /// different, this builds a new pipeline. Changing only those gives the
    /// same result without that cost.
    pub fn update(&mut self, params: &RuntimeParams) -> Result<(), String> {
        let key = settings_key(params)?;
        if key == self.key {
            let ev = params.camera.exposure_compensation_ev;
            self.pipeline.set_exposure_compensation(ev);
            self.pipeline
                .set_print_exposure(params.enlarger.print_exposure);
        } else {
            self.pipeline = build(&self.files, params)?;
            self.key = key;
        }
        Ok(())
    }

    /// The film and paper, for example "Kodak Gold 200 on Kodak Portra Endura".
    pub fn name(&self) -> String {
        let film = self.pipeline.film.info.name.as_deref().unwrap_or(FILM);
        let paper = self.pipeline.print.info.name.as_deref().unwrap_or(PAPER);
        format!("{film} on {paper}")
    }
}

/// Every setting except the film and print exposure, as text that can be
/// compared.
fn settings_key(params: &RuntimeParams) -> Result<String, String> {
    let mut params = params.clone();
    params.camera.exposure_compensation_ev = 0.0;
    params.enlarger.print_exposure = 1.0;
    serde_json::to_string(&params).map_err(|error| error.to_string())
}

fn build(files: &Files, params: &RuntimeParams) -> Result<Pipeline, String> {
    let film = load_profile_by_name(files, FILM).map_err(|error| error.to_string())?;
    let paper = load_profile_by_name(files, PAPER).map_err(|error| error.to_string())?;
    Pipeline::new_with_spectral(film, paper, params.clone(), files)
}

/// A photo at preview size, ready for the film engine.
pub struct FilmInput {
    pub image: ImageBuf,
    color_space: &'static str,
    /// Photo pixels along one side of a preview pixel.
    block: f32,
    /// Length of the preview's frame divided by the photo's. It is over 1 if
    /// the last block goes past the edge of the photo.
    frame: f32,
}

impl FilmInput {
    /// `reduced` is `photo` at preview size. Auto exposure measures the whole
    /// photo, so it does not depend on the preview size. It is applied to the
    /// preview here.
    pub fn new(
        photo: &DecodedPhoto,
        reduced: Reduced,
        params: &RuntimeParams,
    ) -> Result<Self, String> {
        let color_space = match photo.color_space {
            PhotoColorSpace::LinearSrgb => "sRGB",
            PhotoColorSpace::LinearProPhotoRgb | PhotoColorSpace::AssumedLinearProPhotoRgb => {
                "ProPhoto RGB"
            }
            PhotoColorSpace::Unspecified => return Err("its color space is not known".into()),
        };
        let mut image = reduced.image;
        if params.camera.auto_exposure {
            let ev = measure_autoexposure_ev(
                &photo.image,
                &input_colorspace_to_xyz(color_space),
                &params.camera.auto_exposure_method,
            );
            let scale = from_f32(2.0f32.powf(ev));
            image.data.iter_mut().for_each(|value| *value *= scale);
        }
        let block = reduced.block as f32;
        let preview_side = image.width.max(image.height) as f32 * block;
        let photo_side = photo.image.width.max(photo.image.height) as f32;
        Ok(Self {
            image,
            color_space,
            block,
            frame: preview_side / photo_side,
        })
    }

    /// The engine settings that give `edits` on this preview. Effects keep the
    /// size that they have on the whole photo.
    pub fn params(&self, edits: &RuntimeParams) -> RuntimeParams {
        let mut params = edits.clone();
        params.io.input_color_space = self.color_space.into();
        // Decoding has already made the photo linear.
        params.io.input_cctf_decoding = false;
        // Already applied to the image.
        params.camera.auto_exposure = false;
        // The engine gets the size of a pixel from the film format. This makes
        // a preview pixel exactly `block` times the size of a photo pixel.
        params.camera.film_format_mm *= self.frame;
        // These sizes are in photo pixels.
        for size in [
            &mut params.film_render.grain.blur,
            &mut params.film_render.glare.blur,
            &mut params.print_render.glare.blur,
            &mut params.scanner.lens_blur,
            &mut params.scanner.unsharp_mask[0],
        ] {
            *size /= self.block;
        }
        params
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::Path;

    use image::{ExtendedColorType, ImageEncoder};
    use moxcms::{ColorProfile, Vector3d};
    use spektrafilm_core::stages::filming::pixel_size_um;
    use spektrafilm_gpu::cpu_backend::CpuBackend;
    use spektrafilm_math::precision::to_f64;

    use super::*;
    use crate::photo;

    fn files() -> Files {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        required_files()
            .into_iter()
            .map(|name| {
                let bytes = std::fs::read(data.join(&name)).unwrap();
                (name, bytes)
            })
            .collect()
    }

    #[test]
    fn default_film_is_printed_on_its_matching_paper() {
        let params = RuntimeParams::default();
        let film = Film::new(files(), &params).unwrap();
        let info = &film.pipeline.film.info;
        assert_eq!(info.target_print.as_deref(), Some(PAPER));
        assert!(film.pipeline.film.is_negative() && !params.io.scan_film);
        assert_eq!(params.camera.exposure_compensation_ev, 0.0);
    }

    #[test]
    fn every_required_file_is_needed_and_named_when_missing() {
        for name in required_files() {
            let mut files = files();
            files.remove(&name);
            let error = Film::new(files, &RuntimeParams::default()).err().unwrap();
            assert!(error.contains(&name), "{name}: {error}");
        }
    }

    /// Checks the two ways to update a film against a new film.
    #[test]
    fn updates_match_a_new_film() {
        let image = decoded(16, 12).image;
        let mut film = Film::new(files(), &RuntimeParams::default()).unwrap();
        let mut params = RuntimeParams::default();
        let render = |pipeline: &Pipeline| pipeline.process(image.clone(), &CpuBackend).data;
        let mut last = render(&film.pipeline);
        for (ev, print, color_space) in [
            (1.0, 1.0, "ProPhoto RGB"),
            (1.0, 1.0, "sRGB"),
            (-2.0, 1.0, "sRGB"),
            (-2.0, 2.0, "sRGB"),
            (1.0, 0.5, "sRGB"),
        ] {
            params.camera.exposure_compensation_ev = ev;
            params.enlarger.print_exposure = print;
            params.io.input_color_space = color_space.into();
            film.update(&params).unwrap();
            let updated = render(&film.pipeline);
            assert!(updated == render(&build(&film.files, &params).unwrap()));
            assert!(updated != last, "{ev} EV, {print}, {color_space}");
            last = updated;
        }
    }

    fn decoded(width: u32, height: u32) -> DecodedPhoto {
        let bytes: Vec<u8> = (0..width * height * 3)
            .map(|i| (i * 31 % 251) as u8)
            .collect();
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&bytes, width, height, ExtendedColorType::Rgb8)
            .unwrap();
        photo::open("photo.png", png).unwrap()
    }

    #[test]
    fn effects_keep_their_size_on_a_smaller_preview() {
        let photo = decoded(601, 400);
        let edits = RuntimeParams::default();
        for (max_side, block) in [(601, 1.0), (301, 2.0), (100, 7.0)] {
            let reduced = photo::reduce(&photo, max_side);
            let input = FilmInput::new(&photo, reduced, &edits).unwrap();
            let params = input.params(&edits);
            let pixel = |params: &RuntimeParams, image: &ImageBuf| {
                pixel_size_um(params.camera.film_format_mm, image.width, image.height)
            };
            let ratio = pixel(&params, &input.image) / pixel(&edits, &photo.image);
            assert!((ratio / block - 1.0).abs() < 1e-5, "{ratio} {block}");
            assert_eq!(
                params.film_render.grain.blur * block,
                edits.film_render.grain.blur
            );
            let (sharpen, edited) = (params.scanner.unsharp_mask, edits.scanner.unsharp_mask);
            assert_eq!((sharpen[0] * block, sharpen[1]), (edited[0], edited[1]));
        }
    }

    #[test]
    fn auto_exposure_measures_the_whole_photo() {
        let photo = decoded(600, 400);
        let edits = RuntimeParams::default();
        let ev = measure_autoexposure_ev(
            &photo.image,
            &input_colorspace_to_xyz("sRGB"),
            &edits.camera.auto_exposure_method,
        );
        for max_side in [600, 150] {
            let before = photo::reduce(&photo, max_side).image;
            let reduced = photo::reduce(&photo, max_side);
            let input = FilmInput::new(&photo, reduced, &edits).unwrap();
            assert!(!input.params(&edits).camera.auto_exposure);
            for (after, before) in input.image.data.iter().zip(&before.data) {
                let expected = to_f64(*before) * 2.0f64.powf(ev.into());
                assert!((to_f64(*after) - expected).abs() < 1e-5);
            }
        }
    }

    /// The browser test compares the colors on screen with these. They come
    /// from the CPU engine, using the same settings and color space rule as the
    /// desktop app, and not from the page's own preparation.
    ///
    /// The film colors are listed by film exposure in EV and print exposure, for
    /// example "0 1".
    ///
    /// To update the file, set `UPDATE_FILM_COLORS=1` and run this test.
    #[test]
    fn browser_test_colors_match_the_cpu_engine() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("browser-test/film-colors.json");
        let mut colors: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let update = std::env::var_os("UPDATE_FILM_COLORS").is_some();
        let patch = colors["patch"].as_u64().unwrap() as usize;
        let files = files();

        let mut wrong = Vec::new();
        for (name, color_space) in [("png", "sRGB"), ("tiff", "ProPhoto RGB")] {
            let input: Vec<[u8; 3]> =
                serde_json::from_value(colors[name]["input"].clone()).unwrap();
            let photo = patches(name, patch, &input);
            let film = colors[name]["film"].as_object().unwrap().clone();
            for (exposures, expected) in film {
                let (ev, print) = exposures.split_once(' ').unwrap();
                let mut params = RuntimeParams::default();
                params.io.input_color_space = color_space.into();
                params.camera.exposure_compensation_ev = ev.parse().unwrap();
                params.enlarger.print_exposure = print.parse().unwrap();
                let output = build(&files, &params)
                    .unwrap()
                    .process(photo.image.clone(), &CpuBackend);
                let actual = averages(&output, patch);
                let expected: Vec<[f64; 3]> = serde_json::from_value(expected).unwrap_or_default();
                let close = expected.len() == actual.len()
                    && (expected.iter().flatten())
                        .zip(actual.iter().flatten())
                        .all(|(expected, actual)| (expected - actual).abs() <= 0.1);
                if !close {
                    wrong.push(format!("{name} at {exposures}: {actual:?}"));
                }
                colors[name]["film"][&exposures] = serde_json::json!(actual);
            }
        }
        if update {
            let text = serde_json::to_string_pretty(&colors).unwrap() + "\n";
            std::fs::write(&path, text).unwrap();
        } else {
            assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
        }
    }

    /// A photo with two rows of two flat colors, as the browser test makes it.
    /// The TIFF has no profile, and holds the colors as linear ProPhoto RGB.
    fn patches(name: &str, patch: usize, colors: &[[u8; 3]]) -> DecodedPhoto {
        let side = 2 * patch;
        let pixels = (0..side * side).map(|i| colors[i % side / patch + i / side / patch * 2]);
        let mut bytes = Cursor::new(Vec::new());
        let side = side as u32;
        if name == "png" {
            let data: Vec<u8> = pixels.flatten().collect();
            image::codecs::png::PngEncoder::new(&mut bytes)
                .write_image(&data, side, side, ExtendedColorType::Rgb8)
                .unwrap();
        } else {
            let to_prophoto = ColorProfile::new_pro_photo_rgb()
                .rgb_to_xyz_matrix()
                .inverse()
                .mat_mul(ColorProfile::new_srgb().rgb_to_xyz_matrix());
            let data: Vec<u16> = pixels
                .flat_map(|color| {
                    let v = color.map(|value| {
                        let v = f64::from(value) / 255.0;
                        if v <= 0.04045 {
                            v / 12.92
                        } else {
                            ((v + 0.055) / 1.055).powf(2.4)
                        }
                    });
                    to_prophoto.mul_vector(Vector3d { v }).v
                })
                .map(|value| (value * 65535.0).round() as u16)
                .collect();
            image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(side, side, data)
                .unwrap()
                .write_to(&mut bytes, image::ImageFormat::Tiff)
                .unwrap();
        }
        photo::open(&format!("photo.{name}"), bytes.into_inner()).unwrap()
    }

    /// The average 8-bit color of each patch, to two decimal places. Colors
    /// near the edges mix, so a quarter of the patch is left out on each side.
    fn averages(image: &ImageBuf, patch: usize) -> Vec<[f64; 3]> {
        let width = image.width as usize;
        let inside = patch / 4..patch - patch / 4;
        let count = (inside.len() * inside.len()) as f64;
        let average = |i: usize| {
            let mut sum = [0.0; 3];
            for y in inside.clone() {
                for x in inside.clone() {
                    let pixel = (y + i / 2 * patch) * width + x + i % 2 * patch;
                    for (sum, value) in sum.iter_mut().zip(&image.data[pixel * 3..]) {
                        *sum += to_f64(*value) * 255.0;
                    }
                }
            }
            sum.map(|sum| (sum / count * 100.0).round() / 100.0)
        };
        (0..4).map(average).collect()
    }
}
