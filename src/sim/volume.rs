//! A 3D simulation drawn (docs/projects/simulation-3d.md, section 2.4):
//! its solid cells, each the shape of the space nearest to it, or a smooth
//! surface through the field -- seen through the solid camera and lit by
//! the terrain's rig, in the terrain's tiers ([`super::terrain`]), with the
//! shared path tracer (`escape::path_core`).
//!
//! The world is the lattice's space ([`lattice::place`]): neighbouring
//! cells one unit apart, z up, the block centred at [`centre`]'s point.
//!
//! What it is drawn from is one 3D texture, a texel a cell -- colour and
//! whether it is solid (`assembler::assemble_volume_cells`) -- that
//! anything may fill ([`VolumeRenderer::begin`]). From it are made:
//! - for the smooth style, the field on cubic voxels, softened;
//! - **bricks**: for each 8³ of them, whether it or its rim holds anything
//!   solid, which a ray steps over whole when not;
//! - **density**: how much of each place is solid, in mip levels, which
//!   the lit tier's occlusion reads.
//!
//! A ray goes from cell to cell across the faces between them, exact on
//! every lattice ([`faces_wgsl`]); through the smooth field in half-voxel
//! steps, the crossing bisected. A cut takes away a convex part of the
//! block -- a half space, a corner -- so along a ray it is one interval,
//! and what it opens is solid, in the cells' own colours.

use super::lattice;
use crate::config::sim::{SimLattice, VolumeStyle};
use crate::escape::path_core::{self, PathParamsGpu, PathSettings, PathSum};
use crate::escape::terrain::{create_output, pack_rig, Accumulation, TerrainParamsGpu, TerrainView, WALK_COMMON};
use crate::escape::terrain_tiers::TierSurface;
use wgpu::*;

/// Cells a brick's side holds.
const BRICK: u32 = 8;
/// Empty voxels about the smooth field, so its surface closes.
const BORDER: u32 = 2;
/// Steps a ray may take before it is called a miss: a guard.
const MAX_STEPS: u32 = 4096;

/// What a volume is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeShape {
    /// The grid, in cells.
    pub grid: [u32; 3],
    pub lattice: SimLattice,
    pub style: VolumeStyle,
    /// The smooth field's softness, in cells.
    pub softness: f32,
}

impl VolumeShape {
    /// The smooth field's voxels, and the place of their corner.
    fn voxels(&self) -> ([u32; 3], [f32; 3]) {
        let (lo, hi) = lattice::extent(self.lattice, self.grid);
        let s = lattice::spacing(self.lattice).map(|v| v as f32);
        let mut dims = [0; 3];
        let mut at = [0.0; 3];
        for a in 0..3 {
            let (first, last) = (lo[a] + 0.5 * s[a], hi[a] - 0.5 * s[a]);
            dims[a] = ((last - first).max(0.0) - 1e-3).ceil() as u32 + 1 + 2 * BORDER;
            at[a] = first - BORDER as f32 - 0.5;
        }
        (dims, at)
    }

    /// The traced texture's texels: the cells, or the voxels.
    fn traced(&self) -> [u32; 3] {
        match self.style {
            VolumeStyle::Cells => self.grid,
            VolumeStyle::Smooth => self.voxels().0,
        }
    }
}

/// The middle of a block.
pub fn centre(l: SimLattice, grid: [u32; 3]) -> [f32; 3] {
    let (lo, hi) = lattice::extent(l, grid);
    [0, 1, 2].map(|a| 0.5 * (lo[a] + hi[a]))
}

/// The longest side of a block, in space: what the camera's distances are
/// in terms of.
pub fn side(l: SimLattice, grid: [u32; 3]) -> f32 {
    let (lo, hi) = lattice::extent(l, grid);
    (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f32::max)
}

/// Why a block of this size cannot be drawn on this device.
pub fn allocation_error(device: &Device, shape: &VolumeShape) -> Option<String> {
    let most = device.limits().max_texture_dimension_3d;
    let t = shape.traced();
    (t.iter().any(|v| *v > most)).then(|| format!("a block of {} x {} x {} is past this device's 3D texture side of {most}", shape.grid[0], shape.grid[1], shape.grid[2]))
}

/// A lattice's cell faces: the plane a ray leaves a cell through, and the
/// cell a place is in, exactly. Written out a face at a time -- the faces
/// come in opposite pairs, but for the ones between HCP's layers, which
/// turn with the layer.
fn faces_wgsl(l: SimLattice) -> String {
    use std::fmt::Write;
    let vectors = |odd_layer: bool| -> Vec<[f64; 3]> {
        let c = [4i64, 4, 4 + i64::from(odd_layer)];
        let at = lattice::place(l, c);
        lattice::neighbours(l, false, odd_layer)
            .iter()
            .map(|o| {
                let q = lattice::place(l, [c[0] + o[0] as i64, c[1] + o[1] as i64, c[2] + o[2] as i64]);
                [q[0] - at[0], q[1] - at[1], q[2] - at[2]]
            })
            .collect()
    };
    let same = |a: &[f64; 3], b: &[f64; 3], k: f64| (0..3).all(|i| (a[i] - k * b[i]).abs() < 1e-9);
    let even = vectors(false);
    let mut pairs: Vec<[f64; 3]> = Vec::new();
    let mut singles: Vec<[f64; 3]> = Vec::new();
    for n in &even {
        if pairs.iter().any(|p| same(n, p, -1.0)) {
            continue;
        }
        if even.iter().any(|m| same(n, m, -1.0)) {
            pairs.push(*n);
        } else {
            singles.push(*n);
        }
    }
    let v = |n: &[f64; 3]| format!("vec3<f32>({:?}, {:?}, {:?})", n[0] as f32, n[1] as f32, n[2] as f32);
    let (mut leave, mut near) = (String::new(), String::new());
    for n in &pairs {
        let _ = writeln!(leave, "    vol_pair(&s, rel, d, {});", v(n));
        let _ = writeln!(near, "    vol_near_pair(&best, &to, rel, {});", v(n));
    }
    if !singles.is_empty() {
        let turn = "    let turn = vec3<f32>(vec2<f32>(1.0 - 2.0 * f32(c.z & 1)), 1.0);\n";
        leave.push_str(turn);
        near.push_str(turn);
        for n in &singles {
            let _ = writeln!(leave, "    vol_single(&s, rel, d, {} * turn);", v(n));
            let _ = writeln!(near, "    vol_near_single(&best, &to, rel, {} * turn);", v(n));
        }
    }
    // How far a cell reaches from its place, and the most a row and a
    // layer are shifted: what a brick's box allows for (`vol_brick_leave`).
    let s = lattice::spacing(l).map(|v| v as f32);
    let (row, layer) = lattice::shifts(l);
    let reach = match l {
        SimLattice::Cubic => [0.5, 0.5, 0.5],
        _ => [0.5f32, 0.71, 0.71],
    };
    format!(
        r#"
struct VolStep {{
    t: f32,
    n: vec3<f32>,
}};
// The two faces across n and -n: the one the ray goes out through.
fn vol_pair(s: ptr<function, VolStep>, rel: vec3<f32>, d: vec3<f32>, n: vec3<f32>) {{
    let a = dot(d, n);
    if (abs(a) > 1.0e-9) {{
        let g = select(-1.0, 1.0, a > 0.0);
        let t = (0.5 - g * dot(rel, n)) / abs(a);
        if (t < (*s).t) {{
            (*s).t = t;
            (*s).n = g * n;
        }}
    }}
}}
fn vol_single(s: ptr<function, VolStep>, rel: vec3<f32>, d: vec3<f32>, n: vec3<f32>) {{
    let a = dot(d, n);
    if (a > 1.0e-9) {{
        let t = (0.5 - dot(rel, n)) / a;
        if (t < (*s).t) {{
            (*s).t = t;
            (*s).n = n;
        }}
    }}
}}
// Where a ray leaves cell c, and toward which neighbour.
fn vol_leave(c: vec3<i32>, o: vec3<f32>, d: vec3<f32>) -> VolStep {{
    let rel = o - sim_place(c);
    var s = VolStep(1.0e30, vec3<f32>(0.0, 0.0, 1.0));
{leave}    return s;
}}
fn vol_near_pair(best: ptr<function, f32>, to: ptr<function, vec3<f32>>, rel: vec3<f32>, n: vec3<f32>) {{
    let a = dot(rel, n);
    if (abs(a) > *best) {{
        *best = abs(a);
        *to = select(-n, n, a > 0.0);
    }}
}}
fn vol_near_single(best: ptr<function, f32>, to: ptr<function, vec3<f32>>, rel: vec3<f32>, n: vec3<f32>) {{
    let a = dot(rel, n);
    if (a > *best) {{
        *best = a;
        *to = n;
    }}
}}
// The cell a place is in: from the one its layer and row name, over the
// faces it is beyond.
fn vol_cell_at(q: vec3<f32>) -> vec3<i32> {{
    var c = sim_settle(q);
    for (var k = 0; k < 4; k = k + 1) {{
        let rel = q - sim_place(c);
        var best = 0.500001;
        var to = vec3<f32>(0.0, 0.0, 0.0);
{near}        if (best <= 0.500001) {{
            break;
        }}
        c = sim_settle(sim_place(c) + to);
    }}
    return c;
}}
const VOL_SPACING: vec3<f32> = vec3<f32>({sx:?}, {sy:?}, {sz:?});
const VOL_SHIFT: vec3<f32> = vec3<f32>({hx:?}, {hy:?}, 0.0);
const VOL_REACH: vec3<f32> = vec3<f32>({rx:?}, {ry:?}, {rz:?});
"#,
        near = near.replace("    ", "        "),
        sx = s[0],
        sy = s[1],
        sz = s[2],
        hx = (row[0] + layer[0]) as f32,
        hy = (row[1] + layer[1]) as f32,
        rx = reach[0],
        ry = reach[1],
        rz = reach[2],
    )
}

/// What a volume's walk, relight and path tracer share. The uniform's rig
/// slots are the terrain's; of its others, 0 is the grid, 1 and 21 the
/// block's corners in space, 22..25 the cut's planes, 25.x their number,
/// 26 and 27 the smooth field's corner and voxels.
const SCENE_WGSL: &str = r#"
@group(0) @binding(1) var vol_cells: texture_3d<f32>;
@group(0) @binding(2) var vol_bricks: texture_3d<f32>;
@group(0) @binding(3) var vol_density: texture_3d<f32>;
@group(0) @binding(4) var vol_sampler: sampler;

const VOL_STEPS: u32 = __STEPS__u;

struct VolHit {
    hit: bool,
    t: f32,
    n: vec3<f32>,
    cell: vec3<i32>,
};
// A ray without an exactly level direction, which a box's sides divide by.
fn vol_dir(d: vec3<f32>) -> vec3<f32> {
    let s = select(vec3<f32>(-1.0, -1.0, -1.0), vec3<f32>(1.0, 1.0, 1.0), d >= vec3<f32>(0.0, 0.0, 0.0));
    return select(d, s * 1.0e-8, abs(d) < vec3<f32>(1.0e-8, 1.0e-8, 1.0e-8));
}
// Where a ray is inside a box: from x to y.
fn vol_clip(o: vec3<f32>, d: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec2<f32> {
    let e = vol_dir(d);
    let a = (lo - o) / e;
    let b = (hi - o) / e;
    let n = min(a, b);
    let f = max(a, b);
    return vec2<f32>(max(max(n.x, n.y), n.z), min(min(f.x, f.y), f.z));
}
// What a cut takes of a ray: from a to b, and the normal of what it opens.
struct VolCut {
    a: f32,
    b: f32,
    n: vec3<f32>,
};
fn vol_cut(o: vec3<f32>, d: vec3<f32>) -> VolCut {
    let none = VolCut(1.0e31, -1.0e31, vec3<f32>(0.0, 0.0, 1.0));
    let count = u32(params.fdata[25].x);
    if (count == 0u) {
        return none;
    }
    var c = VolCut(-1.0e30, 1.0e30, vec3<f32>(0.0, 0.0, 1.0));
    for (var i = 0u; i < min(count, 3u); i = i + 1u) {
        let m = params.fdata[22u + i];
        let h = dot(o, m.xyz) - m.w;
        let v = dot(d, m.xyz);
        if (abs(v) < 1.0e-9) {
            if (h <= 0.0) {
                return none;
            }
        } else if (v > 0.0) {
            c.a = max(c.a, -h / v);
        } else if (-h / v < c.b) {
            c.b = -h / v;
            c.n = m.xyz;
        }
    }
    if (!(c.a < c.b)) {
        return none;
    }
    return c;
}
fn vol_removed(q: vec3<f32>) -> bool {
    let count = u32(params.fdata[25].x);
    for (var i = 0u; i < min(count, 3u); i = i + 1u) {
        let m = params.fdata[22u + i];
        if (dot(q, m.xyz) <= m.w) {
            return false;
        }
    }
    return count > 0u;
}

//__STYLE__

// How open a surface point is: cones about its normal through the density
// levels, each step about twice as far as the last and as wide as it is
// far. What a cut took is open.
fn vol_occlusion(p: vec3<f32>, n: vec3<f32>, reach: f32) -> f32 {
    let side = normalize(select(vec3<f32>(0.0, n.z, -n.y), vec3<f32>(n.y, -n.x, 0.0), abs(n.z) < 0.6));
    let other = cross(n, side);
    var open = 0.0;
    for (var k = 0u; k < 5u; k = k + 1u) {
        var dir = n;
        if (k > 0u) {
            let sx = select(-1.0, 1.0, (k & 1u) == 1u);
            let sy = select(-1.0, 1.0, k > 2u);
            dir = normalize(0.6 * n + 0.57 * (sx * side + sy * other));
        }
        var through = 1.0;
        var r = 1.5;
        for (var i = 0u; i < 6u; i = i + 1u) {
            if (r > reach) {
                break;
            }
            let q = p + n * 0.5 + dir * r;
            if (!vol_removed(q)) {
                let solid = textureSampleLevel(vol_density, vol_sampler, vol_density_at(q), max(log2(r * 0.5), 0.0)).r;
                through = through * (1.0 - solid);
            }
            r = r * 1.8;
        }
        open = open + select(0.175, 0.3, k == 0u) * through;
    }
    return open;
}
"#;

const CELLS_WGSL: &str = r#"
fn vol_inside(c: vec3<i32>) -> bool {
    return all(c >= vec3<i32>(0, 0, 0)) && all(c < vec3<i32>(params.fdata[0].xyz));
}
fn vol_density_at(q: vec3<f32>) -> vec3<f32> {
    return ((q - 0.5 * VOL_SHIFT) / VOL_SPACING + vec3<f32>(0.5, 0.5, 0.5)) / (2.0 * vec3<f32>(textureDimensions(vol_density, 0)));
}
// Where a ray at t leaves the space that only the cells of brick b and its
// rim reach, or -1 outside it. A little short of its edges: a solid cell's
// face can lie on one, and a ray put there by rounding would be inside the
// cell already, its face never met.
fn vol_brick_leave(b: vec3<i32>, o: vec3<f32>, d: vec3<f32>, t: f32) -> f32 {
    let c = vec3<f32>(b * __BRICK__);
    let lo = (c - vec3<f32>(2.0, 2.0, 2.0)) * VOL_SPACING + VOL_SHIFT + VOL_REACH + 0.02;
    let hi = (c + vec3<f32>(f32(__BRICK__ + 1))) * VOL_SPACING - VOL_REACH - 0.02;
    let s = vol_clip(o, d, lo, hi);
    return select(-1.0, s.y, s.x <= t && t < s.y);
}
fn vol_trace(o: vec3<f32>, d: vec3<f32>, tmax: f32) -> VolHit {
    var out: VolHit;
    out.hit = false;
    out.t = tmax;
    let span = vol_clip(o, d, params.fdata[1].xyz - vec3<f32>(0.75, 0.75, 0.75), params.fdata[21].xyz + vec3<f32>(0.75, 0.75, 0.75));
    var t = max(span.x, 0.0);
    let end = min(span.y, tmax);
    if (!(t < end)) {
        return out;
    }
    let cut = vol_cut(o, d);
    var c = vol_cell_at(o + d * t);
    var n = -d;
    for (var k = 0u; k < VOL_STEPS; k = k + 1u) {
        if (!(t < end)) {
            break;
        }
        var solid = false;
        if (vol_inside(c)) {
            let b = c / __BRICK__;
            if (textureLoad(vol_bricks, b, 0).r < 0.5) {
                let e = vol_brick_leave(b, o, d, t);
                if (e > t + 1.0e-2) {
                    t = e;
                    c = vol_cell_at(o + d * t);
                    n = -d;
                    continue;
                }
            }
            solid = textureLoad(vol_cells, c, 0).a > 0.5;
        }
        let s = vol_leave(c, o, d);
        if (solid) {
            var at = -1.0;
            if (t < cut.a || t >= cut.b) {
                at = t;
            } else if (s.t > cut.b && cut.b < end) {
                at = cut.b;
                n = cut.n;
            }
            if (at >= 0.0) {
                out.hit = true;
                out.t = at;
                out.n = n;
                out.cell = c;
                return out;
            }
        }
        t = max(t, s.t);
        n = -s.n;
        c = sim_settle(sim_place(c) + s.n);
    }
    return out;
}
// The colour of the cell a surface point is on.
fn vol_colour(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let c = clamp(vol_cell_at(p - n * 0.01), vec3<i32>(0, 0, 0), vec3<i32>(params.fdata[0].xyz) - vec3<i32>(1, 1, 1));
    let v = textureLoad(vol_cells, c, 0).rgb;
    return v * v;
}
"#;

const SMOOTH_WGSL: &str = r#"
fn vol_uvw(q: vec3<f32>) -> vec3<f32> {
    return (q - params.fdata[26].xyz) / vec3<f32>(textureDimensions(vol_cells, 0));
}
fn vol_density_at(q: vec3<f32>) -> vec3<f32> {
    return (q - params.fdata[26].xyz) / (2.0 * vec3<f32>(textureDimensions(vol_density, 0)));
}
fn vol_field(q: vec3<f32>) -> vec4<f32> {
    return textureSampleLevel(vol_cells, vol_sampler, vol_uvw(q), 0.0);
}
fn vol_normal(q: vec3<f32>) -> vec3<f32> {
    let x = vec3<f32>(1.0, 0.0, 0.0);
    let y = vec3<f32>(0.0, 1.0, 0.0);
    let z = vec3<f32>(0.0, 0.0, 1.0);
    let g = vec3<f32>(
        vol_field(q - x).a - vol_field(q + x).a,
        vol_field(q - y).a - vol_field(q + y).a,
        vol_field(q - z).a - vol_field(q + z).a,
    );
    return normalize(g + vec3<f32>(0.0, 0.0, 1.0e-12));
}
fn vol_trace(o: vec3<f32>, d: vec3<f32>, tmax: f32) -> VolHit {
    var out: VolHit;
    out.hit = false;
    out.t = tmax;
    let base = params.fdata[26].xyz;
    let span = vol_clip(o, d, base + vec3<f32>(0.5, 0.5, 0.5), base + params.fdata[27].xyz - vec3<f32>(0.5, 0.5, 0.5));
    let start = max(span.x, 0.0);
    let end = min(span.y, tmax);
    if (!(start < end)) {
        return out;
    }
    let cut = vol_cut(o, d);
    var t = start;
    var last = start;
    // A ray that leaves a surface may begin a rounding under it.
    var left = false;
    for (var k = 0u; k < VOL_STEPS; k = k + 1u) {
        if (!(t < end)) {
            break;
        }
        if (t >= cut.a && t < cut.b) {
            if (!(cut.b < end)) {
                break;
            }
            t = cut.b;
            last = t;
            left = true;
            if (vol_field(o + d * t).a >= 0.5) {
                out.hit = true;
                out.t = t;
                out.n = cut.n;
                return out;
            }
            t = t + 0.5;
            continue;
        }
        let q = o + d * t;
        let b = vec3<i32>(floor((q - base) / f32(__BRICK__)));
        if (textureLoad(vol_bricks, b, 0).r < 0.5) {
            let lo = base + vec3<f32>(b * __BRICK__);
            let e = vol_clip(o, d, lo, lo + vec3<f32>(f32(__BRICK__))).y;
            left = true;
            last = max(t, e);
            t = max(e, t) + 1.0e-2;
            continue;
        }
        let v = vol_field(q).a;
        if (v < 0.5) {
            left = true;
        } else if (left || t > start + 1.5) {
            // Between the last step and this one.
            var a = last;
            var z = t;
            for (var j = 0u; j < 7u; j = j + 1u) {
                let m = 0.5 * (a + z);
                if (vol_field(o + d * m).a >= 0.5) {
                    z = m;
                } else {
                    a = m;
                }
            }
            if (!(z >= cut.a && z < cut.b)) {
                out.hit = true;
                out.t = z;
                out.n = vol_normal(o + d * z);
                return out;
            }
        }
        last = t;
        t = t + 0.5;
    }
    return out;
}
fn vol_colour(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let v = vol_field(p);
    return v.rgb / max(v.a, 1.0e-3);
}
"#;

const WALK_WGSL: &str = r#"
@group(0) @binding(5) var<storage, read_write> ifs_geom: array<vec4<u32>>;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.tile.z || gid.y >= params.tile.w) {
        return;
    }
    let idx = gid.y * params.tile.z + gid.x;
    let o = params.eye.xyz;
    let d = ifs_ray(params.tile.x + gid.x, params.tile.y + gid.y);
    // The camera's trace, then each light's shadow, through ONE call of
    // `vol_trace`, as the terrain's walk.
    var h: VolHit;
    var p = vec3<f32>(0.0, 0.0, 0.0);
    var n = vec3<f32>(0.0, 0.0, 1.0);
    var ao = 1.0;
    var sun = vec4<f32>(1.0, 1.0, 1.0, 1.0);
    var start = vec3<f32>(0.0, 0.0, 0.0);
    var li = 0u;
    var lights = false;
    loop {
        var to = o;
        var td = d;
        var tm = 1.0e30;
        if (lights) {
            var la: IfsLightAt;
            var found = false;
            loop {
                if (li >= ifs_light_count()) {
                    break;
                }
                la = ifs_light_at(li, p);
                if (dot(n, la.dir) > 0.0) {
                    found = true;
                    break;
                }
                li = li + 1u;
            }
            if (!found) {
                break;
            }
            to = start;
            td = la.dir;
            tm = min(la.dist, 1.0e30);
        }
        let traced = vol_trace(to, td, tm);
        if (lights) {
            sun[li] = select(1.0, 0.0, traced.hit);
            li = li + 1u;
            continue;
        }
        h = traced;
        if (!h.hit) {
            break;
        }
        p = o + d * h.t;
        n = h.n;
        ao = vol_occlusion(p, n, params.misc.z);
        if (!(ifs_shadow_strength() > 0.0)) {
            break;
        }
        start = p + n * vol_bias(p);
        lights = true;
    }
    if (!h.hit) {
        ifs_geom[idx] = vec4<u32>(0u, 0u, 0u, 0u);
    } else {
        ifs_geom[idx] = ifs_pack_geom(n, ao, sun, max(h.t, 1.0e-6));
    }
}
"#;

const BIAS_WGSL: &str = r#"
// How far off the surface a ray leaving it starts: past a position's
// rounding here.
fn vol_bias(p: vec3<f32>) -> f32 {
    return __BIAS__ + (length(p) + length(params.eye.xyz)) * 1.0e-6;
}
"#;

const RELIGHT_WGSL: &str = r#"
@group(0) @binding(6) var<storage, read> ifs_geom: array<vec4<u32>>;
@group(0) @binding(7) var out_tex: texture_storage_2d<rgba32float, write>;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.tile.z || gid.y >= params.tile.w) {
        return;
    }
    let g = ifs_geom[gid.y * params.tile.z + gid.x];
    let t = bitcast<f32>(g.w);
    let px = vec2<i32>(i32(gid.x), i32(gid.y));
    let dir = ifs_ray(params.tile.x + gid.x, params.tile.y + gid.y);
    if (!(t > 0.0)) {
        textureStore(out_tex, px, ifs_sky_seen(dir));
        return;
    }
    let p = params.eye.xyz + dir * t;
    let nz_ao = unpack2x16float(g.y);
    let n = vec3<f32>(unpack2x16float(g.x), nz_ao.x);
    let rgb = ifs_rig(vol_colour(p, n), n, nz_ao.y, unpack4x8unorm(g.z), dir, t, p);
    textureStore(out_tex, px, vec4<f32>(rgb, 1.0));
}
"#;

const PATH_WGSL: &str = r#"
fn pt_eye() -> vec3<f32> {
    return params.eye.xyz;
}
fn pt_scene_begin() {
}
fn pt_tile() -> vec4<u32> {
    return params.tile;
}
fn pt_scene_cast(o: vec3<f32>, d: vec3<f32>, t_end: f32, travelled: f32, kind: u32) -> PtHit {
    var tmax = 1.0e30;
    if (kind == PT_CAST_SHADOW) {
        tmax = min(t_end, 1.0e30);
    }
    let h = vol_trace(o, d, tmax);
    var out: PtHit;
    out.hit = h.hit;
    out.t = h.t;
    if (!h.hit || kind == PT_CAST_SHADOW) {
        return out;
    }
    let p = o + d * h.t;
    out.n = h.n;
    out.albedo = vec4<f32>(vol_colour(p, h.n), 1.0);
    out.f0 = pt.mat.x;
    out.rough = pt.mat.y;
    out.metal = ifs_metallic();
    out.bias = vol_bias(p);
    return out;
}
fn pt_sample(px: u32, py: u32) -> vec4<f32> {
    let j = pt_rand2() - vec2<f32>(0.5, 0.5);
    let ray = pt_ray(px, py, j.x, j.y);
    var none: PtHit;
    let traced = pt_path(ray.o, ray.d, none, true);
    if (pt_camera_missed) {
        return pt_sky_seen(ray.d);
    }
    return vec4<f32>(pt_clamp(traced), 1.0);
}
"#;

/// Everything made from the filled texture: the uniform's `src` and `dst`
/// sizes; `a` the pass's own.
const MAKE_COMMON: &str = r#"
struct MakeParams {
    src: vec4<u32>,
    dst: vec4<u32>,
    a: vec4<f32>,
};
@group(0) @binding(0) var<uniform> mk: MakeParams;
@group(0) @binding(1) var src_tex: texture_3d<f32>;
"#;

const BRICKS_WGSL: &str = r#"
@group(0) @binding(2) var dst_tex: texture_storage_3d<rgba8unorm, write>;
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid >= mk.dst.xyz)) {
        return;
    }
    let lo = max(vec3<i32>(gid) * __BRICK__ - vec3<i32>(1, 1, 1), vec3<i32>(0, 0, 0));
    let hi = min(vec3<i32>(gid) * __BRICK__ + vec3<i32>(__BRICK__ + 1), vec3<i32>(mk.src.xyz));
    var any_solid = 0.0;
    for (var z = lo.z; z < hi.z; z = z + 1) {
        for (var y = lo.y; y < hi.y; y = y + 1) {
            for (var x = lo.x; x < hi.x; x = x + 1) {
                any_solid = max(any_solid, step(0.5, textureLoad(src_tex, vec3<i32>(x, y, z), 0).a));
            }
        }
        if (any_solid > 0.0) {
            break;
        }
    }
    textureStore(dst_tex, vec3<i32>(gid), vec4<f32>(any_solid, 0.0, 0.0, 1.0));
}
"#;

const DENSITY_WGSL: &str = r#"
@group(0) @binding(2) var dst_tex: texture_storage_3d<rgba8unorm, write>;
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid >= mk.dst.xyz)) {
        return;
    }
    var sum = 0.0;
    for (var k = 0; k < 8; k = k + 1) {
        let p = vec3<i32>(gid) * 2 + vec3<i32>(k & 1, (k >> 1u) & 1, k >> 2u);
        if (all(p < vec3<i32>(mk.src.xyz))) {
            let v = textureLoad(src_tex, p, 0);
            // The first level counts the solid; the rest average.
            sum = sum + select(v.r, step(0.5, v.a), mk.a.x > 0.5);
        }
    }
    textureStore(dst_tex, vec3<i32>(gid), vec4<f32>(sum * 0.125, 0.0, 0.0, 1.0));
}
"#;

/// The smooth field's voxels from the cells: each the mean of those within
/// a unit of it, by nearness. On a cubic lattice, the cell itself.
const GATHER_WGSL: &str = r#"
@group(0) @binding(2) var dst_tex: texture_storage_3d<rgba16float, write>;
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid >= mk.dst.xyz)) {
        return;
    }
    let q = mk.a.xyz + vec3<f32>(gid) + vec3<f32>(0.5, 0.5, 0.5);
    let c0 = sim_settle(q);
    var sum = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var weight = 1.0e-6;
    for (var k = 0; k < 27; k = k + 1) {
        let c = c0 + vec3<i32>(k % 3, (k / 3) % 3, k / 9) - vec3<i32>(1, 1, 1);
        let w = max(1.0 - distance(q, sim_place(c)), 0.0);
        if (w > 1.0e-4) {
            weight = weight + w;
            if (all(c >= vec3<i32>(0, 0, 0)) && all(c < vec3<i32>(mk.src.xyz))) {
                sum = sum + w * textureLoad(src_tex, c, 0);
            }
        }
    }
    textureStore(dst_tex, vec3<i32>(gid), sum / weight);
}
"#;

/// A Gaussian along one axis (`a.w`) of `a.x` voxels; the outermost voxels
/// stay empty.
const BLUR_WGSL: &str = r#"
@group(0) @binding(2) var dst_tex: texture_storage_3d<rgba16float, write>;
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid >= mk.dst.xyz)) {
        return;
    }
    let p = vec3<i32>(gid);
    let n = vec3<i32>(mk.dst.xyz);
    if (any(p == vec3<i32>(0, 0, 0)) || any(p == n - vec3<i32>(1, 1, 1))) {
        textureStore(dst_tex, p, vec4<f32>(0.0, 0.0, 0.0, 0.0));
        return;
    }
    let axis = i32(mk.a.w);
    let along = vec3<i32>(select(0, 1, axis == 0), select(0, 1, axis == 1), select(0, 1, axis == 2));
    let sigma = max(mk.a.x, 1.0e-3);
    let r = min(i32(ceil(3.0 * sigma)), 12);
    var sum = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var weight = 0.0;
    for (var k = -r; k <= r; k = k + 1) {
        let w = exp(-0.5 * f32(k * k) / (sigma * sigma));
        weight = weight + w;
        let q = p + along * k;
        if (all(q >= vec3<i32>(0, 0, 0)) && all(q < n)) {
            sum = sum + w * textureLoad(src_tex, q, 0);
        }
    }
    textureStore(dst_tex, p, sum / weight);
}
"#;

/// The scene's WGSL for a lattice and a style, before a pass's own.
fn scene_wgsl(l: SimLattice, style: VolumeStyle, placed: bool) -> String {
    let (style, bias) = match style {
        VolumeStyle::Cells => (format!("{}\n{}\n{CELLS_WGSL}", lattice::wgsl(l), faces_wgsl(l)), "1.0e-3"),
        VolumeStyle::Smooth => (SMOOTH_WGSL.to_string(), "0.1"),
    };
    format!(
        "{}\n{}\n{}",
        WALK_COMMON.replace("//__IFS_RIG__", &crate::escape::assembler::ifs_rig_jittered(placed)),
        SCENE_WGSL.replace("__STEPS__", &MAX_STEPS.to_string()).replace("//__STYLE__", &style).replace("__BRICK__", &BRICK.to_string()),
        BIAS_WGSL.replace("__BIAS__", bias),
    )
}

pub fn assemble_walk(l: SimLattice, style: VolumeStyle, placed: bool) -> String {
    format!("{}\n{WALK_WGSL}", scene_wgsl(l, style, placed))
}

pub fn assemble_relight(l: SimLattice, style: VolumeStyle, placed: bool) -> String {
    format!("{}\n{RELIGHT_WGSL}", scene_wgsl(l, style, placed))
}

pub fn assemble_path(l: SimLattice, style: VolumeStyle, placed: bool) -> String {
    format!("{}\n{}\n{PATH_WGSL}", scene_wgsl(l, style, placed), path_core::PT_CORE_WGSL.replace("//__LENS_APPLY_RAY__", ""))
}

/// The passes that make the bricks, the density and the smooth field.
pub(crate) fn assemble_make(l: SimLattice) -> [(&'static str, String); 4] {
    let brick = BRICK.to_string();
    [
        ("Volume Bricks", format!("{MAKE_COMMON}\n{}", BRICKS_WGSL.replace("__BRICK__", &brick))),
        ("Volume Density", format!("{MAKE_COMMON}\n{DENSITY_WGSL}")),
        ("Volume Gather", format!("{MAKE_COMMON}\n{}\n{GATHER_WGSL}", lattice::wgsl(l))),
        ("Volume Blur", format!("{MAKE_COMMON}\n{BLUR_WGSL}")),
    ]
}

/// The walk, the relight, and -- once a view is path traced -- the path
/// tracer, for a rig with or without points and headlamps.
#[derive(Default)]
struct Rig {
    lit: Option<[ComputePipeline; 2]>,
    path: Option<ComputePipeline>,
}

/// The textures of one shape.
struct Held {
    shape: VolumeShape,
    /// What is filled; for the smooth style also what its blur ends in or
    /// passes through.
    cells: (Texture, TextureView),
    other: Option<(Texture, TextureView)>,
    bricks: (Texture, TextureView),
    density: Texture,
    density_all: TextureView,
    /// Whether the traced field is in `other`.
    swapped: bool,
}

impl Held {
    fn traced(&self) -> &TextureView {
        match (&self.other, self.swapped) {
            (Some(o), true) => &o.1,
            _ => &self.cells.1,
        }
    }
    fn destroy(&self) {
        self.cells.0.destroy();
        if let Some(o) = &self.other {
            o.0.destroy();
        }
        self.bricks.0.destroy();
        self.density.destroy();
    }
}

/// A volume's renderer, beside `escape::terrain::TerrainRenderer` under
/// the same tiers.
pub struct VolumeRenderer {
    make_layouts: [BindGroupLayout; 2],
    walk_layout: BindGroupLayout,
    relight_layout: BindGroupLayout,
    path_layout: BindGroupLayout,
    /// The lattice and style the pipelines are of.
    built: Option<(SimLattice, VolumeStyle)>,
    make: Option<[ComputePipeline; 4]>,
    rigs: [Rig; 2],
    sampler: Sampler,
    held: Option<Held>,
    version: u64,
    env: crate::escape::environment::EnvSlot,
    accum: Accumulation,
    path: PathSum,
    params: Buffer,
    geom: Buffer,
    geom_px: u32,
    output: (Texture, TextureView),
    out: (u32, u32),
    frame: (u32, u32),
    origin: (u32, u32),
    /// What the geometry record was walked from.
    walked: Option<String>,
}

fn pipeline(device: &Device, label: &str, layout: &BindGroupLayout, src: String) -> ComputePipeline {
    let module = device.create_shader_module(ShaderModuleDescriptor { label: Some(label), source: ShaderSource::Wgsl(src.into()) });
    let pl = device.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&pl),
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    })
}

fn texture(device: &Device, label: &str, size: [u32; 3], levels: u32, format: TextureFormat) -> (Texture, TextureView) {
    let t = device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D3,
        format,
        usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let v = t.create_view(&TextureViewDescriptor::default());
    (t, v)
}

impl VolumeRenderer {
    pub fn new(device: &Device, w: u32, h: u32) -> Self {
        let entry = |binding: u32, ty: BindingType| BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None };
        let uniform = |b: u32| entry(b, BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None });
        let storage = |b: u32, read_only: bool| entry(b, BindingType::Buffer { ty: BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None });
        let tex = |b: u32, view_dimension: TextureViewDimension| {
            entry(b, BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false })
        };
        let out = |b: u32, format: TextureFormat, view_dimension: TextureViewDimension| {
            entry(b, BindingType::StorageTexture { access: StorageTextureAccess::WriteOnly, format, view_dimension })
        };
        let sampler = |b: u32| entry(b, BindingType::Sampler(SamplerBindingType::Filtering));
        let layout = |label: &str, entries: &[BindGroupLayoutEntry]| device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(label), entries });
        let (d2, d3) = (TextureViewDimension::D2, TextureViewDimension::D3);
        let make = |format: TextureFormat| layout("Volume Make", &[uniform(0), tex(1, d3), out(2, format, d3)]);
        let scene = [uniform(0), tex(1, d3), tex(2, d3), tex(3, d3), sampler(4)];
        let with = |own: &[BindGroupLayoutEntry]| [&scene[..], own].concat();
        VolumeRenderer {
            make_layouts: [make(TextureFormat::Rgba8Unorm), make(TextureFormat::Rgba16Float)],
            walk_layout: layout("Volume Walk", &with(&[storage(5, false)])),
            relight_layout: layout("Volume Relight", &with(&[storage(6, true), out(7, TextureFormat::Rgba32Float, d2), tex(14, d2), sampler(15)])),
            path_layout: layout("Volume Path", &with(&[storage(8, false), uniform(9), storage(10, false), tex(14, d2), sampler(15)])),
            built: None,
            make: None,
            rigs: Default::default(),
            sampler: device.create_sampler(&SamplerDescriptor {
                label: Some("Volume"),
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..Default::default()
            }),
            held: None,
            version: 0,
            env: Default::default(),
            accum: Accumulation::new(device),
            path: PathSum::new(device, w * h),
            params: device.create_buffer(&BufferDescriptor {
                label: Some("Volume Params"),
                size: std::mem::size_of::<TerrainParamsGpu>() as u64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            geom: Self::create_geom(device, w * h),
            geom_px: w * h,
            output: create_output(device, w, h),
            out: (w, h),
            frame: (w, h),
            origin: (0, 0),
            walked: None,
        }
    }

    fn create_geom(device: &Device, px: u32) -> Buffer {
        device.create_buffer(&BufferDescriptor {
            label: Some("Volume Geometry"),
            size: px.max(1) as u64 * 16,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }

    /// The texture to fill with a volume of this shape, a texel a cell:
    /// for the cells' style `Rgba8Unorm`, the colour's square root and
    /// alpha 1 where solid; for the smooth one `Rgba16Float`, the colour
    /// times alpha, and alpha the field, 0.5 at the surface. Then
    /// [`Self::finish`].
    pub fn begin(&mut self, device: &Device, shape: VolumeShape) -> &TextureView {
        let kind = (shape.lattice, shape.style);
        if self.built != Some(kind) {
            self.rigs = Default::default();
            let layouts = [&self.make_layouts[0], &self.make_layouts[0], &self.make_layouts[1], &self.make_layouts[1]];
            let mut k = 0;
            self.make = Some(assemble_make(shape.lattice).map(|(label, src)| {
                k += 1;
                pipeline(device, label, layouts[k - 1], src)
            }));
            self.built = Some(kind);
        }
        if self.held.as_ref().is_none_or(|h| (h.shape.grid, h.shape.lattice, h.shape.style) != (shape.grid, shape.lattice, shape.style)) {
            if let Some(h) = self.held.take() {
                h.destroy();
            }
            let traced = shape.traced();
            let (cells, other) = match shape.style {
                VolumeStyle::Cells => (texture(device, "Volume Cells", shape.grid, 1, TextureFormat::Rgba8Unorm), None),
                VolumeStyle::Smooth => {
                    let both = [0, 1, 2].map(|a| traced[a].max(shape.grid[a]));
                    (
                        texture(device, "Volume Field A", both, 1, TextureFormat::Rgba16Float),
                        // Sampled by its own size, so exactly the voxels'.
                        Some(texture(device, "Volume Field B", both, 1, TextureFormat::Rgba16Float)),
                    )
                }
            };
            let half = traced.map(|v| v.div_ceil(2).max(1));
            let levels = (32 - half.iter().copied().max().unwrap_or(1).leading_zeros()).min(6);
            let (density, density_all) = texture(device, "Volume Density", half, levels, TextureFormat::Rgba8Unorm);
            self.held = Some(Held {
                shape,
                cells,
                other,
                bricks: texture(device, "Volume Bricks", traced.map(|v| v.div_ceil(BRICK)), 1, TextureFormat::Rgba8Unorm),
                density,
                density_all,
                swapped: false,
            });
        }
        let h = self.held.as_mut().expect("made above");
        h.shape = shape;
        &h.cells.1
    }

    /// Make the rest from the texture [`Self::begin`] gave. Submits its
    /// own work.
    pub fn finish(&mut self, device: &Device, queue: &Queue) {
        let (Some(h), Some(make)) = (self.held.as_mut(), self.make.as_ref()) else { return };
        let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Volume Make") });
        let layouts = &self.make_layouts;
        let mut pass = |which: usize, src: &TextureView, dst: &TextureView, from: [u32; 3], to: [u32; 3], a: [f32; 4]| {
            let words: Vec<u32> = [from[0], from[1], from[2], 0, to[0], to[1], to[2], 0].into_iter().chain(a.map(f32::to_bits)).collect();
            let buf = device.create_buffer(&BufferDescriptor {
                label: Some("Volume Make Params"),
                size: 48,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buf, 0, bytemuck::cast_slice(&words));
            let bg = device.create_bind_group(&BindGroupDescriptor {
                label: Some("Volume Make"),
                layout: &layouts[which / 2],
                entries: &[
                    BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
                    BindGroupEntry { binding: 1, resource: BindingResource::TextureView(src) },
                    BindGroupEntry { binding: 2, resource: BindingResource::TextureView(dst) },
                ],
            });
            let mut p = enc.begin_compute_pass(&ComputePassDescriptor { label: Some("Volume Make"), timestamp_writes: None });
            p.set_pipeline(&make[which]);
            p.set_bind_group(0, &bg, &[]);
            p.dispatch_workgroups(to[0].div_ceil(4), to[1].div_ceil(4), to[2].div_ceil(4));
        };
        let traced = h.shape.traced();
        h.swapped = false;
        if let Some(other) = &h.other {
            let (dims, at) = h.shape.voxels();
            pass(2, &h.cells.1, &other.1, h.shape.grid, dims, [at[0], at[1], at[2], 0.0]);
            h.swapped = true;
            if h.shape.softness > 0.0 {
                for axis in 0..3 {
                    let (from, to) = if h.swapped { (&other.1, &h.cells.1) } else { (&h.cells.1, &other.1) };
                    pass(3, from, to, dims, dims, [h.shape.softness, 0.0, 0.0, axis as f32]);
                    h.swapped = !h.swapped;
                }
            }
        }
        let bricks = traced.map(|v| v.div_ceil(BRICK));
        pass(0, h.traced(), &h.bricks.1, traced, bricks, [0.0; 4]);
        let level = |k: u32| {
            h.density.create_view(&TextureViewDescriptor { label: Some("Volume Density Level"), base_mip_level: k, mip_level_count: Some(1), ..Default::default() })
        };
        let mut size = h.density.size();
        let mut from = [size.width, size.height, size.depth_or_array_layers];
        pass(1, h.traced(), &level(0), traced, from, [1.0, 0.0, 0.0, 0.0]);
        for k in 1..h.density.mip_level_count() {
            size = h.density.size().mip_level_size(k, TextureDimension::D3);
            let to = [size.width, size.height, size.depth_or_array_layers];
            pass(1, &level(k - 1), &level(k), from, to, [0.0; 4]);
            from = to;
        }
        queue.submit(std::iter::once(enc.finish()));
        self.version += 1;
    }

    fn write_params(&self, queue: &Queue, view: &TerrainView) {
        let shape = self.held.as_ref().expect("a volume").shape;
        let mut fdata = [[0.0f32; 4]; 48];
        pack_rig(&view.camera, &view.shading, (0.0, 0.0, view.fog.2), &mut fdata);
        for k in 0..3 {
            fdata[3 + k][3] = view.material[k];
        }
        fdata[10][3] = view.material[3];
        fdata[32] = [view.studio, 1.0, 1.0 - view.material[4], 0.0];
        self.env.pack(&mut fdata, view.shading.rig_untouched());
        if let Some(z) = view.sky {
            fdata[20] = [z[0], z[1], z[2], 1.0];
        }
        let wide = |v: [f32; 3]| [v[0], v[1], v[2], 0.0];
        let (lo, hi) = lattice::extent(shape.lattice, shape.grid);
        fdata[0] = wide(shape.grid.map(|v| v as f32));
        fdata[1] = wide(lo);
        fdata[21] = wide(hi);
        for (k, m) in view.cut.iter().take(3).enumerate() {
            fdata[22 + k] = *m;
        }
        fdata[25][0] = view.cut.len().min(3) as f32;
        let (voxels, at) = shape.voxels();
        fdata[26] = wide(at);
        fdata[27] = wide(voxels.map(|v| v as f32));
        let eye = view.camera.eye.map(|v| v as f32);
        let p = TerrainParamsGpu {
            jitter: view.jitter,
            eye: wide(eye),
            misc: [view.shadow, view.softness, view.occlusion_reach, 0.0],
            ..TerrainParamsGpu::for_flame(self.frame, [self.origin.0, self.origin.1, self.out.0, self.out.1], view.shadow, fdata)
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
    }

    fn ensure_rig(&mut self, device: &Device, placed: bool, path: bool) {
        let Some((l, style)) = self.built else { return };
        let rig = &mut self.rigs[usize::from(placed)];
        if path && rig.path.is_none() {
            rig.path = Some(pipeline(device, "Volume Path", &self.path_layout, assemble_path(l, style, placed)));
        }
        if !path && rig.lit.is_none() {
            rig.lit = Some([
                pipeline(device, "Volume Walk", &self.walk_layout, assemble_walk(l, style, placed)),
                pipeline(device, "Volume Relight", &self.relight_layout, assemble_relight(l, style, placed)),
            ]);
        }
    }

    /// The scene's own bindings, 0 to 4, and a pass's.
    fn bind(&self, device: &Device, layout: &BindGroupLayout, own: &[BindGroupEntry]) -> BindGroup {
        let h = self.held.as_ref().expect("a volume");
        let mut entries = vec![
            BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
            BindGroupEntry { binding: 1, resource: BindingResource::TextureView(h.traced()) },
            BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&h.bricks.1) },
            BindGroupEntry { binding: 3, resource: BindingResource::TextureView(&h.density_all) },
            BindGroupEntry { binding: 4, resource: BindingResource::Sampler(&self.sampler) },
        ];
        entries.extend_from_slice(own);
        device.create_bind_group(&BindGroupDescriptor { label: Some("Volume"), layout, entries: &entries })
    }

    /// The texture `begin` gives, for a test to fill.
    #[cfg(test)]
    pub(crate) fn cells_texture(&self) -> &Texture {
        &self.held.as_ref().expect("a volume").cells.0
    }

    /// The record of each pixel's surface, for a test to read back.
    #[cfg(test)]
    pub(crate) fn geometry_buffer(&self) -> &Buffer {
        &self.geom
    }
}

impl TierSurface for VolumeRenderer {
    fn tile_version(&self) -> u64 {
        self.version
    }

    fn resize(&mut self, device: &Device, w: u32, h: u32) -> bool {
        if (w, h) == self.out {
            return false;
        }
        self.output.0.destroy();
        self.output = create_output(device, w, h);
        self.accum.clear();
        if w * h > self.geom_px {
            self.geom.destroy();
            self.geom = Self::create_geom(device, w * h);
            self.geom_px = w * h;
        }
        self.path.ensure(device, w * h);
        self.out = (w, h);
        self.frame = (w, h);
        self.origin = (0, 0);
        self.walked = None;
        true
    }

    fn set_frame(&mut self, frame: (u32, u32), origin: (u32, u32)) {
        if (frame, origin) != (self.frame, self.origin) {
            self.frame = frame;
            self.origin = origin;
            self.walked = None;
            self.path.reset();
            self.accum.reset();
        }
    }

    fn render(&mut self, device: &Device, queue: &Queue, view: &TerrainView) {
        if self.held.is_none() {
            return;
        }
        let placed = view.shading.placed_lights();
        self.ensure_rig(device, placed, false);
        self.env.set(device, queue, view.environment);
        let key = format!(
            "{}|{:?}{:?}",
            crate::escape::terrain::walk_key(view, self.out.0, self.out.1, self.version),
            self.frame,
            self.origin
        );
        let walk = self.walked.as_deref() != Some(key.as_str());
        self.write_params(queue, view);
        let pipes = self.rigs[usize::from(placed)].lit.as_ref().expect("ensured above");
        let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Volume") });
        let (gx, gy) = (self.out.0.div_ceil(8), self.out.1.div_ceil(8));
        if walk {
            let bg = self.bind(device, &self.walk_layout, &[BindGroupEntry { binding: 5, resource: self.geom.as_entire_binding() }]);
            let mut pass = enc.begin_compute_pass(&ComputePassDescriptor { label: Some("Volume Walk"), timestamp_writes: None });
            pass.set_pipeline(&pipes[0]);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
        }
        let (env_view, env_sampler) = self.env.bindings(device);
        {
            let bg = self.bind(
                device,
                &self.relight_layout,
                &[
                    BindGroupEntry { binding: 6, resource: self.geom.as_entire_binding() },
                    BindGroupEntry { binding: 7, resource: BindingResource::TextureView(&self.output.1) },
                    BindGroupEntry { binding: 14, resource: BindingResource::TextureView(&env_view) },
                    BindGroupEntry { binding: 15, resource: BindingResource::Sampler(&env_sampler) },
                ],
            );
            let mut pass = enc.begin_compute_pass(&ComputePassDescriptor { label: Some("Volume Relight"), timestamp_writes: None });
            pass.set_pipeline(&pipes[1]);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
        }
        queue.submit(std::iter::once(enc.finish()));
        if walk {
            self.walked = Some(key);
        }
    }

    fn accumulate(&mut self, device: &Device, queue: &Queue) {
        self.accum.add(device, queue, &self.output.1, self.out.0, self.out.1);
    }

    fn reset_accumulation(&mut self) {
        self.accum.reset();
    }

    fn accumulated_view(&self) -> Option<&TextureView> {
        self.accum.mean().map(|m| &m.1)
    }

    fn accumulated_texture(&self) -> Option<&Texture> {
        self.accum.mean().map(|m| &m.0)
    }

    fn output_view(&self) -> &TextureView {
        &self.output.1
    }

    fn output_texture(&self) -> &Texture {
        &self.output.0
    }

    fn reset_path(&mut self) {
        self.path.reset();
    }

    fn path_samples(&self) -> u32 {
        self.path.count()
    }

    fn path_done(&mut self, device: &Device, target: u32, noise_threshold: f32) -> bool {
        self.path.retune(noise_threshold);
        self.path.poll(device);
        self.path.done(target)
    }

    fn resolve_path(&mut self, device: &Device, queue: &Queue) {
        self.path.resolve_now(device, queue, &self.output.1, self.out.0, self.out.1, path_core::PathSplit::rows(0));
    }

    fn render_path(&mut self, device: &Device, queue: &Queue, view: &TerrainView, settings: &PathSettings, samples: u32, per_dispatch: u32) {
        if self.held.is_none() {
            return;
        }
        let placed = view.shading.placed_lights();
        self.ensure_rig(device, placed, true);
        self.env.set(device, queue, view.environment);
        let settings = &self.path.begin(device, &self.env, &view.shading, settings);
        let (env_view, env_sampler) = self.env.bindings(device);
        self.write_params(queue, view);
        let (gx, gy) = (self.out.0.div_ceil(8), self.out.1.div_ceil(8));
        let radius = path_core::light_radius(view.softness);
        let per_ray = (view.camera.fov * 0.5).tan() / self.frame.1.max(1) as f32;
        let px = self.out.0 * self.out.1;
        let mut done = 0;
        while done < samples && !self.path.done(u32::MAX) {
            self.path.poll(device);
            let count = self.path.count();
            let n = per_dispatch.max(1).min(samples - done).min(self.path.next_check().map_or(u32::MAX, |c| c - count));
            let listed = self.path.listed();
            let mut buf = PathParamsGpu::new(settings, count, n, per_ray, view.shadow, radius, (0, self.out.1));
            if listed {
                buf = buf.from_list(0, px);
            }
            let buf = buf.buffer(device, queue);
            let bg = self.bind(
                device,
                &self.path_layout,
                &[
                    BindGroupEntry { binding: 8, resource: self.path.buffer().as_entire_binding() },
                    BindGroupEntry { binding: 9, resource: buf.as_entire_binding() },
                    BindGroupEntry { binding: 10, resource: self.path.guide_buffer().as_entire_binding() },
                    BindGroupEntry { binding: 14, resource: BindingResource::TextureView(&env_view) },
                    BindGroupEntry { binding: 15, resource: BindingResource::Sampler(&env_sampler) },
                ],
            );
            let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Volume Path") });
            {
                let mut pass = enc.begin_compute_pass(&ComputePassDescriptor { label: Some("Volume Path"), timestamp_writes: None });
                pass.set_pipeline(self.rigs[usize::from(placed)].path.as_ref().expect("ensured above"));
                pass.set_bind_group(0, &bg, &[]);
                if listed {
                    let (lx, ly) = path_core::list_groups(px);
                    pass.dispatch_workgroups(lx, ly, 1);
                } else {
                    pass.dispatch_workgroups(gx, gy, 1);
                }
            }
            queue.submit(std::iter::once(enc.finish()));
            self.path.add(n);
            let _ = self.path.check_if_due(device, queue, self.out.0, self.out.1, settings);
            done += n;
        }
        self.path.resolve(device, queue, &self.output.1, self.out.0, self.out.1, path_core::PathSplit::rows(0));
        self.walked = None;
    }

    fn destroy(&self) {
        if let Some(h) = &self.held {
            h.destroy();
        }
        self.params.destroy();
        self.geom.destroy();
        self.path.destroy();
        self.output.0.destroy();
        self.accum.destroy();
    }
}
