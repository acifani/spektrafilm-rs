//! The device limits that the film chain needs.

use crate::gpu_device::GpuError;

/// What a device needs to render an image.
#[derive(Debug, Clone)]
pub struct GpuRequirements {
    pub features: wgpu::Features,
    /// At least WebGPU's default limits.
    pub limits: wgpu::Limits,
}

/// Most shaders have one dimension and run in workgroups of this size, if the
/// device allows it.
pub(crate) const LARGE_WORKGROUP: u32 = 1024;
/// The size for other devices, which is also WebGPU's default limit. The result
/// is the same, but each dispatch needs four times as many workgroups.
pub(crate) const SMALL_WORKGROUP: u32 = 256;

/// The size of one-dimensional workgroups on a device with these limits.
pub(crate) fn workgroup_size(limits: &wgpu::Limits) -> u32 {
    let largest = limits
        .max_compute_invocations_per_workgroup
        .min(limits.max_compute_workgroup_size_x);
    if largest >= LARGE_WORKGROUP {
        LARGE_WORKGROUP
    } else {
        SMALL_WORKGROUP
    }
}

macro_rules! needs {
    ($($limit:ident),* $(,)?) => {
        struct Needs {
            $($limit: u64,)*
        }

        impl Needs {
            fn check(&self, limits: &wgpu::Limits) -> Result<(), GpuError> {
                $(if self.$limit > u64::from(limits.$limit) {
                    return Err(GpuError::Limit {
                        name: stringify!($limit),
                        needed: self.$limit,
                        available: limits.$limit.into(),
                    });
                })*
                Ok(())
            }

            fn raise(&self, limits: &mut wgpu::Limits) {
                // No device can bind more than a u32 can count.
                $(limits.$limit = limits
                    .$limit
                    .max(self.$limit.min(u32::MAX.into()) as _);)*
            }
        }
    };
}

// The order in which limits are checked.
needs! {
    max_compute_invocations_per_workgroup,
    max_compute_workgroup_size_x,
    max_compute_workgroup_size_y,
    max_compute_workgroup_storage_size,
    max_storage_buffers_per_shader_stage,
    max_storage_buffer_binding_size,
    max_buffer_size,
    max_compute_workgroups_per_dimension,
    max_texture_dimension_2d,
}

/// Bytes in each row when a buffer is copied to a preview texture. Each pixel
/// has four bytes, and WebGPU rounds each row up to a multiple of 256 bytes.
pub(crate) fn preview_row_bytes(width: u32) -> u64 {
    (u64::from(width) * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT.into())
}

/// The parts of a render that decide which limits it needs.
pub(crate) struct Work {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) highlight_boost: bool,
    /// Whether the result is a preview texture.
    pub(crate) preview: bool,
    /// Size in bytes of the largest table that is bound, such as the color table.
    pub(crate) largest_table: u64,
}

impl Work {
    /// Every effect, with tables smaller than WebGPU's default limits.
    pub(crate) fn any_settings(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            highlight_boost: true,
            preview: true,
            largest_table: 0,
        }
    }

    fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// The most invocations that a one-dimensional shader needs. Highlight boost
    /// uses one for each channel of each pixel. Other shaders use one per pixel.
    fn invocations(&self) -> u64 {
        self.pixels() * if self.highlight_boost { 3 } else { 1 }
    }

    fn needs(&self, workgroup_size: u32) -> Needs {
        // Every image buffer has three f32 values per pixel.
        let mut largest_buffer = (self.pixels() * 12).max(self.largest_table);
        let mut texture_side = 0;
        if self.preview {
            largest_buffer =
                largest_buffer.max(preview_row_bytes(self.width) * u64::from(self.height));
            texture_side = self.width.max(self.height);
        }
        // Blurs and resizing use two-dimensional workgroups of 16x16.
        let grid = self.width.max(self.height).div_ceil(16);
        Needs {
            max_compute_invocations_per_workgroup: workgroup_size.into(),
            max_compute_workgroup_size_x: workgroup_size.into(),
            max_compute_workgroup_size_y: 16,
            // The highlight boost reduction: 256 f32 values.
            max_compute_workgroup_storage_size: if self.highlight_boost { 1024 } else { 0 },
            // scan_spectral.wgsl
            max_storage_buffers_per_shader_stage: 8,
            max_storage_buffer_binding_size: largest_buffer,
            max_buffer_size: largest_buffer,
            // The highlight boost reduction covers 2048 values per workgroup,
            // so it never needs the most workgroups.
            max_compute_workgroups_per_dimension: self
                .invocations()
                .div_ceil(workgroup_size.into())
                .max(grid.into()),
            max_texture_dimension_2d: texture_side.into(),
        }
    }

    /// The limits and features to request for a new device.
    pub(crate) fn requirements(&self) -> GpuRequirements {
        let mut limits = wgpu::Limits::default();
        let small = self.needs(SMALL_WORKGROUP);
        let workgroups = u64::from(limits.max_compute_workgroups_per_dimension);
        if small.max_compute_workgroups_per_dimension <= workgroups {
            small.raise(&mut limits);
        } else {
            self.needs(LARGE_WORKGROUP).raise(&mut limits);
        }
        GpuRequirements {
            features: wgpu::Features::empty(),
            limits,
        }
    }

    /// Check that a device with these limits can do the work.
    pub(crate) fn check(&self, limits: &wgpu::Limits) -> Result<(), GpuError> {
        if self.pixels() == 0 {
            return Err(GpuError::Unsupported("the image has no pixels".into()));
        }
        let mut needs = self.needs(workgroup_size(limits));
        let workgroups = u64::from(limits.max_compute_workgroups_per_dimension);
        if needs.max_compute_workgroups_per_dimension > workgroups {
            // With small workgroups, the size of a workgroup is what is too low.
            needs = self.needs(LARGE_WORKGROUP);
        }
        needs.check(limits)
    }
}
