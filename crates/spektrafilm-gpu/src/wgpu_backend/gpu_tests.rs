//! How the GPU engine reports errors, checks limits, and uses its device. These tests need a GPU adapter, and fail
//! if there is none. A software adapter is enough.

use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Duration;

use super::*;
use crate::{FilmChainParams, FrontPass, *};
use spektrafilm_math::precision::from_f64;
use spektrafilm_math::spectral::N_WAVELENGTHS;

/// Fail the test, instead of hanging, if `test` does not finish.
///
/// Only one test runs at a time. The Vulkan loader can crash if one thread
/// creates a device while other threads create or drop theirs.
fn finishes(test: impl FnOnce() + Send + 'static) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let (done, finished) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        test();
        let _ = done.send(());
    });
    match finished.recv_timeout(Duration::from_secs(60)) {
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the test did not finish"),
        _ => {
            if let Err(panic) = thread.join() {
                std::panic::resume_unwind(panic);
            }
        }
    }
}

fn gpu() -> WgpuBackend {
    pollster::block_on(WgpuBackend::request()).expect("these tests need a GPU adapter")
}

/// A GPU with the limits and features that `choose` returns.
fn gpu_with(choose: impl FnOnce(&wgpu::Adapter) -> wgpu::DeviceDescriptor<'static>) -> WgpuBackend {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("these tests need a GPU adapter");
    println!("adapter: {:?}", adapter.get_info());
    let (device, queue) =
        pollster::block_on(adapter.request_device(&choose(&adapter), None)).unwrap();
    WgpuBackend::from_device(device, queue)
}

fn gpu_with_limits(limits: wgpu::Limits) -> WgpuBackend {
    gpu_with(|_| wgpu::DeviceDescriptor {
        required_limits: limits,
        ..Default::default()
    })
}

/// A GPU that maps its own image buffers, as integrated GPUs do.
fn zero_copy_gpu() -> WgpuBackend {
    let gpu = gpu_with(|adapter| wgpu::DeviceDescriptor {
        required_features: wgpu::Features::MAPPABLE_PRIMARY_BUFFERS,
        required_limits: adapter.limits(),
        ..Default::default()
    });
    assert!(gpu.device.can_map_storage());
    gpu
}

fn image(width: u32, height: u32) -> ImageBuf {
    let values = (0..width * height * 3).map(|i| from_f64(0.02 + (i % 97) as f64 / 80.0));
    ImageBuf::from_data(width, height, values.collect())
}

/// Give `run` a film chain for `image`, with every effect on or off.
fn with_chain<R>(
    image: &ImageBuf,
    effects: bool,
    run: impl FnOnce(&FilmChainParams<'_>) -> R,
) -> R {
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let log_exposure = [-3.0, -1.0, 1.0];
    let curves = [[0.0; 3], [1.0; 3], [2.0; 3]];
    let spectrum = [1.0; N_WAVELENGTHS];
    let dyes = [[0.01; 3]; N_WAVELENGTHS];
    let diffusion = DiffusionGpuPlan {
        d: 2,
        small_w: image.width.div_ceil(2),
        small_h: image.height.div_ceil(2),
        p_s: 0.2,
        sigmas: vec![1.0, 3.0],
        coeffs: vec![[0.5; 3]; 2],
    };
    let mut chain = FilmChainParams {
        image,
        front: FrontPass::Mallett2019 { matrix: identity },
        film_log_exposure: &log_exposure,
        film_density_curves_normalized: &curves,
        film_gamma: 1.0,
        film_channel_density: &dyes,
        film_base_density: &spectrum,
        print_illuminant: &spectrum,
        print_sensitivity: &dyes,
        print_normalization_factor: 1.0,
        print_log_exposure: &log_exposure,
        print_density_curves: &curves,
        print_gamma: 1.0,
        print_channel_density: &dyes,
        print_base_density: &spectrum,
        preflash: [0.0; 3],
        viewing_illuminant: &spectrum,
        scan_normalization: 10.0,
        scan_xyz_to_rgb: &identity,
        bw_xyz_remap: None,
        scan_film: false,
        halation: None,
        dir_couplers: None,
        grain: None,
        glare: None,
        gamut: None,
        unsharp: None,
        camera_lens_blur_px: None,
        scanner_lens_blur_px: None,
        highlight_boost: None,
        diffusion: None,
        enlarger_diffusion: None,
        print_exposure_scale: 1.0,
        output_cctf_encoding: true,
        output_color_space: "sRGB",
    };
    if effects {
        chain.halation = Some(HalationGpuParams {
            scatter_amount: 0.5,
            scatter_core_px: 1.0,
            scatter_tail_px: 2.0,
            scatter_tail_weight: [0.5; 3],
            halation_amount: 1.0,
            halation_strength_avg: 0.1,
            halation_a_tot: [0.1; 3],
            halation_first_sigma_px: 3.0,
            halation_n_bounces: 2,
            halation_bounce_decay: 0.5,
            halation_renormalize: true,
        });
        chain.dir_couplers = Some(DirCouplersGpuParams {
            couplers_matrix_scaled: [[0.2; 3]; 3],
            density_max: [2.0; 3],
            is_positive: false,
            diffusion_size_px: 1.0,
            diffusion_tail_px: 4.0,
            diffusion_tail_weight: 0.1,
            density_curves_0: &curves,
            log_exposure: &log_exposure,
            gamma_factor: 1.0,
        });
        chain.grain = Some(GrainGpuParams {
            density_min: [0.03; 3],
            density_max: [2.2; 3],
            n_particles_per_pixel: [100.0; 3],
            grain_uniformity: [0.97; 3],
            n_sub_layers: 1,
            base_seed: 1,
            grain_blur: 0.7,
            monochrome: false,
        });
        chain.glare = Some(GlareGpuParams {
            mu: -4.0,
            sigma: 0.5,
            blur_px: 0.5,
            base_seed: 2,
            rgb_offset: [0.01; 3],
        });
        chain.gamut = Some(GamutGpuParams {
            mode: 0,
            knee: [0.8, 1.2, 1.2],
            lightness: None,
            l_white: 1.0,
            l_min: 0.0,
            l_max: 1.0,
            cmax: &[],
            n_l: 0,
            n_h: 0,
        });
        chain.unsharp = Some(UnsharpGpuParams {
            sigma_px: 0.7,
            amount: 0.7,
        });
        chain.camera_lens_blur_px = Some(1.0);
        chain.scanner_lens_blur_px = Some(0.8);
        chain.highlight_boost = Some(HighlightBoostGpuParams {
            boost_ev: 1.0,
            boost_range: 0.3,
            protect_ev: 1.0,
        });
        chain.diffusion = Some(diffusion.clone());
        chain.enlarger_diffusion = Some(diffusion);
    }
    run(&chain)
}

/// Start to render a small image, without checking the device first.
fn start(gpu: &WgpuBackend) -> PendingImage {
    with_chain(&image(8, 8), false, |chain| gpu.submit_film_chain(chain))
}

fn finish<T>(
    gpu: &WgpuBackend,
    read: impl Future<Output = Result<T, GpuError>>,
) -> Result<T, GpuError> {
    gpu.device.block_on(read, GpuDevice::WAIT_LIMIT)
}

fn assert_lost<T>(result: Result<T, GpuError>) {
    match result {
        Err(GpuError::DeviceLost(_)) => {}
        Err(error) => panic!("expected a lost device, got: {error}"),
        Ok(_) => panic!("expected a lost device, got a result"),
    }
}

#[test]
fn a_working_device_returns_the_image() {
    finishes(|| {
        let gpu = gpu();
        let image = finish(&gpu, start(&gpu).read()).unwrap();
        assert_eq!((image.width, image.height, image.data.len()), (8, 8, 192));
    });
}

#[test]
fn zero_copy_buffers_give_the_same_image() {
    finishes(|| {
        let copying = gpu_with(|adapter| wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        });
        let zero_copy = zero_copy_gpu();
        let expected = finish(&copying, start(&copying).read()).unwrap();
        let image = finish(&zero_copy, start(&zero_copy).read()).unwrap();
        assert_eq!(image.data, expected.data);
    });
}

#[test]
fn a_lost_device_with_zero_copy_buffers_returns_an_error() {
    finishes(|| {
        let gpu = zero_copy_gpu();
        let pending = start(&gpu);
        gpu.device.destroy();
        assert_lost(finish(&gpu, pending.read()));
        assert_lost(finish(&gpu, start(&gpu).read()));
    });
}

#[test]
fn a_validation_error_is_returned_every_time() {
    finishes(|| {
        let gpu = gpu_with_limits(wgpu::Limits {
            max_compute_invocations_per_workgroup: 128,
            ..Default::default()
        });
        // The second render must not reuse a pipeline that failed to compile.
        for _ in 0..2 {
            match finish(&gpu, start(&gpu).read()) {
                Err(GpuError::Validation(message)) => {
                    assert!(message.contains("workgroup"), "{message}");
                }
                Err(error) => panic!("expected a validation error, got: {error}"),
                Ok(_) => panic!("a limited device rendered the image"),
            }
        }
    });
}

#[test]
fn a_buffer_that_cannot_be_mapped_returns_an_error() {
    finishes(|| {
        let gpu = gpu();
        let read = gpu.device.submit_and_read(|| {
            vec![gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("not readable"),
                size: 16,
                usage: wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })]
        });
        let error = finish(&gpu, read.read()).unwrap_err();
        assert!(matches!(error, GpuError::Validation(_)), "{error}");
    });
}

#[test]
fn a_canceled_mapping_returns_an_error() {
    finishes(|| {
        let gpu = gpu();
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let read = gpu.device.submit_and_read(|| vec![buffer.clone()]);
        // This cancels the mapping, which has not finished yet.
        buffer.unmap();
        assert_eq!(finish(&gpu, read.read()).unwrap_err(), GpuError::Map);
    });
}

#[test]
fn rendering_on_a_lost_device_returns_an_error() {
    finishes(|| {
        let gpu = gpu();
        gpu.device.destroy();
        assert_lost(finish(&gpu, start(&gpu).read()));
        // Still an error once wgpu has reported the loss.
        gpu.poll().unwrap();
        assert_lost(finish(&gpu, start(&gpu).read()));
    });
}

#[test]
fn losing_the_device_before_the_result_is_read_returns_an_error() {
    finishes(|| {
        let gpu = gpu();
        let pending = start(&gpu);
        gpu.device.destroy();
        assert_lost(finish(&gpu, pending.read()));
    });
}

#[test]
fn a_lost_device_wakes_a_read_that_is_waiting() {
    finishes(|| {
        let gpu = gpu();
        let pending = start(&gpu);
        let reader = std::thread::spawn(move || pollster::block_on(pending.read()));
        // Nothing has polled the device yet, so the read is still waiting.
        std::thread::sleep(Duration::from_millis(100));
        assert!(!reader.is_finished());
        gpu.device.destroy();
        gpu.poll().unwrap();
        while !reader.is_finished() {
            gpu.poll().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_lost(reader.join().unwrap());
    });
}

#[test]
fn a_blocking_read_stops_waiting_at_its_limit() {
    finishes(|| {
        let gpu = gpu();
        let never = std::future::pending::<Result<(), GpuError>>();
        let result = gpu.device.block_on(never, Duration::from_millis(20));
        assert_eq!(result, Err(GpuError::Timeout));
    });
}

/// WebGPU's default limits allow only 256 invocations per workgroup.
#[test]
fn default_limits_render_the_same_image() {
    finishes(|| {
        let small = gpu_with_limits(wgpu::Limits::default());
        let large = gpu_with(|adapter| wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        });
        assert_eq!(small.device.workgroup_size, 256);
        assert_eq!(large.device.workgroup_size, 1024);
        let image = image(150, 101);
        for effects in [false, true] {
            let render = |gpu: &WgpuBackend| {
                let pending = with_chain(&image, effects, |c| gpu.start_film_chain(c)).unwrap();
                finish(gpu, pending.read()).unwrap()
            };
            let (a, b) = (render(&small), render(&large));
            let different = a.data.iter().zip(&b.data).filter(|(a, b)| a != b).count();
            assert_eq!(different, 0, "effects: {effects}");
            assert!(a.data.iter().any(|value| *value != a.data[0]));
        }
    });
}

#[test]
fn default_limits_are_enough_for_2_megapixels_but_not_12() {
    let defaults = wgpu::Limits::default();
    assert_eq!(WgpuBackend::requirements(1600, 1250).limits, defaults);

    let requirements = WgpuBackend::requirements(4000, 3000);
    assert!(requirements.features.is_empty());
    let expected = wgpu::Limits {
        max_compute_invocations_per_workgroup: 1024,
        max_compute_workgroup_size_x: 1024,
        max_storage_buffer_binding_size: 144_000_000,
        ..defaults
    };
    assert_eq!(requirements.limits, expected);

    finishes(|| {
        let gpu = gpu_with_limits(wgpu::Limits::default());
        // The limits are checked before the pixels are read.
        let image = ImageBuf {
            width: 4000,
            height: 3000,
            data: Vec::new(),
        };
        for (effects, name, needed, available) in [
            (true, "max_compute_invocations_per_workgroup", 1024, 256),
            (
                false,
                "max_storage_buffer_binding_size",
                144_000_000,
                134_217_728,
            ),
        ] {
            let result = with_chain(&image, effects, |chain| gpu.start_film_chain(chain));
            let expected = GpuError::Limit {
                name,
                needed,
                available,
            };
            assert_eq!(result.err(), Some(expected));
        }
    });
}

/// Devices with exactly the limits that the engine asks for can render, and
/// lowering any one by 1 makes the engine and wgpu reject the work.
#[test]
fn the_required_limits_are_exact() {
    type Lower = fn(&mut wgpu::Limits);
    let lower: [(&str, Lower); 9] = [
        ("max_compute_invocations_per_workgroup", |l| {
            l.max_compute_invocations_per_workgroup -= 1
        }),
        ("max_compute_workgroup_size_x", |l| {
            l.max_compute_workgroup_size_x -= 1
        }),
        ("max_compute_workgroup_size_y", |l| {
            l.max_compute_workgroup_size_y -= 1
        }),
        ("max_compute_workgroup_storage_size", |l| {
            l.max_compute_workgroup_storage_size -= 1
        }),
        ("max_storage_buffers_per_shader_stage", |l| {
            l.max_storage_buffers_per_shader_stage -= 1
        }),
        ("max_storage_buffer_binding_size", |l| {
            l.max_storage_buffer_binding_size -= 1
        }),
        ("max_buffer_size", |l| l.max_buffer_size -= 1),
        ("max_compute_workgroups_per_dimension", |l| {
            l.max_compute_workgroups_per_dimension -= 1
        }),
        ("max_texture_dimension_2d", |l| {
            l.max_texture_dimension_2d -= 1
        }),
    ];
    finishes(move || {
        let image = image(512, 384);
        let values = 512 * 384 * 3u32;
        for size in [256, 1024] {
            let exact = wgpu::Limits {
                max_compute_invocations_per_workgroup: size,
                max_compute_workgroup_size_x: size,
                max_compute_workgroup_size_y: 16,
                max_compute_workgroup_storage_size: 1024,
                max_storage_buffers_per_shader_stage: 8,
                max_storage_buffer_binding_size: values * 4,
                max_buffer_size: u64::from(values) * 4,
                max_compute_workgroups_per_dimension: values.div_ceil(size),
                max_texture_dimension_2d: 512,
                ..Default::default()
            };
            let gpu = gpu_with_limits(exact.clone());
            let mut preview = None;
            let pending =
                with_chain(&image, true, |chain| gpu.start_preview(chain, &mut preview)).unwrap();
            finish(&gpu, pending.finish()).unwrap();

            for (name, lower) in lower {
                let mut limits = exact.clone();
                lower(&mut limits);
                let gpu = gpu_with_limits(limits);
                let mut preview = None;
                let checked =
                    with_chain(&image, true, |chain| gpu.start_preview(chain, &mut preview));
                // A device that could use larger workgroups would not need more
                // of them, so the error names the size of a workgroup.
                let named = if size == 256 && name == "max_compute_workgroups_per_dimension" {
                    "max_compute_invocations_per_workgroup"
                } else {
                    name
                };
                match checked {
                    Err(GpuError::Limit { name, .. }) => assert_eq!(name, named, "{size}"),
                    Err(error) => panic!("{name}, {size}: {error}"),
                    Ok(_) => panic!("{name}, {size}: the limit was not checked"),
                }
                assert!(preview.is_none());

                // Only browsers enforce this limit. wgpu 24 does not check it.
                if name == "max_compute_workgroup_storage_size" {
                    continue;
                }

                let pending = with_chain(&image, true, |chain| {
                    gpu.submit_preview(chain, &mut preview)
                });
                match finish(&gpu, pending.finish()) {
                    Err(GpuError::Validation(_)) => {}
                    other => panic!("{name}, {size}: {other:?}"),
                }
            }
        }
    });
}

#[test]
fn a_panic_leaves_no_error_scope_open() {
    finishes(|| {
        let gpu = gpu();
        gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let work = std::panic::AssertUnwindSafe(|| {
            gpu.device.with_scopes(|| -> () { panic!("expected") })
        });
        assert!(std::panic::catch_unwind(work).is_err());
        let _invalid = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 4,
            usage: wgpu::BufferUsages::empty(),
            mapped_at_creation: false,
        });
        // An open engine scope would have caught this error instead.
        assert!(pollster::block_on(gpu.device.pop_error_scope()).is_some());
    });
}

#[test]
fn a_reported_loss_reaches_renders_and_reads() {
    finishes(|| {
        let gpu = gpu();
        let pending = start(&gpu);
        let reader = std::thread::spawn(move || pollster::block_on(pending.read()));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!reader.is_finished());
        assert_eq!(gpu.device_lost(), None);

        gpu.report_device_lost("unknown: test");
        let lost = GpuError::DeviceLost("unknown: test".into());
        assert_eq!(reader.join().unwrap().err(), Some(lost.clone()));
        assert_eq!(gpu.device_lost(), Some(lost.clone()));
        let image = image(8, 8);
        let render = with_chain(&image, false, |chain| gpu.start_film_chain(chain));
        assert_eq!(render.err(), Some(lost.clone()));
        let preview = with_chain(&image, false, |chain| gpu.start_preview(chain, &mut None));
        assert_eq!(preview.err(), Some(lost));
    });
}

fn render_preview(
    gpu: &WgpuBackend,
    image: &ImageBuf,
    effects: bool,
    preview: &mut Option<PreviewTexture>,
) -> bool {
    let pending = with_chain(image, effects, |chain| gpu.start_preview(chain, preview)).unwrap();
    let new = pending.is_new_texture();
    finish(gpu, pending.finish()).unwrap();
    new
}

fn counts(gpu: &WgpuBackend) -> [isize; 5] {
    let counts = &gpu.device.counts;
    [
        &counts.readable_buffers,
        &counts.mappings,
        &counts.cpu_copies,
        &counts.live_buffers,
        &counts.live_textures,
    ]
    .map(|count| count.load(std::sync::atomic::Ordering::SeqCst))
}

#[test]
fn a_preview_reads_nothing_back() {
    finishes(|| {
        for gpu in [gpu(), zero_copy_gpu()] {
            let image = image(100, 70);
            let mut preview = None;
            assert!(render_preview(&gpu, &image, true, &mut preview));
            assert!(!render_preview(&gpu, &image, false, &mut preview));
            assert_eq!(counts(&gpu), [0, 0, 0, 0, 1]);

            // The same counts do notice a read.
            finish(&gpu, start(&gpu).read()).unwrap();
            assert_eq!(counts(&gpu), [1, 1, 1, 0, 1]);
            drop(preview);
            assert_eq!(counts(&gpu), [1, 1, 1, 0, 0]);
        }
    });
}

#[test]
fn a_lost_device_fails_a_preview() {
    finishes(|| {
        let gpu = gpu();
        let image = image(8, 8);
        let mut preview = None;
        gpu.device.destroy();
        let pending = with_chain(&image, false, |chain| {
            gpu.start_preview(chain, &mut preview)
        })
        .unwrap();
        assert_lost(finish(&gpu, pending.finish()));
        // wgpu reports the loss the next time the device is polled.
        gpu.poll().unwrap();
        assert!(gpu.device_lost().is_some());
    });
}

#[test]
fn a_preview_that_is_not_srgb_is_an_error() {
    finishes(|| {
        let gpu = gpu();
        let image = image(8, 8);
        for (color_space, encoded) in [("ProPhoto RGB", true), ("sRGB", false)] {
            let result = with_chain(&image, false, |chain| {
                let chain = FilmChainParams {
                    image: chain.image,
                    front: FrontPass::Mallett2019 {
                        matrix: [[1.0; 3]; 3],
                    },
                    diffusion: None,
                    enlarger_diffusion: None,
                    output_color_space: color_space,
                    output_cctf_encoding: encoded,
                    ..*chain
                };
                gpu.start_preview(&chain, &mut None)
            });
            assert!(matches!(result.err(), Some(GpuError::Unsupported(_))));
        }
    });
}

/// The stored bytes are sRGB-encoded, and sampling the view decodes them.
#[test]
fn a_known_color_is_stored_encoded_and_sampled_as_linear() {
    const SAMPLE: &str = "
        @group(0) @binding(0) var preview: texture_2d<f32>;
        @group(0) @binding(1) var<storage, read_write> color: vec4<f32>;
        @compute @workgroup_size(1)
        fn main() { color = textureLoad(preview, vec2(1, 1), 0); }";
    finishes(|| {
        let gpu = gpu();
        let device = &gpu.device;
        let bytes = [188u8, 64, 5];
        let texture = PreviewTexture::new(device, 3, 2);
        let usage = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST;
        let read = device.submit_and_read(|| {
            let values: Vec<f32> = (0..18).map(|i| bytes[i % 3] as f32 / 255.0).collect();
            let rgb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&values),
                usage: wgpu::BufferUsages::STORAGE,
            });
            let buffer = |size, usage| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size,
                    usage,
                    mapped_at_creation: false,
                })
            };
            let sampled = buffer(
                16,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            );
            let (stored, linear) = (buffer(512, usage), buffer(16, usage));

            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(SAMPLE.into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                cache: None,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(texture.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: sampled.as_entire_binding(),
                    },
                ],
            });

            let mut encoder = device.create_command_encoder(&Default::default());
            gpu.encode_preview(&mut encoder, &rgb, texture.texture());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            encoder.copy_buffer_to_buffer(&sampled, 0, &linear, 0, 16);
            encoder.copy_texture_to_buffer(
                texture.texture().as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &stored,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: None,
                    },
                },
                texture.texture().size(),
            );
            device.queue.submit(Some(encoder.finish()));
            vec![stored, linear]
        });
        let data = finish(&gpu, read.read()).unwrap();

        let stored: &[u8] = bytemuck::cast_slice(&data[0]);
        for row in [&stored[..12], &stored[256..268]] {
            assert_eq!(row, [188, 64, 5, 255].repeat(3));
        }
        for (linear, byte) in data[1].iter().zip(bytes) {
            let encoded = byte as f32 / 255.0;
            let expected = if encoded <= 0.04045 {
                encoded / 12.92
            } else {
                ((encoded + 0.055) / 1.055).powf(2.4)
            };
            assert!((linear - expected).abs() < 1e-3, "{linear} {expected}");

            // egui-wgpu encodes the sample again before it draws it.
            let drawn = if *linear < 0.0031308 {
                linear * 12.92
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            assert_eq!((drawn * 255.0).round() as u8, byte);
        }
    });
}

/// wgpu counts the buffers, textures, and memory that it has allocated. Those
/// counts must not grow from one round of renders to the next.
#[test]
fn repeated_previews_do_not_use_more_gpu_memory() {
    finishes(|| {
        let gpu = gpu();
        let images = [
            image(64, 48),
            image(300, 200),
            image(64, 48),
            image(160, 90),
        ];
        let mut preview = None;
        let mut rounds = Vec::new();
        for _ in 0..20 {
            for image in &images {
                for effects in [false, true] {
                    render_preview(&gpu, image, effects, &mut preview);
                    let [.., buffers, textures] = counts(&gpu);
                    assert_eq!((buffers, textures), (0, 1));
                }
            }
            let pending = with_chain(&images[1], true, |c| gpu.start_film_chain(c)).unwrap();
            finish(&gpu, pending.read()).unwrap();
            gpu.device.poll(wgpu::Maintain::Wait).unwrap();

            let hal = gpu.device.get_internal_counters().hal;
            rounds.push([
                hal.buffers.read(),
                hal.buffer_memory.read(),
                hal.textures.read(),
                hal.texture_memory.read(),
            ]);
        }
        println!("buffers, buffer memory, textures, texture memory:");
        println!("round 3: {:?}, round 20: {:?}", rounds[2], rounds[19]);
        assert!(rounds[0].iter().all(|count| *count > 0), "{rounds:?}");
        for round in &rounds[3..] {
            for (later, earlier) in round.iter().zip(rounds[2]) {
                assert!(*later <= earlier, "{rounds:?}");
            }
        }
    });
}
