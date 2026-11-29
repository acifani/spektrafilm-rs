struct U { time: f32, ev: f32, scale: f32, pad: f32 }
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var out: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(out))) {
        return;
    }
    if (id.x < 480u && id.y < 270u) {
        textureStore(out, id.xy, vec4<f32>(128.0, 64.0, 191.0, 255.0) / 255.0);
        return;
    }
    let p = vec2<f32>(id.xy) * u.scale;
    let w = 0.5 + 0.5 * sin(vec3<f32>(p.x * 0.02, p.y * 0.02, (p.x + p.y) * 0.012) + u.time * vec3<f32>(2.0, 3.0, 1.0));
    textureStore(out, id.xy, vec4<f32>(clamp(w * exp2(u.ev), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
