// The light grid's counts made into what a ray reads
// (`renderer::light_grid`): each cell's optical depth, each 8-cell block's
// greatest, and the colours.

struct Pack {
    // Cells a side.
    n: u32,
    // The optical depth across a cell one sample brings.
    tau: f32,
    a: u32,
    b: u32,
}

@group(0) @binding(0) var<storage, read> counts: array<u32>;
@group(0) @binding(1) var<uniform> pack: Pack;
@group(0) @binding(2) var cells_out: texture_storage_3d<r32float, write>;
@group(0) @binding(3) var blocks_out: texture_storage_3d<r32float, write>;
@group(0) @binding(4) var colours_out: texture_storage_3d<rgba8unorm, write>;

// A colour cell's sums; nothing outside.
fn colour_sum(q: vec3<i32>) -> vec4<f32> {
    let m = i32(pack.n / 2u);
    if (any(q < vec3<i32>(0)) || any(q >= vec3<i32>(m))) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let at = pack.n * pack.n * pack.n + u32((q.z * m + q.y) * m + q.x) * 4u;
    return vec4<f32>(f32(counts[at]), f32(counts[at + 1u]), f32(counts[at + 2u]), f32(counts[at + 3u]));
}

// An invocation a block.
@compute @workgroup_size(4, 4, 4)
fn pack_main(@builtin(global_invocation_id) k: vec3<u32>) {
    var most = 0u;
    for (var i = 0u; i < 512u; i = i + 1u) {
        let c = k * 8u + vec3<u32>(i & 7u, (i >> 3u) & 7u, i >> 6u);
        let v = counts[(c.z * pack.n + c.y) * pack.n + c.x];
        most = max(most, v);
        textureStore(cells_out, c, vec4<f32>(f32(v) * pack.tau, 0.0, 0.0, 0.0));
    }
    textureStore(blocks_out, k, vec4<f32>(f32(most) * pack.tau, 0.0, 0.0, 0.0));
    if (most == 0u) {
        return;
    }
    for (var i = 0u; i < 64u; i = i + 1u) {
        let q = vec3<i32>(k * 4u + vec3<u32>(i & 3u, (i >> 2u) & 3u, i >> 4u));
        var s = colour_sum(q);
        // One sample in four brought a colour: a cell of few has its
        // neighbours'.
        if (s.w < 0.5) {
            for (var j = 0; j < 27; j = j + 1) {
                s = s + colour_sum(q + vec3<i32>(j % 3, (j / 3) % 3, j / 9) - vec3<i32>(1));
            }
        }
        // By its root: eight bits hold dark colours too.
        let rgb = sqrt(clamp(s.rgb / max(s.w * 100.0, 1.0), vec3<f32>(0.0), vec3<f32>(1.0)));
        textureStore(colours_out, q, vec4<f32>(rgb, 1.0));
    }
}
