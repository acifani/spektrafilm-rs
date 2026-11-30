//! Renders a preview to a GPU texture, without reading anything back.

use std::sync::Arc;

use super::WgpuBackend;
use crate::FilmChainParams;
use crate::gpu_device::{ErrorScope, GpuDevice, GpuError};
use crate::gpu_limits::preview_row_bytes;

/// A preview image on the GPU, ready to draw.
///
/// The format is [`PreviewTexture::FORMAT`], `Rgba8UnormSrgb`. The stored bytes
/// are sRGB-encoded, like those in an sRGB PNG, and alpha is 255. A shader that
/// samples [`PreviewTexture::view`] gets linear light, because the GPU decodes
/// the values. That is what egui-wgpu 0.31 expects from its textures: its shader
/// encodes the samples again before it draws them. So the view can go straight
/// to egui's `register_native_texture`.
///
/// Each value is the finished image's value, rounded to the nearest of 256
/// steps. Dropping this destroys the texture, so nothing may draw it afterwards.
pub struct PreviewTexture {
    gpu: Arc<GpuDevice>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl PreviewTexture {
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

    pub(super) fn new(gpu: &Arc<GpuDevice>, width: u32, height: u32) -> Self {
        let texture = gpu.create_texture(&wgpu::TextureDescriptor {
            label: Some("preview"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::FORMAT,
            // COPY_SRC lets tests and export checks read it.
            usage: wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self {
            gpu: Arc::clone(gpu),
            texture,
            view,
        }
    }

    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }
}

impl Drop for PreviewTexture {
    fn drop(&mut self) {
        self.gpu.destroy_texture(&self.texture);
    }
}

/// A preview that was submitted. The texture can be drawn right away, because
/// the GPU finishes the preview before it starts later work.
pub struct PendingPreview {
    gpu: Arc<GpuDevice>,
    scopes: Vec<ErrorScope>,
    new_texture: bool,
}

impl PendingPreview {
    /// True if there was no texture to reuse. The caller must then give the new
    /// view to whatever draws it, before it draws again.
    pub fn is_new_texture(&self) -> bool {
        self.new_texture
    }

    /// Wait for errors from this preview, without blocking or reading anything
    /// back. After an error, set the preview to `None` and do not draw it.
    ///
    /// In a browser, success does not mean that the device still works. See
    /// [`WgpuBackend::report_device_lost`].
    pub async fn finish(self) -> Result<(), GpuError> {
        self.gpu.check(self.scopes).await
    }
}

impl WgpuBackend {
    /// Start to render the film chain to a texture. This does not block or read
    /// anything back. [`PendingPreview::finish`] returns any error.
    ///
    /// If `preview` holds a texture of the right size on this device, this
    /// draws over it. Otherwise it creates a new one, and destroys any old one.
    ///
    /// The result must be sRGB, with `io.output_cctf_encoding` on. If it is not,
    /// if the device was lost, or if its limits are too low, this returns an
    /// error, starts no work, and leaves `preview` as it was.
    pub fn start_preview(
        &self,
        chain: &FilmChainParams<'_>,
        preview: &mut Option<PreviewTexture>,
    ) -> Result<PendingPreview, GpuError> {
        if chain.output_color_space != "sRGB" || !chain.output_cctf_encoding {
            return Err(GpuError::Unsupported(
                "a preview must be sRGB, with io.output_cctf_encoding on".into(),
            ));
        }
        self.check_chain(chain, true)?;
        Ok(self.submit_preview(chain, preview))
    }

    /// `start_preview`, without checking the settings or the device first.
    pub(super) fn submit_preview(
        &self,
        chain: &FilmChainParams<'_>,
        preview: &mut Option<PreviewTexture>,
    ) -> PendingPreview {
        let (width, height) = (chain.image.width, chain.image.height);
        let reusable = preview.as_ref().filter(|preview| {
            Arc::ptr_eq(&preview.gpu, &self.device)
                && (preview.texture.width(), preview.texture.height()) == (width, height)
        });
        let (new, scopes) = self.device.submit(|| {
            let new = match reusable {
                Some(_) => None,
                None => Some(PreviewTexture::new(&self.device, width, height)),
            };
            if let Some(target) = new.as_ref().or(reusable) {
                let (mut encoder, rgb) = self.encode_film_chain(chain, false);
                self.encode_preview(&mut encoder, &rgb, &target.texture);
                self.device.queue.submit(Some(encoder.finish()));
            }
            new
        });
        let new_texture = new.is_some();
        if new_texture {
            *preview = new;
        }
        PendingPreview {
            gpu: Arc::clone(&self.device),
            scopes,
            new_texture,
        }
    }

    /// Copy a finished image, which is packed f32 RGB, to a preview texture.
    /// Packing to a buffer first leaves the encoded values unchanged. A shader
    /// cannot write to an sRGB texture directly.
    pub(super) fn encode_preview(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        rgb: &wgpu::Buffer,
        texture: &wgpu::Texture,
    ) {
        let (width, height) = (texture.width(), texture.height());
        let row_bytes = preview_row_bytes(width);
        let packed = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("preview_packed"),
            size: row_bytes * u64::from(height),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let params = [width, height, row_bytes as u32 / 4, 0];
        let params = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("preview_params"),
                contents: bytemuck::cast_slice(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let pipeline = self.cached_pipeline(
            include_str!("../../../spektrafilm-shaders/wgsl/pack_preview.wgsl"),
            &[
                wgpu::BufferBindingType::Uniform,
                wgpu::BufferBindingType::Storage { read_only: true },
                wgpu::BufferBindingType::Storage { read_only: false },
            ],
        );
        let entries: Vec<_> = [&params, rgb, &packed]
            .into_iter()
            .zip(0..)
            .map(|(buffer, binding)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("preview_bg"),
            layout: &pipeline.layout,
            entries: &entries,
        });
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(width.div_ceil(16), height.div_ceil(16), 1);
        }
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &packed,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes as u32),
                    rows_per_image: Some(height),
                },
            },
            texture.as_image_copy(),
            texture.size(),
        );
    }
}
