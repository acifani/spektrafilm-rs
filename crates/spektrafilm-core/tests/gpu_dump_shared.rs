use std::path::Path;

use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_gpu::ComputeBackend;
use spektrafilm_gpu::wgpu_backend::WgpuBackend;
use spektrafilm_math::image::ImageBuf;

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

fn save(name: &str, image: &ImageBuf) {
    let bytes: Vec<u8> = image.data.iter().flat_map(|v| v.to_le_bytes()).collect();
    let dir = std::env::var("DUMP_DIR").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(Path::new(&dir).join(name), bytes).unwrap();
}

#[test]
#[ignore = "temporary"]
fn dump() {
    let gpu = gpu();
    let (width, height) = (960u32, 640u32);
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let boost = if x % 240 < 20 && y % 160 < 20 {
                8.0
            } else {
                1.0
            };
            data.push((boost * x as f64 / width as f64) as f32);
            data.push((boost * y as f64 / height as f64) as f32);
            data.push((boost * 0.2) as f32);
        }
    }
    let image = ImageBuf::from_data(width, height, data);
    for (name, params) in [
        ("effects-off", effects_off()),
        ("default-effects", RuntimeParams::default()),
        ("every-effect", every_effect()),
        ("film-scan", film_scan()),
        ("mallett-rescaled", mallett_and_rescaling()),
    ] {
        save(name, &pipeline(params).process(image.clone(), &gpu));
    }
    save("stage-blur", &gpu.gaussian_blur(&image, 3.0));
    for (i, out) in gpu
        .gaussian_blur_multi(&image, &[1.0, 7.0])
        .iter()
        .enumerate()
    {
        save(&format!("stage-blur-multi-{i}"), out);
    }
    let x: Vec<f64> = (0..64).map(|i| i as f64 / 8.0).collect();
    let y: Vec<[f64; 3]> = x.iter().map(|v| [v.sin(), v.cos(), v * v]).collect();
    save(
        "stage-curve",
        &gpu.density_curve_interp(&image, &x, &y, 1.1),
    );
}

fn gpu() -> WgpuBackend {
    let (device, queue) = shared_device(960, 640);
    WgpuBackend::from_device(device, queue)
}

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
