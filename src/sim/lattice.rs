//! A 3D simulation's grid: how its slices are stored, and how its cells
//! are packed (docs/projects/simulation-3d.md, sections 2.1 and 2.3).
//!
//! **Storage.** The cells of a `w x h x d` grid live in the same texture
//! array as a flat grid's, the `d` slices side by side as tiles
//! ([`Atlas`]). Every pass goes over the stored texels as it goes over a
//! flat grid's cells; [`prelude`] tells a rule which cell a texel is and
//! reads the others.
//!
//! **Packing.** Cells have whole-number coordinates on every lattice. A
//! lattice says where a cell is ([`place`]), odd rows and odd layers
//! shifted, in units of the distance between neighbours; its neighbours
//! ([`neighbours`]) are derived from that, never typed.

use crate::config::sim::SimLattice;

/// The stored texture's largest side: what every device allows.
const MAX_SIDE: u32 = 8192;

/// How many slices lie side by side in a row of tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Atlas {
    pub columns: u32,
}

/// The tiles of a grid: as near a square as they come, a function of the
/// size alone. Draws are keyed by the cell, so this may change without
/// changing a run.
pub fn atlas(d: [u32; 3]) -> Atlas {
    let [w, h, n] = d.map(|v| v.max(1) as u64);
    let mut columns = 1u64;
    while columns < n && columns * w < n.div_ceil(columns) * h {
        columns += 1;
    }
    while columns > 1 && columns * w > MAX_SIDE as u64 {
        columns -= 1;
    }
    Atlas { columns: columns as u32 }
}

impl Atlas {
    /// The stored size, in texels.
    pub fn size(&self, d: [u32; 3]) -> (u32, u32) {
        let [w, h, n] = d.map(|v| v.max(1));
        (w.saturating_mul(self.columns), h.saturating_mul(n.div_ceil(self.columns)))
    }

    /// Where a cell is stored.
    pub fn texel(&self, d: [u32; 3], c: [u32; 3]) -> (u32, u32) {
        (c[2] % self.columns * d[0] + c[0], c[2] / self.columns * d[1] + c[1])
    }
}

/// The spacing of a lattice's cells along x, its rows and its layers.
pub fn spacing(l: SimLattice) -> [f64; 3] {
    let s3 = 3f64.sqrt();
    match l {
        SimLattice::Cubic => [1.0, 1.0, 1.0],
        SimLattice::Hexagonal => [1.0, s3 / 2.0, 1.0],
        SimLattice::Fcc => [1.0, 1.0, 0.5f64.sqrt()],
        SimLattice::Hcp => [1.0, s3 / 2.0, (2.0f64 / 3.0).sqrt()],
    }
}

/// What an odd row and an odd layer are shifted by, along (x, y).
pub fn shifts(l: SimLattice) -> ([f64; 2], [f64; 2]) {
    match l {
        SimLattice::Cubic => ([0.0; 2], [0.0; 2]),
        SimLattice::Hexagonal => ([0.5, 0.0], [0.0; 2]),
        SimLattice::Fcc => ([0.0; 2], [0.5, 0.5]),
        SimLattice::Hcp => ([0.5, 0.0], [0.5, 3f64.sqrt() / 6.0]),
    }
}

/// Where a cell is, its neighbours at distance 1.
pub fn place(l: SimLattice, c: [i64; 3]) -> [f64; 3] {
    let s = spacing(l);
    let (row, layer) = shifts(l);
    let (r, k) = (c[1].rem_euclid(2) as f64, c[2].rem_euclid(2) as f64);
    [c[0] as f64 * s[0] + r * row[0] + k * layer[0], c[1] as f64 * s[1] + r * row[1] + k * layer[1], c[2] as f64 * s[2]]
}

/// A cell's neighbours, as offsets, for the parity of its row and layer:
/// those of its own layer first, going round, then the layer above, then
/// the one below. They are the faces of its cell too: every lattice here
/// has one face a neighbour.
pub fn neighbours(l: SimLattice, odd_row: bool, odd_layer: bool) -> Vec<[i32; 3]> {
    let c = [4, 4 + i64::from(odd_row), 4 + i64::from(odd_layer)];
    let at = place(l, c);
    let mut out: Vec<(i32, f64, [i32; 3])> = Vec::new();
    for dz in -1..=1i32 {
        for dy in -1..=1i32 {
            for dx in -1..=1i32 {
                let q = place(l, [c[0] + dx as i64, c[1] + dy as i64, c[2] + dz as i64]);
                let d = [q[0] - at[0], q[1] - at[1], q[2] - at[2]];
                if (d.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-9 {
                    // The layer, then the angle round the axis.
                    let turn = d[1].atan2(d[0]).rem_euclid(std::f64::consts::TAU);
                    out.push(((dz + 3) % 3, if turn > std::f64::consts::TAU - 1e-6 { 0.0 } else { turn }, [dx, dy, dz]));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out.into_iter().map(|(_, _, o)| o).collect()
}

/// How many neighbours a cell has.
pub fn near_count(l: SimLattice) -> u32 {
    neighbours(l, false, false).len() as u32
}

/// The block's size in space, for a grid of `d` cells: the box round every
/// cell's place, half a spacing more on each side. And where that box
/// begins.
pub fn extent(l: SimLattice, d: [u32; 3]) -> ([f32; 3], [f32; 3]) {
    let s = spacing(l);
    let (row, layer) = shifts(l);
    let mut lo = [0.0; 3];
    let mut hi = [0.0; 3];
    for a in 0..3 {
        let shift = if a < 2 { row[a] + layer[a] } else { 0.0 };
        lo[a] = -0.5 * s[a];
        hi[a] = (d[a].max(1) as f64 - 0.5) * s[a] + shift;
    }
    (lo.map(|v| v as f32), hi.map(|v| v as f32))
}

/// The WGSL of a lattice: a cell's place, the cell nearest a place, and
/// its neighbours. Offsets are packed two bits an axis in `u32` words,
/// five a word: a constant array indexed at run time is copied whole at
/// every read by naga.
pub fn wgsl(l: SimLattice) -> String {
    use std::fmt::Write;
    let s = spacing(l);
    let (row, layer) = shifts(l);
    let n = near_count(l);
    let words = |odd_row: bool, odd_layer: bool| -> [u32; 3] {
        let mut w = [0u32; 3];
        for (k, o) in neighbours(l, odd_row, odd_layer).iter().enumerate() {
            let bits = ((o[0] + 1) | ((o[1] + 1) << 2) | ((o[2] + 1) << 4)) as u32;
            w[k / 5] |= bits << ((k % 5) * 6);
        }
        w
    };
    let vec = |w: [u32; 3]| format!("vec3<u32>({}u, {}u, {}u)", w[0], w[1], w[2]);
    let classes = [words(false, false), words(true, false), words(false, true), words(true, true)];
    let mut out = String::new();
    let _ = write!(
        out,
        r#"
// The lattice ({name}): neighbours are one unit apart.
const SIM_NEAR: i32 = {n};
fn sim_place(c: vec3<i32>) -> vec3<f32> {{
    let row = f32(c.y & 1);
    let layer = f32(c.z & 1);
    return vec3<f32>(
        f32(c.x) + {rx:?} * row + {lx:?} * layer,
        {sy:?} * f32(c.y) + {ly:?} * layer,
        {sz:?} * f32(c.z),
    );
}}
// The cell a place falls in, by its layer, then its row.
fn sim_settle(q: vec3<f32>) -> vec3<i32> {{
    let k = i32(floor(q.z / {sz:?} + 0.5));
    let layer = f32(k & 1);
    let j = i32(floor((q.y - {ly:?} * layer) / {sy:?} + 0.5));
    let i = i32(floor(q.x - {rx:?} * f32(j & 1) - {lx:?} * layer + 0.5));
    return vec3<i32>(i, j, k);
}}
"#,
        name = l.as_str(),
        rx = row[0] as f32,
        lx = layer[0] as f32,
        ly = layer[1] as f32,
        sy = s[1] as f32,
        sz = s[2] as f32,
    );
    out.push_str("// Neighbour k of a cell, 0 to SIM_NEAR - 1: its own layer's first, going\n// round, then the layer above, then the one below.\nfn sim_near_offset(c: vec3<i32>, k: i32) -> vec3<i32> {\n");
    if classes.iter().all(|w| *w == classes[0]) {
        let _ = writeln!(out, "    let w = {};", vec(classes[0]));
    } else {
        let _ = writeln!(
            out,
            "    let odd = (c.y & 1) == 1;\n    let w = select(\n        select({}, {}, odd),\n        select({}, {}, odd),\n        (c.z & 1) == 1,\n    );",
            vec(classes[0]),
            vec(classes[1]),
            vec(classes[2]),
            vec(classes[3]),
        );
    }
    out.push_str(
        r#"    let word = select(select(w.x, w.y, k >= 5), w.z, k >= 10);
    let bits = word >> (u32(k % 5) * 6u);
    return vec3<i32>(i32(bits & 3u), i32((bits >> 2u) & 3u), i32((bits >> 4u) & 3u)) - vec3<i32>(1, 1, 1);
}
fn sim_near3(c: vec3<i32>, k: i32) -> vec3<i32> {
    return c + sim_near_offset(c, k);
}
"#,
    );
    out
}

/// What every pass of a 3D simulation has beside the flat prelude: the
/// grid's size, which cell a texel is, and the cell of this invocation.
pub const COMMON: &str = r#"
// A 3D grid (docs/projects/simulation-3d.md): its slices lie side by side
// in the field. `p` is a stored texel, `c` a cell.
fn sim_dim3() -> vec3<i32> {
    return vec3<i32>(params.vol.xyz);
}
fn sim_cell3(p: vec2<i32>) -> vec3<i32> {
    let d = vec2<i32>(params.vol.xy);
    let t = p / d;
    return vec3<i32>(p - t * d, t.y * i32(params.vol.w) + t.x);
}
fn sim_at3(c: vec3<i32>) -> vec2<i32> {
    let n = i32(params.vol.w);
    let row = c.z / n;
    return vec2<i32>((c.z - row * n) * i32(params.vol.x) + c.x, row * i32(params.vol.y) + c.y);
}
// The middle cell, in an even row and an even layer.
fn sim_middle3() -> vec3<i32> {
    let d = sim_dim3();
    return vec3<i32>(d.x / 2, (d.y / 4) * 2, (d.z / 4) * 2);
}
// This invocation's cell, and the texel it is stored in.
var<private> sim_c3: vec3<i32> = vec3<i32>(0, 0, 0);
var<private> sim_p3: vec2<i32> = vec2<i32>(0, 0);
// False for a texel past the last slice, which no cell is stored in.
fn sim_enter3(p: vec2<i32>) -> bool {
    sim_p3 = p;
    sim_c3 = sim_cell3(p);
    return sim_c3.z < i32(params.vol.z);
}
fn sim_index3(c: vec3<i32>) -> u32 {
    let d = sim_dim3();
    return u32((c.z * d.y + c.y) * d.x + c.x);
}
"#;

/// The reads, on top of a boundary's `sim_wrap_sized` and `sim_outside`.
/// A flat rule's `sim_read(p + offset)` reads in the cell's own slice.
///
/// `FLAT_READ` is the last of it, which the colour stack replaces with its
/// own.
pub const READS: &str = r#"
fn sim_wrap3(c: vec3<i32>) -> vec3<i32> {
    let d = sim_dim3();
    return vec3<i32>(sim_wrap_sized(c.xy, d.xy), sim_wrap_sized(c.zz, d.zz).x);
}
fn sim_outside3(c: vec3<i32>) -> bool {
    let d = sim_dim3();
    return sim_outside(c.xy, d.xy) || sim_outside(c.zz, d.zz);
}
// A cell inside the grid, read as it is: for a rule with an edge of its own.
fn sim_load3(c: vec3<i32>) -> vec4<f32> {
    return textureLoad(field_in, sim_at3(c), sim_layer(), 0);
}
fn sim_read3(c: vec3<i32>) -> vec4<f32> {
    if (sim_outside3(c)) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return sim_load3(sim_wrap3(c));
}
fn sim_wrap(p: vec2<i32>) -> vec2<i32> {
    return sim_at3(sim_wrap3(sim_c3 + vec3<i32>(p - sim_p3, 0)));
}
fn sim_read(p: vec2<i32>) -> vec4<f32> {
    return sim_read3(sim_c3 + vec3<i32>(p - sim_p3, 0));
}
"#;

/// A flat rule's read, inside [`READS`].
pub const FLAT_READ: &str = r#"fn sim_read(p: vec2<i32>) -> vec4<f32> {
    return sim_read3(sim_c3 + vec3<i32>(p - sim_p3, 0));
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every neighbour is mutual, at distance 1, and there are as many as
    /// the lattice is known to have.
    #[test]
    fn neighbours_are_mutual_and_complete() {
        for (l, n) in [(SimLattice::Cubic, 6), (SimLattice::Hexagonal, 8), (SimLattice::Fcc, 12), (SimLattice::Hcp, 12)] {
            for j in 0..2i64 {
                for k in 0..2i64 {
                    let c = [10, 10 + j, 10 + k];
                    let near = neighbours(l, j == 1, k == 1);
                    assert_eq!(near.len(), n, "{l:?}");
                    for o in near {
                        let q = [c[0] + o[0] as i64, c[1] + o[1] as i64, c[2] + o[2] as i64];
                        let back = neighbours(l, q[1] & 1 == 1, q[2] & 1 == 1);
                        assert!(back.contains(&[-o[0], -o[1], -o[2]]), "{l:?} {c:?} {o:?}");
                    }
                }
            }
        }
    }

    /// The stored tiles hold every cell once, within a texture's side.
    #[test]
    fn the_tiles_hold_every_cell_once() {
        for d in [[5u32, 7, 11], [16, 16, 16], [9, 3, 1], [64, 32, 100]] {
            let a = atlas(d);
            let (w, h) = a.size(d);
            let mut seen = std::collections::HashSet::new();
            for z in 0..d[2] {
                for y in 0..d[1] {
                    for x in 0..d[0] {
                        let t = a.texel(d, [x, y, z]);
                        assert!(t.0 < w && t.1 < h);
                        assert!(seen.insert(t));
                    }
                }
            }
        }
        for n in [128u32, 200, 256, 384] {
            let (w, h) = atlas([n; 3]).size([n; 3]);
            assert!(w <= MAX_SIDE && h <= MAX_SIDE, "{n}: {w}x{h}");
        }
    }
}
