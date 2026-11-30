//! The GPU film chain renders the same pixels whether the caller blocks or
//! awaits. This test needs a GPU adapter, and fails if there is none. A software
//! adapter is enough.

use std::path::Path;
use std::time::Duration;

use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_gpu::wgpu_backend::WgpuBackend;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;

fn effects_off() -> RuntimeParams {
    let mut params = RuntimeParams::default();
    params.film_render.grain.active = false;
    params.film_render.halation.active = false;
    params.film_render.dir_couplers.active = false;
    params.film_render.glare.active = false;
    params.print_render.glare.active = false;
    params.scanner.unsharp_mask = [0.0, 0.0];
    params.io.output_gamut_compress.algorithm = "off".into();
    params
}

fn every_effect() -> RuntimeParams {
    let mut params = RuntimeParams::default();
    params.camera.exposure_compensation_ev = 0.5;
    params.camera.lens_blur_um = 400.0;
    params.camera.diffusion_filter.active = true;
    params.enlarger.diffusion_filter.active = true;
    params.film_render.halation.boost_ev = 1.0;
    params.scanner.lens_blur = 0.8;
    params
}

fn film_scan() -> RuntimeParams {
    let mut params = RuntimeParams::default();
    params.io.scan_film = true;
    params
}

fn mallett_and_rescaling() -> RuntimeParams {
    let mut params = RuntimeParams::default();
    params.settings.rgb_to_raw_method = "mallett2019".into();
    params.io.upscale_factor = 0.5;
    params
}

fn pipeline(params: RuntimeParams) -> Pipeline {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let film = load_profile_by_name(&data, "kodak_portra_400").unwrap();
    let print = load_profile_by_name(&data, "kodak_portra_endura").unwrap();
    Pipeline::new_with_spectral(film, print, params, &data).unwrap()
}

/// Color gradients with bright squares, so that every effect changes something.
fn test_image() -> ImageBuf {
    let (width, height) = (192, 128);
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let boost = if x % 48 < 4 && y % 32 < 4 { 8.0 } else { 1.0 };
            data.push(from_f64(boost * x as f64 / width as f64));
            data.push(from_f64(boost * y as f64 / height as f64));
            data.push(from_f64(boost * 0.2));
        }
    }
    ImageBuf::from_data(width, height, data)
}

#[test]
fn awaiting_and_blocking_render_the_same_pixels() {
    let gpu = pollster::block_on(WgpuBackend::request()).expect("this test needs a GPU adapter");
    let image = test_image();
    let mut earlier: Vec<ImageBuf> = Vec::new();
    for (name, params) in [
        ("effects off", effects_off()),
        ("default effects", RuntimeParams::default()),
        ("every effect", every_effect()),
        ("film scan", film_scan()),
        ("Mallett and rescaling", mallett_and_rescaling()),
    ] {
        let pipeline = pipeline(params);

        // Await on this thread while another thread runs the GPU callbacks.
        let pending = pipeline
            .film_chain(&image, |chain| gpu.start_film_chain(chain))
            .unwrap();
        let awaited = std::thread::scope(|scope| {
            let reader = scope.spawn(|| pollster::block_on(pending.read()));
            while !reader.is_finished() {
                gpu.poll().unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
            reader.join().unwrap().unwrap()
        });

        let blocked = pipeline.process(image.clone(), &gpu);
        assert_eq!(
            (awaited.width, awaited.height),
            (blocked.width, blocked.height)
        );
        let different = awaited
            .data
            .iter()
            .zip(&blocked.data)
            .filter(|(a, b)| a.to_bits() != b.to_bits())
            .count();
        assert_eq!(different, 0, "{name}: values that differ");

        // A case that renders the same image as another one proves nothing.
        let first = blocked.data[0];
        assert!(blocked.data.iter().any(|value| *value != first), "{name}");
        assert!(
            earlier.iter().all(|image| image.data != blocked.data),
            "{name}: same image as an earlier case"
        );
        earlier.push(blocked);
    }
}

#[test]
fn a_pipeline_without_spectral_data_is_an_error() {
    let full = pipeline(RuntimeParams::default());
    let bare = Pipeline::new(full.film, full.print, full.params);
    let error = bare.film_chain(&test_image(), |_| ()).unwrap_err();
    assert!(error.contains("new_with_spectral"), "{error}");
}
