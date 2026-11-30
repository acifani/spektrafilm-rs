//! The GPU film chain renders the same pixels whether the caller blocks or
//! awaits, on its own device or a shared one. A preview texture holds those
//! pixels too, rounded to 8 bits. These tests need a GPU adapter, and fail if
//! there is none. A software adapter is enough.

use std::path::Path;
use std::time::Duration;

use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_gpu::wgpu_backend::{PreviewTexture, WgpuBackend};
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

/// A device that another part of an app could create, with only the limits that
/// the engine asks for.
fn shared_device(width: u32, height: u32) -> (wgpu::Device, wgpu::Queue) {
    let requirements = WgpuBackend::requirements(width, height);
    let instance = wgpu::Instance::new(&Default::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("this test needs a GPU adapter");
    let descriptor = wgpu::DeviceDescriptor {
        required_features: requirements.features,
        required_limits: requirements.limits,
        ..Default::default()
    };
    pollster::block_on(adapter.request_device(&descriptor, None)).unwrap()
}

/// Read the RGB bytes of a preview.
fn read_preview(device: &wgpu::Device, queue: &wgpu::Queue, preview: &PreviewTexture) -> Vec<u8> {
    let texture = preview.texture();
    let row = (texture.width() * 4).next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * texture.height()),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::Maintain::Wait);
    let view = buffer.slice(..).get_mapped_range();
    let mut rgb = Vec::new();
    for row in view.chunks_exact(row as usize) {
        for pixel in row[..texture.width() as usize * 4].chunks_exact(4) {
            assert_eq!(pixel[3], 255);
            rgb.extend_from_slice(&pixel[..3]);
        }
    }
    rgb
}

#[test]
fn awaiting_and_blocking_render_the_same_pixels() {
    let gpu = pollster::block_on(WgpuBackend::request()).expect("this test needs a GPU adapter");
    let image = test_image();
    let (device, queue) = shared_device(image.width, image.height);
    let shared = WgpuBackend::from_device(device.clone(), queue.clone());
    let mut preview = None;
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
            .unwrap()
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

        let from_shared = pipeline.process(image.clone(), &shared);
        assert!(from_shared.data == blocked.data, "{name}: shared device");

        let pending = pipeline
            .film_chain(&image, |chain| shared.start_preview(chain, &mut preview))
            .unwrap()
            .unwrap();
        pollster::block_on(pending.finish()).unwrap();
        let bytes = read_preview(&device, &queue, preview.as_ref().unwrap());
        assert_eq!(bytes.len(), blocked.data.len());
        let largest = bytes
            .iter()
            .zip(&blocked.data)
            .map(|(byte, value)| (f64::from(*byte) - f64::from(*value) * 255.0).abs())
            .fold(0.0, f64::max);
        println!("{name}: largest preview error {largest:.6} steps");
        // Rounding changes a value by up to half a step. The rest allows for
        // f32 arithmetic.
        assert!(largest <= 0.5001, "{name}: {largest} steps");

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
