//! Helpers for the tests that need a real GPU adapter.
//!
//! These are compiled only with the `gpu-tests` feature. They block, so a
//! browser build must not include them.

use crate::wgpu_backend::{PreviewTexture, WgpuBackend};

/// Create a device with the limits that the engine asks for at this size.
pub fn device(width: u32, height: u32) -> (wgpu::Device, wgpu::Queue) {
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
pub fn read_preview(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    preview: &PreviewTexture,
) -> Vec<u8> {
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
