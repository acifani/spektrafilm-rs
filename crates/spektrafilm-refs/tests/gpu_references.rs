#![cfg(all(feature = "precision-f64", feature = "gpu-tests"))]

//! Render the approved engine cases with the GPU backend and record how far
//! their 8-bit preview is from the native f64 reference.
//!
//! These checks need a GPU adapter. A software adapter is enough. They do not
//! apply the A5 limits yet: ticket 14 records the differences first.

use std::path::Path;

use spektrafilm_gpu::cpu_backend::CpuBackend;
use spektrafilm_gpu::wgpu_backend::{PreviewTexture, WgpuBackend};
use spektrafilm_refs::case;
use spektrafilm_refs::compare::{self, CompareMode, ImageView};
use spektrafilm_refs::engine;
use spektrafilm_refs::manifest::Manifest;
use spektrafilm_refs::refs_file;

fn device(width: u32, height: u32) -> (wgpu::Device, wgpu::Queue) {
    let requirements = WgpuBackend::requirements(width, height);
    let instance = wgpu::Instance::new(&Default::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("this test needs a GPU adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            required_features: requirements.features,
            required_limits: requirements.limits,
            ..Default::default()
        },
        None,
    ))
    .expect("creating the GPU device");
    (device, queue)
}

/// Read the RGB bytes of a preview. Alpha is always 255 and is dropped.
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

fn bytes_to_values(bytes: &[u8]) -> Vec<f64> {
    bytes.iter().map(|byte| f64::from(*byte) / 255.0).collect()
}

/// Render one case to a preview texture and return its RGB bytes.
fn render_preview(case: &case::CaseSpec, data: &Path) -> Vec<u8> {
    let pipeline = engine::build_pipeline(case, data).expect("build the case pipeline");
    let (device, queue) = device(case.width, case.height);
    let backend = WgpuBackend::from_device(device.clone(), queue.clone());
    let mut preview = None;
    let pending = pipeline
        .film_chain(&case::input_image(case), |chain| {
            backend.start_preview(chain, &mut preview)
        })
        .expect("start the film chain")
        .expect("start the preview");
    pollster::block_on(pending.finish()).expect("finish the preview");
    read_preview(&device, &queue, preview.as_ref().expect("preview texture"))
}

#[test]
fn gpu_preview_matches_the_approved_references() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let references = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../references");
    let manifest = Manifest::read(&references.join("manifest.json")).expect("read the manifest");
    let mut checked = 0;
    let mut worst = (0u8, String::new());

    for entry in &manifest.cases {
        if entry.mode != CompareMode::Pixel || entry.width > 2048 || entry.height > 2048 {
            continue;
        }
        let Some(case) = case::find_case(&entry.name) else {
            continue;
        };
        let reference_path = references.join(&entry.file);
        if !reference_path.is_file() {
            continue;
        }
        let reference = refs_file::read(&reference_path, entry.width, entry.height)
            .expect("read the reference");
        let candidate = bytes_to_values(&render_preview(&case, &data));
        let report = compare::compare_pixels(
            ImageView::new(entry.width, entry.height, &reference).expect("reference view"),
            ImageView::new(entry.width, entry.height, &candidate).expect("candidate view"),
            16,
            u16::MAX,
        )
        .expect("compare the images");
        println!(
            "{}: max_8bit_step={} mean_abs={:.6} matching={:.4}",
            entry.name,
            report.metrics.max_8bit_step,
            report.metrics.mean_abs_diff,
            report.metrics.matching_share
        );
        if report.metrics.max_8bit_step > worst.0 {
            worst = (report.metrics.max_8bit_step, entry.name.clone());
        }
        // A gross rendering error, not the A5 limit. The known GPU effect
        // difference is recorded and left open.
        assert!(
            report.metrics.matching_share > 0.5,
            "{} matches only {:.4} of the reference values",
            entry.name,
            report.metrics.matching_share
        );
        checked += 1;
    }
    assert!(checked >= 20, "only {checked} cases were checked");
    println!("worst case: {} at {} steps", worst.1, worst.0);
}

#[test]
fn gpu_preview_renders_photo_sized_halation() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut case = case::find_case("photo_flat").expect("photo_flat");
    case.params.film_render.halation.active = true;
    let pipeline = engine::build_pipeline(&case, &data).expect("build the case pipeline");
    let input = case::input_image(&case);
    let cpu = pipeline.process(input.clone(), &CpuBackend);
    let candidate = bytes_to_values(&render_preview(&case, &data));
    let report = compare::compare_pixels(
        ImageView::new(case.width, case.height, &cpu.data).expect("CPU view"),
        ImageView::new(case.width, case.height, &candidate).expect("GPU view"),
        16,
        u16::MAX,
    )
    .expect("compare the images");
    println!(
        "photo-sized halation {}x{}: max_8bit_step={} mean_abs={:.6} matching={:.4}",
        case.width,
        case.height,
        report.metrics.max_8bit_step,
        report.metrics.mean_abs_diff,
        report.metrics.matching_share
    );
    // A gross rendering error, not the A5 limit.
    assert!(
        report.metrics.matching_share > 0.5,
        "photo-sized halation matches only {:.4} of the CPU values",
        report.metrics.matching_share
    );
}
