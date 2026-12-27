// The path traced flame as the tail reads it (`renderer::flame_path`): its
// light in the lit picture's place, at the lit picture's density.

struct Out {
    // The background as the fog takes it, and the fog's strength.
    fog: vec4<f32>,
    fog_start: f32,
    // The density a covered pixel has where the sky shows; 0, no sky.
    sky_density: f32,
    width: u32,
    height: u32,
    // And what its colour takes to look there as it should.
    sky_scale: f32,
}

@group(0) @binding(0) var<uniform> op: Out;
@group(0) @binding(1) var traced: texture_2d<f32>;
@group(0) @binding(2) var lit: texture_2d<f32>;
@group(0) @binding(3) var surface_normal: texture_2d<f32>;
@group(0) @binding(4) var picture: texture_storage_2d<rgba32float, write>;

@compute @workgroup_size(8, 8, 1)
fn out_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= op.width || gid.y >= op.height) {
        return;
    }
    let at = vec2<i32>(gid.xy);
    let t = textureLoad(traced, at, 0);
    let l = textureLoad(lit, at, 0);
    let d = textureLoad(surface_normal, at, 0).w;
    var rgb = t.rgb;
    if (op.fog.w > 0.0 && d < 1.0e37) {
        rgb = mix(rgb, op.fog.rgb, 1.0 - exp(-op.fog.w * max(d - op.fog_start, 0.0)));
    }
    if (op.sky_density > 0.0 && t.a > 0.0) {
        textureStore(picture, at, vec4<f32>(rgb * op.sky_scale, op.sky_density));
        return;
    }
    textureStore(picture, at, vec4<f32>(mix(l.rgb, rgb, min(t.a, 1.0)), l.a));
}
