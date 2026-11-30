// Pack a finished f32 RGB image into RGBA8, for a copy to a texture. Each row
// starts at a multiple of `stride` pixels.

struct Params {
    width: u32,
    height: u32,
    stride: u32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> rgb: array<f32>;
@group(0) @binding(2) var<storage, read_write> pixels: array<u32>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let base = (gid.y * params.width + gid.x) * 3u;
    let color = vec4<f32>(rgb[base], rgb[base + 1u], rgb[base + 2u], 1.0);
    pixels[gid.y * params.stride + gid.x] = pack4x8unorm(color);
}
