// **The ladder's samples in offsets** (docs/projects/general-deep-zoom.md,
// section 13, item 6; `PlanGpu::ladder_offsets`).
//
// Appended after the planner's shader and `replay_delta.wgsl`. Past the
// radius absolute f32 resolves, the ladder tests a sample by its end
// relative to the view's centre: its word run absolutely to its
// reference's `m`, then the reference's chains by `ct_offsets`, the
// render's own arithmetic. A job is a sample -- a word, a start point and
// the reference it is carried by; the table holds the rows and the
// references (`scene::carried::RefTable`), written once a level.
//
//   lo_data[0 .. 4]             the jobs' count, a word's length, unused
//   lo_data[4 + 4j .. +4]       job j: its reference's record and block in
//                               the table, its start point's index, unused
//   lo_data[4 + 4J + j l .. +l] job j's word, oldest symbol first
//   lo_out[j]                   the end less the centre, and the squared
//                               distance from the sample at `m` to the
//                               nearest of the reference's bases

@group(2) @binding(0) var<storage, read> cylinders: array<f32>;
@group(2) @binding(1) var<storage, read> lo_data: array<u32>;
@group(2) @binding(2) var<storage, read> lo_points: array<vec2<f32>>;
@group(2) @binding(3) var<storage, read_write> lo_out: array<vec4<f32>>;

@compute @workgroup_size(64, 1, 1)
fn ladder_offsets(@builtin(global_invocation_id) gid: vec3<u32>) {
    let j = gid.x;
    let jobs = lo_data[0];
    if (j >= jobs) {
        return;
    }
    // Bounded, as the render bounds a word: a table that is not what the
    // jobs were made for cannot loop the GPU for long.
    let l = min(lo_data[1], 255u);
    let at = 4u + 4u * j;
    let b = lo_data[at];
    let blk = lo_data[at + 1u];
    let w = 4u + 4u * jobs + j * l;
    let m = min(u32(cylinders[blk]), l);
    var rng = rng_init(j, 0x9E3779B9u);
    var p = lo_points[lo_data[at + 2u]];
    for (var s = 0u; s < m; s = s + 1u) {
        p = ct_apply_symbol(p, lo_data[w + s], &rng, 0.0);
    }
    ct_forced_arm = -1;
    // How far the sample is from the reference it is carried by: past a
    // word's region at `m` its offset is as wrong as f32, and the ladder
    // refuses it.
    let per = 2u * (l - m) + 2u;
    let chains = min(u32(cylinders[blk + 1u]), 16u);
    var near = 3.0e38;
    for (var c = 0u; c < chains; c = c + 1u) {
        let o = blk + 2u + c * per;
        let g = p - vec2<f32>(cylinders[o], cylinders[o + 1u]);
        near = min(near, dot(g, g));
    }
    let rel = ct_offsets(p, b, blk, m, l);
    lo_out[j] = vec4<f32>(rel, near, 0.0);
}
