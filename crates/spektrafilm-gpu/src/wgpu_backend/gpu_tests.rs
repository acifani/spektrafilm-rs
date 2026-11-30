//! How the GPU engine reports errors. These tests need a GPU adapter, and fail
//! if there is none. A software adapter is enough.

use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Duration;

use super::*;
use crate::{FilmChainParams, FrontPass};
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

/// A GPU with these limits and features, on the first adapter.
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

/// A GPU with WebGPU's default limits, which are too low for the shaders.
fn limited_gpu() -> WgpuBackend {
    gpu_with(|_| Default::default())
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

/// Start to render a small gray image.
fn start(gpu: &WgpuBackend) -> PendingImage {
    let image = ImageBuf::from_data(8, 8, vec![from_f64(0.18); 8 * 8 * 3]);
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let log_exposure = [-3.0, -1.0, 1.0];
    let curves = [[0.0; 3], [1.0; 3], [2.0; 3]];
    let spectrum = [1.0; N_WAVELENGTHS];
    let dyes = [[0.5; 3]; N_WAVELENGTHS];
    gpu.start_film_chain(&FilmChainParams {
        image: &image,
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
        scan_normalization: 1.0,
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
    })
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
        let gpu = limited_gpu();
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
