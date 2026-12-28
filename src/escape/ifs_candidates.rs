//! **Which maps can rank first, by place**: a solid's walk
//! (`ifs::IFS_FLAME_3D`) goes from a point to the inverse image nearest the
//! ball's centre, and tried every map to find it, twenty a level for the
//! Menger sponge. From any one place only a few can be it, the same few at
//! every level: this lists them for each cell of a set of nested grids, and
//! the walk tries those.
//!
//! **Exact**: a map is left out of a cell only where another is proved
//! nearer from all of it, so the walk's choice, and the picture, are
//! what they were. The proof: a key's square is a quadratic in the point, and
//! so is the difference of two, whose least value over a box is bounded by
//! its value, slope and curvature at the middle. For similarities of one
//! scale the curvatures cancel and the bound is exact, however far out the
//! cell lies.

use super::ifs::{IfsMap3Gpu, PackedIfs};
use crate::scene::ifs_analysis::Ifs3;

/// Cells a side of the innermost grid, the ball's own cube, and of each
/// around it, twice the size of the last (where the walk's points go once
/// they leave the ball).
const SIDES: (usize, usize) = (32, 16);
/// The grids. Past the last every map is tried.
const LEVELS: usize = 11;
/// Maps a cell lists at most (more: every map is tried), a word's worth,
/// and the bits of one: a word is a whole number an f32 holds exactly.
const LISTED: usize = 8;
const PER_WORD: usize = 4;
const BITS: u32 = 6;
const NONE: u32 = (1 << BITS) - 1;
/// Fewer maps than this are as soon tried: four, in the lit walk, were a
/// fifth slower looked up.
const FEWEST: usize = 6;
/// Words before the cells: the ball's centre and one over its radius.
const HEADER: usize = 4;

/// Of the key's square, the least difference taken as one: well above what
/// the shader's f32 can get wrong.
const MARGIN: f64 = 1.0e-5;

/// A key's square at a point `v` from the ball's centre: v.G.v + 2 g.v + c.
#[derive(Copy, Clone)]
struct Square {
    curve: [[f64; 3]; 3],
    slope: [f64; 3],
    at: f64,
    /// How large its terms get: what its error goes with.
    size: (f64, f64),
}

impl Square {
    /// Of `row`'s inverse.
    fn of(row: &IfsMap3Gpu, centre: [f64; 3]) -> Self {
        let m: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(row.rows[i][j])));
        // Where the centre goes, from the centre.
        let to: [f64; 3] = std::array::from_fn(|i| (0..3).map(|j| m[i][j] * centre[j]).sum::<f64>() + f64::from(row.rows[i][3]) - centre[i]);
        let dot = |a: usize, b: usize| (0..3).map(|i| m[i][a] * m[i][b]).sum::<f64>();
        let norm = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        Square {
            curve: std::array::from_fn(|a| std::array::from_fn(|b| dot(a, b))),
            slope: std::array::from_fn(|j| (0..3).map(|i| m[i][j] * to[i]).sum()),
            at: to.iter().map(|x| x * x).sum(),
            size: (
                (0..3).map(|a| dot(a, a)).sum::<f64>().sqrt(),
                norm(to) + norm(centre) + norm(std::array::from_fn(|i| f64::from(row.rows[i][3]))),
            ),
        }
    }

    /// This one less `other`.
    fn less(&self, other: &Self) -> Self {
        Square {
            curve: std::array::from_fn(|a| std::array::from_fn(|b| self.curve[a][b] - other.curve[a][b])),
            slope: std::array::from_fn(|a| self.slope[a] - other.slope[a]),
            at: self.at - other.at,
            size: (self.size.0.max(other.size.0), self.size.1.max(other.size.1)),
        }
    }

    fn value(&self, v: [f64; 3]) -> f64 {
        self.at + (0..3).map(|a| v[a] * (2.0 * self.slope[a] + (0..3).map(|b| self.curve[a][b] * v[b]).sum::<f64>())).sum::<f64>()
    }

    /// Whether it is above its own error everywhere within `half` of `v`.
    fn positive(&self, v: [f64; 3], half: f64) -> bool {
        let mut least = self.value(v);
        let mut far = 0.0f64;
        for a in 0..3 {
            let slope = 2.0 * (self.slope[a] + (0..3).map(|b| self.curve[a][b] * v[b]).sum::<f64>());
            least -= slope.abs() * half + (0..3).map(|b| self.curve[a][b].abs()).sum::<f64>() * half * half;
            far += (v[a].abs() + half).powi(2);
        }
        least > MARGIN * (self.size.0 * far.sqrt() + self.size.1).powi(2)
    }
}

/// Cells before grid `level`.
fn before(level: usize) -> usize {
    if level == 0 { 0 } else { SIDES.0.pow(3) + (level - 1) * SIDES.1.pow(3) }
}

/// The solid whose walk reads lists, if this one's does: not with a
/// nonlinear map, another key than the distance, xaos (which maps may
/// follow is the path's own), few maps, or more than a list can name.
pub(crate) fn listable(packed: &PackedIfs) -> Option<(&Ifs3, &[IfsMap3Gpu])> {
    use crate::scene::ifs_estimate::{resolved_key, RankKey};
    let (ifs, rows) = packed.solid.as_ref()?;
    let radius = ifs.ball.radius as f32;
    let holds = packed.xaos.first().is_none_or(|n| *n <= 0.0)
        && ifs.maps.iter().all(|m| m.inverse.is_affine())
        && resolved_key(ifs, RankKey::Auto) == RankKey::Position
        && (FEWEST..NONE as usize).contains(&rows.len())
        && radius.is_finite()
        && radius > 0.0;
    holds.then_some((ifs, rows.as_slice()))
}

/// A [`listable`] solid's lists, as its walk reads them (`ifs_listed`).
pub(crate) fn lists((ifs, rows): (&Ifs3, &[IfsMap3Gpu])) -> Vec<f32> {
    use rayon::prelude::*;
    let n = rows.len();
    let radius = ifs.ball.radius as f32;
    let centre = ifs.ball.centre.map(|c| f64::from(c as f32));
    let squares: Vec<Square> = rows.iter().map(|r| Square::of(r, centre)).collect();
    let pairs: Vec<Square> = (0..n * n).map(|k| squares[k / n].less(&squares[k % n])).collect();

    let mut out = vec![centre[0] as f32, centre[1] as f32, centre[2] as f32, 1.0 / radius];
    out.resize(HEADER + 2 * before(LEVELS), -1.0);
    let cell = |level: usize, k: usize| -> Option<[f32; 2]> {
        let side = if level == 0 { SIDES.0 } else { SIDES.1 };
        let reach = f64::from(radius) * (1u64 << level) as f64;
        let at = [k % side, k / side % side, k / side / side];
        let step = 2.0 * reach / side as f64;
        let v = at.map(|i| (i as f64 + 0.5) * step - reach);
        // Inside the grid before, which is asked instead.
        if level > 0 && v.iter().all(|x| x.abs() < 0.5 * reach) {
            return None;
        }
        // A little over: the shader's own rounding of which cell it is in.
        let half = 0.5 * step * 1.001;
        let nearest = (0..n).map(|i| (i, squares[i].value(v))).min_by(|a, b| a.1.total_cmp(&b.1))?.0;
        let mut words = [NONE | NONE << BITS | NONE << (2 * BITS) | NONE << (3 * BITS); 2];
        let mut listed = 0;
        for i in 0..n {
            if i != nearest && pairs[i * n + nearest].positive(v, half) {
                continue;
            }
            if listed == LISTED {
                return None;
            }
            let shift = (listed % PER_WORD) as u32 * BITS;
            words[listed / PER_WORD] = words[listed / PER_WORD] & !(NONE << shift) | (i as u32) << shift;
            listed += 1;
        }
        Some(words.map(|w| w as f32))
    };
    out[HEADER..].par_chunks_mut(2 * SIDES.1.pow(2)).enumerate().for_each(|(c, chunk)| {
        for (i, words) in chunk.chunks_mut(2).enumerate() {
            let k = c * SIDES.1.pow(2) + i;
            let inner = SIDES.0.pow(3);
            let (level, k) = if k < inner { (0, k) } else { (1 + (k - inner) / SIDES.1.pow(3), (k - inner) % SIDES.1.pow(3)) };
            if let Some(w) = cell(level, k) {
                words.copy_from_slice(&w);
            }
        }
    });
    out
}

/// The loops over every map that rank them, in the walk and in the
/// colours', each with where it goes on from and what it calls the map.
const LOOPS: [(&str, &str, &str); 2] = [
    ("            for (var bi = first; bi < last; bi = bi + 1u) {", "live[ci].q", "bi"),
    ("        for (var i = 0u; i < n; i = i + 1u) {\n            if (!ifs_admits(i, last)) {", "q", "i"),
];

/// A solid's assembled shader made to try only the listed maps. For a beam
/// of one, which keeps the nearest alone. Its own shader: the reading, in
/// one that has no lists, cost a fifth of a small solid's time.
pub(crate) fn listing(source: &str) -> String {
    let mut out = source.to_string();
    for (all, from, map) in LOOPS {
        let head = all.lines().next().unwrap_or_default();
        let indent = &head[..head.len() - head.trim_start().len()];
        let listed = format!(
            "{indent}let list = ifs_listed({from});\n{indent}for (var at = 0u; at < n; at = at + 1u) {{\n{indent}    let {map} = select(at, ifs_listed_map(list, at), list.x >= 0.0);\n{indent}    if ({map} >= n) {{\n{indent}        break;\n{indent}    }}"
        );
        out = out.replacen(all, &all.replacen(head, &listed, 1), 1);
    }
    out.push_str(&lists_wgsl());
    out
}

/// The maps to try from `q`, in order, as two words of `PER_WORD` numbers
/// each, `NONE` past the last; x below 0: every map. `at` is where the lists
/// begin in the graph's buffer, a word of the first map's row an affine map
/// has no use for.
fn lists_wgsl() -> String {
    format!(
        r#"
fn ifs_listed(q: vec3<f32>) -> vec2<f32> {{
    let at = u32(ifs_maps[0].extra2.y);
    if (at == 0u) {{
        return vec2<f32>(-1.0, -1.0);
    }}
    let v = (q - vec3<f32>(ifs_xaos[at], ifs_xaos[at + 1u], ifs_xaos[at + 2u])) * ifs_xaos[at + 3u];
    let far = max(max(abs(v.x), abs(v.y)), abs(v.z));
    if (!(far < {reach:?})) {{
        return vec2<f32>(-1.0, -1.0);
    }}
    // Grid k reaches 2^k balls: the exponent says which.
    var level = 0u;
    if (far >= 1.0) {{
        level = (bitcast<u32>(far) >> 23u) - 126u;
    }}
    let side = select({outer}u, {inner}u, level == 0u);
    let unit = v * bitcast<f32>((126u - level) << 23u) + 0.5;
    let cell = min(vec3<u32>(max(unit, vec3<f32>(0.0)) * f32(side)), vec3<u32>(side - 1u));
    var k = cell.x + side * (cell.y + side * cell.z);
    if (level > 0u) {{
        k = k + {first}u + (level - 1u) * {each}u;
    }}
    let word = at + {header}u + 2u * k;
    return vec2<f32>(ifs_xaos[word], ifs_xaos[word + 1u]);
}}

// The `i`th of a list, or 63.
fn ifs_listed_map(list: vec2<f32>, i: u32) -> u32 {{
    if (i >= {listed}u) {{
        return {none}u;
    }}
    return (u32(select(list.x, list.y, i >= {per}u)) >> ({bits}u * (i % {per}u))) & {none}u;
}}
"#,
        reach = (1u64 << (LEVELS - 1)) as f32,
        outer = SIDES.1,
        inner = SIDES.0,
        first = SIDES.0.pow(3),
        each = SIDES.1.pow(3),
        header = HEADER,
        listed = LISTED,
        per = PER_WORD,
        bits = BITS,
        none = NONE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ifs_listed` and `ifs_listed_map`: the maps to try from `q`, or None
    /// for all.
    fn listed(table: &[f32], q: [f32; 3]) -> Option<Vec<usize>> {
        let v: [f32; 3] = std::array::from_fn(|i| (q[i] - table[i]) * table[3]);
        let far = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        if !(far < (1u64 << (LEVELS - 1)) as f32) {
            return None;
        }
        let level = if far >= 1.0 { (far.to_bits() >> 23) - 126 } else { 0 } as usize;
        let side = if level == 0 { SIDES.0 } else { SIDES.1 };
        let cell = v.map(|x| (((x * f32::from_bits((126 - level as u32) << 23) + 0.5).max(0.0) * side as f32) as usize).min(side - 1));
        let word = HEADER + 2 * (before(level) + cell[0] + side * (cell[1] + side * cell[2]));
        (table[word] >= 0.0).then(|| {
            (0..LISTED)
                .map(|i| (table[word + i / PER_WORD] as u32 >> (BITS * (i % PER_WORD) as u32)) & NONE)
                .take_while(|m| *m != NONE)
                .map(|m| m as usize)
                .collect()
        })
    }

    /// Both loops are found in the walk's shader and in the path tracer's.
    #[test]
    fn the_shaders_loops_read_the_lists() {
        use crate::escape::{assembler, ifs};
        let def = ifs::get_ifs("ifs_flame_3d").expect("the solid");
        let col = ifs::get_ifs_coloring("ifs_distance", def);
        let none = ifs::UserKernels::default();
        for source in [
            assembler::assemble_ifs_user(def, col, 1, None, false, false, false, &none, &none, false),
            assembler::assemble_ifs_path_user(def, col, 1, None, false, false, &none, false),
        ] {
            let with = listing(&source);
            for (all, ..) in LOOPS {
                assert_eq!(source.matches(all).count(), 1, "{all}");
                assert!(!with.contains(all), "{all}");
            }
            assert_eq!(with.matches("ifs_listed_map(list, at)").count(), 2);
        }
    }

    /// **The list always has the map the walk would pick**: from points in
    /// the ball, round it and far off, for a flame of twenty like maps and
    /// for ones each of a scale, a turn and a shear of its own.
    #[test]
    fn the_nearest_map_is_always_listed() {
        let menger = crate::resources::presets::presets_and_test_scenes().into_iter().find(|c| c.flame.name == "Menger Sponge").expect("the preset").flame;
        let mut uneven = menger.clone();
        for (i, t) in uneven.transforms.iter_mut().enumerate() {
            let (s, turn) = (t.a * (0.7 + 0.03 * i as f32), 0.2 * i as f32);
            (t.a, t.b, t.c, t.d) = (s * turn.cos(), s * turn.sin() + 0.02 * (i % 3) as f32, -s * turn.sin(), s * turn.cos());
        }
        let registry = crate::variations::global_registry();
        for (name, flame) in [("menger", menger), ("uneven", uneven)] {
            let packed = crate::escape::ifs::pack_flame(&flame, &registry, None).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let (ifs, rows) = listable(&packed).unwrap_or_else(|| panic!("{name}: a solid with lists"));
            let start = std::time::Instant::now();
            let table = lists((ifs, rows));
            let took = start.elapsed();
            let key = |i: usize, q: [f32; 3]| {
                let r = &rows[i].rows;
                (0..3).map(|k| (r[k][0] * q[0] + r[k][1] * q[1] + r[k][2] * q[2] + r[k][3] - table[k]).powi(2)).sum::<f32>().sqrt()
            };
            let mut seed = 1u32;
            let mut rand = || {
                seed = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
                (seed >> 8) as f32 / (1u32 << 24) as f32
            };
            let radius = ifs.ball.radius as f32;
            for reach in [0.3f32, 1.0, 2.0, 5.0, 30.0, 700.0] {
                let (mut tried, mut whole) = (0, 0);
                for _ in 0..20_000 {
                    let q: [f32; 3] = std::array::from_fn(|k| table[k] + (2.0 * rand() - 1.0) * reach * radius);
                    let best = (0..rows.len()).fold((usize::MAX, f32::INFINITY), |b, i| if key(i, q) < b.1 { (i, key(i, q)) } else { b }).0;
                    match listed(&table, q) {
                        Some(list) => {
                            assert!(list.contains(&best), "{name}, {reach}: {best} from {q:?}, not in {list:?}");
                            assert!(list.windows(2).all(|w| w[0] < w[1]), "in order: {list:?}");
                            tried += list.len();
                        }
                        None => (tried, whole) = (tried + rows.len(), whole + 1),
                    }
                }
                println!("  {name}, to {reach} balls: {:.2} maps of {}, all of them {:.1}%", tried as f32 / 2.0e4, rows.len(), whole as f32 / 200.0);
            }
            println!("  {name}: made in {:.1} ms, {} KB", took.as_secs_f64() * 1000.0, table.len() * 4 / 1024);
        }
    }
}
