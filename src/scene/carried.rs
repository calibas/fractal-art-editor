//! **References for words no walk made**
//! (docs/projects/general-deep-zoom.md, section 13, items 2 and 3).
//!
//! A plan the inverse walk makes carries its forced samples past f32 as
//! offsets from reference orbits (`backward::WordRefs`), through nine
//! kernels' hand-written forward differences. A plan the forward planner
//! or the ladder makes for a nonlinear flame had none: it was replayed in
//! f32 and showed stripes from about 6e4.
//!
//! Here a transform is **its pre-affine, a weighted sum of variations, its
//! post-affine**, each variation's forward difference derived from its
//! Rhai twin (`variations::derived`): the difference of a sum is the sum
//! of the differences. The CPU runs the maps and the differences in f64
//! through the interpreter; the shader gets one row a transform
//! (`replay_delta.wgsl`'s kernel 10, spliced in by
//! `forward_delta::replay_delta_wgsl`) and the same reference blocks the
//! walk's plans have. So the table, the kernel's offsets arm and the
//! relative plot are the walk's, unchanged.
//!
//! **What is carried.** A flame every drawn transform of which is such a
//! sum: each active variation summed in the normal phase, drawing nothing,
//! keeping no state, reading neither the colour nor the running sum, its
//! difference derived ([`Carried::of`]). Any other flame keeps its plain
//! replay, as before.

use crate::scene::backward::{RefChain, WordRefs, GPU_STEP_ERROR, MAX_CHAINS, PLOT_TOLERANCE, SWITCH_SHARE};
use crate::scene::chain::Chain;
use crate::scene::cylinder::{sym_arm, sym_transform, Cylinders, View};
use crate::scene::forward_delta::ROW_FLOATS;
use crate::scene::ifs_analysis::{affine_role, singular_values_of, Affine2, AffineRole, Space};
use crate::scene::transforms::{Flame, PostSymmetryType, Transform};
use crate::variations::derived::Derived;
use crate::variations::{Feature, VariationPhase, VariationRegistry};
use std::sync::Arc;

/// The offset replay's kernel for a sum of derived differences
/// (`replay_delta.wgsl`'s numbering; 9 is a Rhai variation's own).
pub const KERNEL: f32 = 10.0;

/// Variations a transform at most: the shader's bound on a sum's loop.
pub const MAX_PARTS: usize = 16;

/// Points of the attractor a plan's references are started from.
const SEEDS: usize = 24;

/// Orbits that land a word at most: the first is its reference, the
/// others show where its region is in several pieces.
const LANDED: usize = 4;

/// One variation of a transform's sum.
struct Part {
    name: String,
    v: Arc<Derived>,
    weight: f64,
    params: crate::lang::interp::ParamValues,
    /// What the shader's difference reads (`Derived::values`).
    values: Vec<f32>,
}

/// A transform: `post(sum of weight * variation(pre(z)))`.
struct Map {
    pre: Affine2,
    post: Affine2,
    parts: Vec<Part>,
}

/// A flame's maps in f64, each with its derived difference.
pub struct Carried {
    /// By transform index; `None` for one the game never draws.
    maps: Vec<Option<Map>>,
    chain: Chain,
}

/// A thread's kept interpreter runs of a [`Carried`]'s maps: building one
/// is half a call's cost.
pub struct Runs<'a> {
    of: &'a Carried,
    /// By transform, by part: the map's run and its difference's.
    runs: Vec<Vec<(crate::lang::interp::VariationRun<'a>, crate::lang::interp::VariationRun<'a>)>>,
}

fn lin(m: &[[f64; 2]; 2], d: [f64; 2]) -> [f64; 2] {
    [m[0][0] * d[0] + m[0][1] * d[1], m[1][0] * d[0] + m[1][1] * d[1]]
}

fn finite(p: [f64; 2]) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

const PLANE_IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

impl Carried {
    /// `flame`'s maps, where every drawn transform is a sum of variations
    /// whose differences derive. `None` for a flame that keeps its plain
    /// replay: the walk's (its references are its own), one with final or
    /// linked transforms or post-symmetry (plotted in the world's
    /// coordinates), one whose variations write the colour (an offset step
    /// has no colour in it), or one with a transform that is no such sum.
    pub fn of(flame: &Flame, registry: &VariationRegistry) -> Option<Carried> {
        Self::try_of(flame, registry).ok()
    }

    /// [`Self::of`], or why not.
    pub fn try_of(flame: &Flame, registry: &VariationRegistry) -> Result<Carried, String> {
        if flame.has_attachments() {
            return Err("it has final or linked transforms".into());
        }
        if flame.post_symmetry.ty != PostSymmetryType::None {
            return Err("it has post-symmetry".into());
        }
        if Cylinders::walked(flame) {
            return Err("it is the inverse walk's".into());
        }
        if Cylinders::carries_colour(flame, registry) {
            return Err("its variations write the colour".into());
        }
        let mut ids: std::collections::HashMap<u32, String> = Default::default();
        let mut maps = Vec::with_capacity(flame.transforms.len());
        for (i, t) in flame.transforms.iter().enumerate() {
            if !(t.weight > 0.0) {
                maps.push(None);
                continue;
            }
            let map = Self::map(t, registry).map_err(|why| format!("transform {}: {why}", i + 1))?;
            // Two names of one id would share a function in the shader.
            for p in &map.parts {
                if ids.insert(p.v.id, p.name.clone()).is_some_and(|other| other != p.name) {
                    return Err(format!("{} shares its difference's id with another variation", p.name));
                }
            }
            maps.push(Some(map));
        }
        if maps.iter().all(Option::is_none) {
            return Err("no transform is drawn".into());
        }
        Ok(Carried { maps, chain: Chain::of(flame) })
    }

    fn map(t: &Transform, registry: &VariationRegistry) -> Result<Map, String> {
        // The JWildfire plane affines act through z: not this map.
        if [t.yz_coefs, t.zx_coefs, t.yz_post_coefs, t.zx_post_coefs].iter().any(|c| *c != PLANE_IDENTITY) {
            return Err("it has a plane affine through z".into());
        }
        let mut parts = Vec::new();
        // In the shader's order, though a sum does not depend on it.
        for name in t.ordered_variation_names(registry) {
            let w = t.variations.get(&name).copied().unwrap_or(0.0);
            if w == 0.0 {
                continue;
            }
            // Nothing in the plane, whatever its phase: a z-only
            // variation (`flatten`), as the analysis has it.
            if affine_role(&name, w as f64, t, registry, Space::Planar) == Some(AffineRole::Nothing) {
                continue;
            }
            let info = registry.get(&name).ok_or_else(|| format!("{name} is not registered"))?;
            let summed = match info.phase {
                VariationPhase::Normal => true,
                VariationPhase::Any => t.variation_priorities.get(&name).copied().unwrap_or(0) == 0,
                _ => false,
            };
            let plain = info.features.iter().all(|f| matches!(f, Feature::AlwaysZ | Feature::NeverZ));
            if !summed {
                return Err(format!("{name} is not summed in the normal phase"));
            }
            if !plain || info.state_count != 0 {
                return Err(format!("{name} draws, keeps state, or reads or writes more than its point ({:?})", info.features));
            }
            let v = Derived::cached(&name).ok_or_else(|| format!("{name}'s difference does not derive"))?;
            if !v.carried {
                return Err(format!("{name}'s twin draws, reads the colour, or is a hash of its point"));
            }
            let slots: Vec<f32> = info.parameters.iter().map(|p| t.get_variation_param_or_default(&name, &p.name, registry)).collect();
            let params = v.params(&slots);
            let values = v.values(&slots);
            parts.push(Part { name, v, weight: w as f64, params, values });
        }
        if parts.is_empty() || parts.len() > MAX_PARTS {
            return Err(format!("it sums {} variations (1 to {MAX_PARTS} are carried)", parts.len()));
        }
        let pre = Affine2 { m: [[t.a as f64, t.b as f64], [t.c as f64, t.d as f64]], t: [t.e as f64, t.f as f64] };
        let post = if t.post_affine_enabled {
            Affine2 { m: [[t.post_a as f64, t.post_b as f64], [t.post_c as f64, t.post_d as f64]], t: [t.post_e as f64, t.post_f as f64] }
        } else {
            Affine2::IDENTITY
        };
        Ok(Map { pre, post, parts })
    }

    /// This thread's runs of the maps.
    pub fn runs(&self) -> Runs<'_> {
        let runs = self
            .maps
            .iter()
            .map(|m| m.iter().flat_map(|m| m.parts.iter().map(|p| (p.v.forward_run(&p.params), p.v.difference_run(&p.params)))).collect())
            .collect();
        Runs { of: self, runs }
    }

    /// The flame's forward maps as the offset replay's rows
    /// (`replay_delta.wgsl`), one per transform index: a kernel between
    /// its affines, kernel [`KERNEL`], weight one. After every row, each
    /// transform's block, at an offset from its own row in the row's slot
    /// 3: `[parts, (id, weight, values' offset from the block) a part,
    /// each part's values]`. An index the game never draws is the
    /// identity, which no word names.
    pub fn rows(&self) -> Vec<f32> {
        let mut rows = vec![0.0f32; self.maps.len() * ROW_FLOATS];
        for (i, m) in self.maps.iter().enumerate() {
            let at = i * ROW_FLOATS;
            let Some(m) = m else {
                rows[at + 16] = 1.0;
                rows[at + 19] = 1.0;
                continue;
            };
            let put = |rows: &mut [f32], o: usize, a: &[[f64; 2]; 2]| {
                rows[o] = a[0][0] as f32;
                rows[o + 1] = a[0][1] as f32;
                rows[o + 2] = a[1][0] as f32;
                rows[o + 3] = a[1][1] as f32;
            };
            rows[at] = 1.0;
            rows[at + 1] = KERNEL;
            rows[at + 5] = 1.0;
            put(&mut rows, at + 6, &m.pre.m);
            rows[at + 10] = m.pre.t[0] as f32;
            rows[at + 11] = m.pre.t[1] as f32;
            put(&mut rows, at + 16, &m.post.m);
            rows[at + 3] = (rows.len() - at) as f32;
            let mut block = vec![m.parts.len() as f32];
            let mut values_at = 1 + 3 * m.parts.len();
            for p in &m.parts {
                block.extend([p.v.id as f32, p.weight as f32, values_at as f32]);
                values_at += p.values.len();
            }
            for p in &m.parts {
                block.extend(&p.values);
            }
            rows.extend(block);
        }
        rows
    }

    /// **The game in f64, counted**: `steps` of the chaos game these maps
    /// play, on every core, and for each the cell `cell` puts its point in
    /// (or none). The arbiter between two renders that differ
    /// (`which_render_is_right_at_a_nonlinear_flames_edges`).
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn census(&self, steps: u64, cells: usize, cell: &(dyn Fn([f64; 2]) -> Option<usize> + Sync)) -> Vec<u64> {
        use rayon::prelude::*;
        let chains = 64u64;
        (0..chains)
            .into_par_iter()
            .map(|c| {
                let mut runs = self.runs();
                let mut state = 0x9E37_79B9_7F4A_7C15u64 ^ c.wrapping_mul(0xD6E8_FEB8_6659_FD93);
                let mut unit = move || {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    ((state >> 11) as f64) / ((1u64 << 53) as f64)
                };
                let mut counts = vec![0u64; cells];
                let (mut z, mut prev, mut age) = ([unit() - 0.5, unit() - 0.5], None, 0u32);
                for _ in 0..steps / chains {
                    let t = self.chain.draw(prev, unit());
                    prev = Some(t);
                    match runs.forward(t as u32, z).filter(|y| finite(*y) && y[0].hypot(y[1]) < 1e6) {
                        Some(y) => {
                            z = y;
                            age += 1;
                        }
                        None => {
                            z = [unit() - 0.5, unit() - 0.5];
                            prev = None;
                            age = 0;
                        }
                    }
                    if age >= 64 {
                        if let Some(k) = cell(z) {
                            counts[k] += 1;
                        }
                    }
                }
                counts
            })
            .reduce(|| vec![0u64; cells], |mut a, b| {
                a.iter_mut().zip(&b).for_each(|(x, y)| *x += y);
                a
            })
    }

    /// Points of the attractor: the chaos game the maps play, in f64, its
    /// transforms drawn as the render draws them (by weight, or the xaos
    /// chain). Fewer than asked where the game keeps leaving the plane.
    pub fn seeds(&self, n: usize) -> Vec<[f64; 2]> {
        let mut runs = self.runs();
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut unit = move || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((state >> 11) as f64) / ((1u64 << 53) as f64)
        };
        let mut out = Vec::with_capacity(n);
        let (mut z, mut prev, mut age) = ([0.1, 0.2], None, 0usize);
        for _ in 0..(64 + 16 * n) * 4 {
            let t = self.chain.draw(prev, unit());
            prev = Some(t);
            match runs.forward(t as u32, z).filter(|y| finite(*y) && y[0].hypot(y[1]) < 1e6) {
                Some(y) => {
                    z = y;
                    age += 1;
                }
                None => {
                    z = [unit() * 2.0 - 1.0, unit() * 2.0 - 1.0];
                    prev = None;
                    age = 0;
                }
            }
            // Past its burn-in, and apart: every sixteenth point.
            if age >= 64 && age % 16 == 0 {
                out.push(z);
                if out.len() == n {
                    break;
                }
            }
        }
        out
    }
}

impl Runs<'_> {
    /// The transform `index`'s map at `z`; `None` for an index the flame
    /// does not draw.
    pub fn forward(&mut self, index: u32, z: [f64; 2]) -> Option<[f64; 2]> {
        let m = self.of.maps.get(index as usize)?.as_ref()?;
        let v = m.pre.apply(z);
        let mut sum = [0.0f64; 2];
        for (p, run) in m.parts.iter().zip(&mut self.runs[index as usize]) {
            let k = Derived::forward_with(&mut run.0, v, 0.0);
            sum = [sum[0] + p.weight * k[0], sum[1] + p.weight * k[1]];
        }
        Some(m.post.apply(sum))
    }

    /// `F(z + d) - F(z)` for the transform `index`, every term of the
    /// size of `d`: the affines enter by their linear parts alone.
    pub fn difference(&mut self, index: u32, z: [f64; 2], d: [f64; 2]) -> Option<[f64; 2]> {
        let m = self.of.maps.get(index as usize)?.as_ref()?;
        let v = m.pre.apply(z);
        let e = lin(&m.pre.m, d);
        let mut sum = [0.0f64; 2];
        for (p, run) in m.parts.iter().zip(&mut self.runs[index as usize]) {
            let k = Derived::difference_with(&mut run.1, v, e, 0.0);
            sum = [sum[0] + p.weight * k[0], sum[1] + p.weight * k[1]];
        }
        Some(lin(&m.post.m, sum))
    }

    /// The map's Jacobian at `z`, a column an offset: the differences
    /// cancel nothing, so the step can be far under where a subtraction
    /// would round. `None` where it is not finite.
    pub fn jacobian(&mut self, index: u32, z: [f64; 2]) -> Option<[[f64; 2]; 2]> {
        let h = 1e-9 * z[0].hypot(z[1]).max(1e-3);
        let x = self.difference(index, z, [h, 0.0])?;
        let y = self.difference(index, z, [0.0, h])?;
        let j = [[x[0] / h, y[0] / h], [x[1] / h, y[1] / h]];
        j.iter().flatten().all(|v| v.is_finite()).then_some(j)
    }

    /// A word's orbit from `x0`: the point before each step, and its end.
    /// `None` where it leaves the plane or names a transform these maps
    /// do not have.
    pub fn orbit(&mut self, syms: &[u32], x0: [f64; 2]) -> Option<Vec<[f64; 2]>> {
        let mut z = Vec::with_capacity(syms.len() + 1);
        z.push(x0);
        for &s in syms {
            let y = self.forward(s, *z.last().expect("seeded")).filter(|y| finite(*y))?;
            z.push(y);
        }
        Some(z)
    }

    /// Back along an orbit `z` of the word `syms`: `P_k = J_{n-1} ... J_k`.
    /// Its largest singular value carries an error at `k` to the end; its
    /// smallest, a disc of radius `r` at the end back to `k` -- how big
    /// the word's region is there. Infinite before a step whose Jacobian
    /// is not finite.
    fn along(&mut self, syms: &[u32], z: &[[f64; 2]], r: f64) -> (Vec<f64>, Vec<f64>) {
        let n = syms.len();
        let mut amp = vec![f64::INFINITY; n + 1];
        let mut size = vec![f64::INFINITY; n + 1];
        amp[n] = 1.0;
        size[n] = r;
        let mut prod = [[1.0f64, 0.0], [0.0, 1.0]];
        for k in (0..n).rev() {
            let Some(j) = self.jacobian(syms[k], z[k]) else { break };
            prod = [
                [prod[0][0] * j[0][0] + prod[0][1] * j[1][0], prod[0][0] * j[0][1] + prod[0][1] * j[1][1]],
                [prod[1][0] * j[0][0] + prod[1][1] * j[1][0], prod[1][0] * j[0][1] + prod[1][1] * j[1][1]],
            ];
            let (smin, smax) = singular_values_of(prod);
            if !(smax.is_finite() && smin > 0.0) {
                break;
            }
            amp[k] = smax;
            size[k] = r / smin;
        }
        (amp, size)
    }

    /// **A reference from one sample of the ladder** (section 13, item 6):
    /// the word `syms` run in f64 from `x0`, a sample that ends within
    /// `radius` of `centre`. `m` is where an absolute step's error, carried
    /// to the end, first misses `tolerance` of the radius -- at least one
    /// step in offsets, at most all but the first. Back: `m`, the chain
    /// from it, and how far apart two samples at `m` are still one piece
    /// (four of the disc's sizes there, as the walk takes it).
    pub fn reference(&mut self, syms: &[u32], x0: [f64; 2], centre: [f64; 2], radius: f64, tolerance: f64) -> Option<(usize, RefChain, f64)> {
        let n = syms.len();
        if n < 2 {
            return None;
        }
        let z = self.orbit(syms, x0)?;
        let (amp, size) = self.along(syms, &z, radius);
        let fits = |k: usize| GPU_STEP_ERROR * z[k][0].hypot(z[k][1]) * amp[k] <= tolerance * radius;
        let m = (1..n).find(|&k| !fits(k)).map_or(n - 1, |first| first.saturating_sub(1).max(1));
        let apart = 4.0 * size[m];
        apart.is_finite().then(|| (m, RefChain { bases: z[m..n].to_vec(), finals: Vec::new(), end: [z[n][0] - centre[0], z[n][1] - centre[1]] }, apart))
    }

    /// Another chain for a reference of `m`: the same word from another
    /// sample's start, one whose point at `m` is far from the chains it
    /// has. With that point, for telling the pieces apart.
    pub fn chain(&mut self, syms: &[u32], x0: [f64; 2], m: usize, centre: [f64; 2]) -> Option<RefChain> {
        let n = syms.len();
        let z = self.orbit(syms, x0)?;
        Some(RefChain { bases: z[m..n].to_vec(), finals: Vec::new(), end: [z[n][0] - centre[0], z[n][1] - centre[1]] })
    }

    /// **One word's references**, as `Backward::word_refs` makes the
    /// walk's: the word run in f64 from `seeds` until some land near the
    /// view; `m`, the first step taken as an offset, where an absolute
    /// step's error (`GPU_STEP_ERROR`), carried to the end through the
    /// remaining steps' Jacobian along every landed orbit, first misses
    /// `PLOT_TOLERANCE`; and a reference a cluster of the landed orbits at
    /// `m`. `None` where no seed lands, the word names a transform these
    /// maps do not have, or no step needs an offset.
    pub fn word_refs(&mut self, word: &[u32], seeds: &[[f64; 2]], view: View) -> Option<WordRefs> {
        let (c, r) = (view.centre, view.radius);
        let n = word.len();
        if n == 0 || word.iter().any(|&s| sym_arm(s) != 0) {
            return None;
        }
        let syms: Vec<u32> = word.iter().map(|&s| sym_transform(s)).collect();
        let mut orbits: Vec<Vec<[f64; 2]>> = Vec::new();
        for &x0 in seeds {
            let Some(z) = self.orbit(&syms, x0) else { continue };
            if (z[n][0] - c[0]).hypot(z[n][1] - c[1]) <= 2.0 * r {
                orbits.push(z);
                if orbits.len() == LANDED {
                    break;
                }
            }
        }
        if orbits.is_empty() {
            return None;
        }
        let all: Vec<(Vec<f64>, Vec<f64>)> = orbits.iter().map(|z| self.along(&syms, z, r)).collect();
        // Every absolute step must fit, along every landed orbit: the
        // walk's rule (`word_refs`), for its reasons.
        let fits = |k: usize| orbits.iter().zip(&all).all(|(z, (amp, _))| GPU_STEP_ERROR * z[k][0].hypot(z[k][1]) * amp[k] <= PLOT_TOLERANCE * r);
        let m = match (1..=n).find(|&k| !fits(k)) {
            Some(first) => first.saturating_sub(1).max(1),
            None => return None,
        };
        if m >= n {
            return None;
        }
        // One reference a cluster at `m`, farthest first: two are one
        // within four sizes of the word's region there.
        let apart = 4.0 * all[0].1[m];
        let mut chosen = vec![0usize];
        while chosen.len() < MAX_CHAINS {
            let far = (0..orbits.len())
                .map(|j| (j, chosen.iter().map(|&i| (orbits[j][m][0] - orbits[i][m][0]).hypot(orbits[j][m][1] - orbits[i][m][1])).fold(f64::INFINITY, f64::min)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match far {
                Some((j, d)) if d > apart => chosen.push(j),
                _ => break,
            }
        }
        let chains = chosen.into_iter().map(|j| RefChain { bases: orbits[j][m..n].to_vec(), finals: Vec::new(), end: [orbits[j][n][0] - c[0], orbits[j][n][1] - c[1]] }).collect();
        Some(WordRefs { m, chains })
    }
}

/// **The references a ladder's samples are carried by, as its kernel
/// reads them** (`ladder_offsets.wgsl`; section 13, item 6): the render's
/// table in little -- a header, the rows, and a reference after another,
/// each a word's record (only the symbols its offset steps read, from `m`
/// on) and its block of chains.
pub struct RefTable {
    pub floats: Vec<f32>,
    /// Each reference's record and block, as a job names them.
    pub at: Vec<[u32; 2]>,
}

impl RefTable {
    /// The table for `rows` ([`Carried::rows`]) and `refs`: each a word's
    /// newest symbols (those from its `m` on) and its chains, for words of
    /// `l` symbols.
    pub fn of(rows: &[f32], l: usize, refs: &[(&[u32], &WordRefs)]) -> RefTable {
        // The header the offset steps read: where the rows are (slot 2),
        // no shift (4, 5) and no finals (7).
        const HEADER: usize = 8;
        let even = |v: &mut Vec<f32>| {
            if v.len() % 2 == 1 {
                v.push(0.0);
            }
            v.len()
        };
        let mut floats = vec![0.0f32; HEADER];
        floats[0] = (4 + l) as f32;
        floats[1] = refs.len() as f32;
        floats[2] = HEADER as f32;
        floats.extend_from_slice(rows);
        let mut at = Vec::with_capacity(refs.len());
        for (suffix, r) in refs {
            debug_assert_eq!(suffix.len(), l - r.m, "a reference's symbols are its offset steps'");
            let record = even(&mut floats);
            floats.resize(record + 4 + l, 0.0);
            floats[record + 3] = l as f32;
            for (k, &sym) in suffix.iter().enumerate() {
                floats[record + 4 + r.m + k] = sym as f32;
            }
            let block = even(&mut floats);
            floats.push(r.m as f32);
            floats.push(r.chains.len() as f32);
            for ch in &r.chains {
                // The first in the world's frame, the rest in their
                // kernels' (`cylinder::framed`), as the render's table.
                for (j, z) in ch.bases.iter().enumerate() {
                    let v = match suffix.get(j) {
                        Some(&sym) if j > 0 => crate::scene::cylinder::framed(rows, sym, *z),
                        _ => *z,
                    };
                    floats.push(v[0] as f32);
                    floats.push(v[1] as f32);
                }
                floats.push(ch.end[0] as f32);
                floats.push(ch.end[1] as f32);
            }
            at.push([record as u32, block as u32]);
        }
        RefTable { floats, at }
    }
}

/// **A plan with its references**, where it had none and the view is deep
/// enough to need them: `plan`'s words replayed in offsets through
/// `flame`'s derived differences. A plan that composes (it needs none),
/// one with references already (the walk's), a view f32 still resolves,
/// or a flame [`Carried::of`] does not take, is returned as it came.
pub fn carry(mut plan: Cylinders, flame: &Flame, registry: &VariationRegistry, view: View) -> Cylinders {
    if plan.composable || !plan.refs.is_empty() || plan.words.is_empty() || view.plotted {
        return plan;
    }
    let Some(carried) = Carried::of(flame, registry) else { return plan };
    let seeds = carried.seeds(SEEDS);
    if seeds.is_empty() {
        return plan;
    }
    // The walk's test (`Backward::needs_offsets`): the view under a share
    // of the attractor's scale, or of its own distance from the origin.
    let extent = seeds.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
    if !(view.radius < SWITCH_SHARE * extent.max(view.centre[0].hypot(view.centre[1]))) {
        return plan;
    }
    // A reference ends where the table is read from: the plan's centre
    // (`pack_words`; the table's shift moves it to the view's).
    let view = View { centre: plan.view_centre, ..view };
    #[cfg(not(target_arch = "wasm32"))]
    let refs: Vec<Option<WordRefs>> = {
        use rayon::prelude::*;
        plan.words.par_iter().map_init(|| carried.runs(), |runs, w| runs.word_refs(&w.word, &seeds, view)).collect()
    };
    #[cfg(target_arch = "wasm32")]
    let refs: Vec<Option<WordRefs>> = {
        let mut runs = carried.runs();
        plan.words.iter().map(|w| runs.word_refs(&w.word, &seeds, view)).collect()
    };
    if refs.iter().any(Option::is_some) {
        plan.refs = refs;
        plan.offset_rows = carried.rows();
        plan.derived = true;
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::backward::PlanOptions;
    use crate::scene::plan_gpu::{GpuPlanner, PlanGpu};
    use crate::variations::global_registry;

    fn transform(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, w: f32, parts: &[(&str, f32)]) -> Transform {
        let mut t = Transform::default();
        (t.a, t.b, t.c, t.d, t.e, t.f, t.weight) = (a, b, c, d, e, f, w);
        t.variations.clear();
        t.variation_order.clear();
        for (name, v) in parts {
            t.set_variation(name, *v);
        }
        t
    }

    /// The ladder's experiments' flame: no planner proves it.
    fn nonlinear() -> Flame {
        let mut flame = Flame::default();
        flame.transforms = vec![
            transform(0.5, -0.1, 0.1, 0.5, 0.0, 0.0, 2.0, &[("linear", 0.6), ("sinusoidal", 0.4)]),
            transform(0.45, 0.0, 0.0, 0.55, 0.5, 0.0, 1.0, &[("linear", 0.5), ("swirl", 0.3)]),
            transform(0.4, 0.2, -0.2, 0.4, 0.25, 0.5, 0.5, &[("linear", 0.7), ("horseshoe", 0.2)]),
        ];
        flame
    }

    /// One with a post-affine and parameters, which the forward planner
    /// bounds: what the rows' affines and values are for.
    fn bounded() -> Flame {
        let mut flame = Flame::default();
        let mut a = transform(0.5, 0.0, 0.0, 0.5, -0.4, 0.1, 1.0, &[("linear", 0.8), ("spherical", 0.05)]);
        a.post_affine_enabled = true;
        (a.post_a, a.post_b, a.post_c, a.post_d, a.post_e, a.post_f) = (0.9, 0.2, -0.2, 0.9, 0.05, -0.1);
        let mut b = transform(0.45, 0.15, -0.15, 0.45, 0.45, 0.0, 1.0, &[("linear", 0.7), ("curl", 0.2)]);
        b.variation_params.insert("curl.c1".into(), 0.3);
        b.variation_params.insert("curl.c2".into(), 0.1);
        let c = transform(0.4, 0.0, 0.0, 0.5, 0.0, 0.5, 1.0, &[("linear", 1.0)]);
        flame.transforms = vec![a, b, c];
        flame
    }

    fn device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::all(), ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .expect("adapter");
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("carried test"), ..Default::default() })).expect("device")
    }

    /// **A transform's difference is its map's**, and its Jacobian the
    /// difference's derivative: the sum of the parts between the affines,
    /// against the map taken twice in f64, at offsets f64 still resolves.
    /// And what is not carried is refused: a flame that draws, one with a
    /// final, one with post-symmetry.
    #[test]
    fn a_transforms_difference_is_its_maps() {
        let reg = global_registry();
        for (name, flame) in [("nonlinear", nonlinear()), ("bounded", bounded())] {
            let carried = Carried::of(&flame, &reg).unwrap_or_else(|| panic!("{name} is carried"));
            let mut runs = carried.runs();
            let seeds = carried.seeds(16);
            assert!(seeds.len() == 16, "{name}: the game gave {} points", seeds.len());
            for (i, &z) in seeds.iter().enumerate() {
                for t in 0..flame.transforms.len() as u32 {
                    for d in [[3e-4, -2e-4], [2e-8, 3e-8]] {
                        let a = runs.forward(t, z).expect("a map");
                        let b = runs.forward(t, [z[0] + d[0], z[1] + d[1]]).expect("a map");
                        let got = runs.difference(t, z, d).expect("a difference");
                        let want = [b[0] - a[0], b[1] - a[1]];
                        let off = (got[0] - want[0]).hypot(got[1] - want[1]);
                        assert!(off <= 1e-6 * want[0].hypot(want[1]) + 1e-22, "{name}, transform {t}, point {i}: the difference {got:?} is not the map's {want:?}");
                    }
                    let j = runs.jacobian(t, z).expect("a Jacobian");
                    let d = [1e-7, -2e-7];
                    let got = lin(&j, d);
                    let want = runs.difference(t, z, d).expect("a difference");
                    assert!((got[0] - want[0]).hypot(got[1] - want[1]) <= 1e-5 * want[0].hypot(want[1]), "{name}, transform {t}: the Jacobian is not the difference's derivative");
                }
            }
            // The rows: one a transform, its block where its slot 3 says.
            let rows = carried.rows();
            for (t, tr) in flame.transforms.iter().enumerate() {
                let at = t * ROW_FLOATS;
                assert_eq!((rows[at], rows[at + 1], rows[at + 5]), (1.0, KERNEL, 1.0));
                let block = at + rows[at + 3] as usize;
                assert_eq!(rows[block] as usize, tr.variations.values().filter(|w| **w != 0.0).count(), "{name}: transform {t}'s parts");
                // A z-only variation is nothing in the plane: no part.
                let mut flat = flame.clone();
                flat.transforms[t].set_variation("flatten", 1.0);
                let with = Carried::of(&flat, &reg).expect("flatten is nothing in the plane").rows();
                assert_eq!(with, rows, "{name}: flatten changed transform {t}'s rows");
            }
        }
        let mut draws = nonlinear();
        draws.transforms[0].set_variation("julian", 0.3);
        assert!(Carried::of(&draws, &reg).is_none(), "a flame that draws is the walk's");
        let mut blurred = nonlinear();
        blurred.transforms[0].set_variation("blur", 0.3);
        assert!(Carried::of(&blurred, &reg).is_none(), "a blur has no difference");
        let mut sym = nonlinear();
        sym.post_symmetry.ty = PostSymmetryType::Point;
        sym.post_symmetry.order = 3;
        assert!(Carried::of(&sym, &reg).is_none(), "post-symmetry is plotted in the world's coordinates");
    }

    /// **The ladder's pass in offsets is f64's, per sample** (section 13,
    /// item 6, step 1). Words with references -- a plan's, made as the
    /// render's are -- packed as the ladder's kernel reads them
    /// (`RefTable`), each run on the GPU from points of the attractor
    /// (`PlanGpu::ladder_offsets`): its end less the centre against f64
    /// from the same f32-rounded point, in pixels of a 1280 x 720 frame,
    /// for samples landing in the view. And the distance it reports from
    /// the sample at `m` to the nearest base, against the CPU's.
    #[test]
    #[ignore = "needs a GPU"]
    fn the_ladders_pass_in_offsets_is_f64s() {
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut failures = Vec::new();
        for (name, flame) in [("nonlinear", nonlinear()), ("bounded", bounded())] {
            let reg = global_registry();
            let carried = Carried::of(&flame, &reg).expect("carried");
            let seeds = carried.seeds(64);
            let mut gpu = PlanGpu::new(&device, &queue, &flame, &seeds);
            let mut runs = carried.runs();
            for zoom in [1e4f64, 1e6] {
                let view = View::of(zoom, seeds[seeds.len() * 3 / 4], 1280, 720);
                let px = view.radius / (1280f64.hypot(720.0) / 2.0);
                let plan = Cylinders::plan_opts(&flame, &reg, view, PlanOptions { gpu: Some(&planner), ..Default::default() }).expect("a plan");
                let step = (plan.words.len() / 200).max(1);
                let picked: Vec<usize> = (0..plan.words.len()).step_by(step).filter(|w| plan.refs[*w].is_some()).collect();
                let l = plan.words.iter().map(|w| w.word.len()).max().expect("words");
                // Words of one length, as the ladder's are: the shorter
                // padded in front with a symbol (its steps are absolute,
                // whatever they are).
                let padded: Vec<Vec<u32>> = picked.iter().map(|&w| [vec![0u32; l - plan.words[w].word.len()], plan.words[w].word.clone()].concat()).collect();
                let refs: Vec<WordRefs> = picked.iter().zip(&padded).map(|(&w, _)| {
                    let mut r = plan.refs[w].clone().expect("picked for its references");
                    r.m += l - plan.words[w].word.len();
                    r
                }).collect();
                let pairs: Vec<(&[u32], &WordRefs)> = padded.iter().zip(&refs).map(|(w, r)| (&w[r.m..], r)).collect();
                let table = RefTable::of(&carried.rows(), l, &pairs);
                gpu.set_ladder_table(&table.floats);
                let (mut words, mut meta, mut which) = (Vec::new(), Vec::new(), Vec::new());
                for (k, w) in padded.iter().enumerate() {
                    for i in (0..seeds.len()).step_by(2) {
                        words.extend_from_slice(w);
                        meta.push([table.at[k][0], table.at[k][1], i as u32, 0]);
                        which.push((k, i));
                    }
                }
                let got = gpu.ladder_offsets(&flame, &words, l, &meta);
                let (mut errs, mut near_off) = (Vec::new(), 0.0f64);
                for ((k, i), g) in which.iter().zip(&got) {
                    let mut x = Some([seeds[*i][0] as f32 as f64, seeds[*i][1] as f32 as f64]);
                    let mut at_m = None;
                    for (s, &sym) in padded[*k].iter().enumerate() {
                        if s == refs[*k].m {
                            at_m = x;
                        }
                        x = x.and_then(|x| runs.forward(sym_transform(sym), x));
                    }
                    let (Some(x), Some(mid)) = (x, at_m) else { continue };
                    let want = [x[0] - view.centre[0], x[1] - view.centre[1]];
                    if !(want[0].hypot(want[1]) <= 2.0 * view.radius) {
                        continue;
                    }
                    errs.push((g[0] as f64 - want[0]).hypot(g[1] as f64 - want[1]) / px);
                    let near = refs[*k].chains.iter().map(|c| (mid[0] - c.bases[0][0]).hypot(mid[1] - c.bases[0][1])).fold(f64::INFINITY, f64::min);
                    near_off = near_off.max(((g[2] as f64).sqrt() - near).abs());
                }
                errs.sort_by(f64::total_cmp);
                let p99 = errs.get((errs.len() * 99 / 100).min(errs.len().saturating_sub(1))).copied().unwrap_or(f64::NAN);
                println!("  {name} {zoom:.0e}: {} words of {l}, {} samples in view: p99 {p99:.4} px, worst {:.4} px; the distance to a base off by {near_off:.1e} at most", picked.len(), errs.len(), errs.last().copied().unwrap_or(f64::NAN));
                if errs.len() < 50 || !(p99 <= 0.1) {
                    failures.push(format!("{name} {zoom:.0e}: {} samples, p99 {p99:.4} px", errs.len()));
                }
                // The absolute steps before `m` are f32's: so is this.
                if !(near_off <= 1e-4) {
                    failures.push(format!("{name} {zoom:.0e}: the distance to a base is off by {near_off:.1e}"));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// **The offset replay holds per sample** (section 13, item 4; the
    /// walk's is `the_offset_replay_holds_per_sample`). A plan the forward
    /// planner or the ladder made, with derived references, packed as the
    /// render packs it; its words run on the GPU through the render's own
    /// replay (`PlanGpu::offset_endpoints`: absolute to `m`, then the
    /// plain replay and the offsets) from points of the attractor, and on
    /// the CPU in f64 from the same f32-rounded points. Error in pixels of
    /// a 1280 x 720 frame, for samples landing in the view.
    ///
    /// At a zoom f32 resolves there are no references and the plain
    /// replay must agree with f64: that the CPU's maps are the shader's.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_derived_offset_replay_holds_per_sample() {
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut flames = vec![("nonlinear".to_string(), nonlinear()), ("bounded".to_string(), bounded())];
        // Under xaos, one that cycles: a word is then run only by the
        // orbits its first transform may follow.
        {
            let mut flame = nonlinear();
            flame.xaos = Some(vec![vec![0.0, 1.0, 1.0], vec![1.0, 0.0, 0.0], vec![1.0, 0.0, 0.0]]);
            flames.push(("nonlinear-cycle".to_string(), flame));
        }
        // An affine flame under xaos: the forward planner's, which plans
        // in f64 at any depth, replayed because a word's chance is the
        // chain's -- in f32 until now.
        {
            let mut flame = nonlinear();
            for (t, to) in flame.transforms.iter_mut().zip([[0.0f32, 0.0], [0.5, 0.0], [0.25, 0.5]]) {
                (t.a, t.b, t.c, t.d, t.e, t.f) = (0.5, 0.0, 0.0, 0.5, to[0], to[1]);
                t.variations.clear();
                t.variation_order.clear();
                t.set_variation("linear", 1.0);
            }
            flame.xaos = Some(vec![vec![1.0, 0.0, 1.0], vec![1.0, 1.0, 0.2], vec![0.5, 1.0, 1.0]]);
            flames.push(("affine-xaos".to_string(), flame));
        }
        // Flames of the corpus the forward planner replays, where the
        // machine has them (`output/` is not in the repository).
        for want in ["spherical", "schottky1", "schottky2"] {
            let text = ["fae", "fflame"].iter().find_map(|ext| std::fs::read_to_string(format!("output/flame-zoom/{want}.{ext}")).ok());
            if let Some(cfg) = text.and_then(|t| serde_json::from_str::<crate::config::FractalConfig>(&t).ok()) {
                flames.push((format!("flame-zoom/{want}"), cfg.flame));
            }
        }
        let mut failures = Vec::new();
        let mut deep_judged = 0;
        for (name, flame) in &flames {
            let reg = global_registry();
            let carried = match Carried::try_of(flame, &reg) {
                Ok(c) => c,
                Err(why) => {
                    println!("  {name}: not carried ({why})");
                    continue;
                }
            };
            let seeds = carried.seeds(64);
            let gpu = PlanGpu::new(&device, &queue, flame, &seeds);
            let mut runs = carried.runs();
            let zooms: Vec<f64> = std::env::var("OFFSET_ZOOMS").ok().map(|v| v.split(',').filter_map(|z| z.trim().parse().ok()).collect()).unwrap_or_else(|| vec![1e2, 3e3, 1e4, 1e5, 1e6, 1e8, 1e10, 1e12]);
            for zoom in zooms {
                let at = seeds[seeds.len() * 3 / 4];
                let view = View::of(zoom, at, 1280, 720);
                let px = view.radius / (1280f64.hypot(720.0) / 2.0);
                let started = std::time::Instant::now();
                let opts = PlanOptions { gpu: Some(&planner), ..Default::default() };
                let plan = match Cylinders::plan_opts(flame, &reg, view, opts) {
                    Ok(p) => p,
                    Err(why) => {
                        println!("  {name} {zoom:.0e}: no plan ({})", format!("{why:?}").chars().take(60).collect::<String>());
                        continue;
                    }
                };
                let took = started.elapsed();
                let with = plan.refs.iter().flatten().count();
                // The references' own share of that: the plan made again
                // without them, and carried.
                let mut bare = plan.clone();
                bare.refs.clear();
                bare.offset_rows.clear();
                bare.derived = false;
                let started = std::time::Instant::now();
                let again = carry(bare, flame, &reg, view);
                let carrying = started.elapsed();
                assert_eq!(again.refs, plan.refs, "{name} {zoom:.0e}: the references are not the same made twice");
                let steps: usize = plan.refs.iter().flatten().map(|r| r.chains.iter().map(|c| c.bases.len()).sum::<usize>()).sum();
                let m_mean = plan.refs.iter().zip(&plan.words).filter_map(|(r, w)| r.as_ref().map(|r| (w.word.len() - r.m) as f64)).sum::<f64>() / with.max(1) as f64;
                let table = crate::scene::cylinder::pack_words(&plan, flame);
                let stride = table[0] as usize;
                let blocks = table[3] as usize;
                if with > 0 && blocks == 0 {
                    failures.push(format!("{name} {zoom:.0e}: {with} words' references do not fit their table"));
                    continue;
                }
                let step = (plan.words.len() / 300).max(1);
                let mut jobs: Vec<[f32; 4]> = Vec::new();
                let mut which: Vec<(usize, usize)> = Vec::new();
                for w in (0..plan.words.len()).step_by(step) {
                    if with > 0 && plan.refs[w].is_none() {
                        continue;
                    }
                    let rec = (crate::scene::cylinder::HEADER_FLOATS + w * stride) as f32;
                    let blk = if with > 0 { table[blocks + w] } else { 0.0 };
                    for (i, p) in seeds.iter().enumerate().step_by(2) {
                        jobs.push([rec, blk, p[0] as f32, p[1] as f32]);
                        which.push((w, i));
                    }
                }
                if jobs.is_empty() {
                    println!("  {name} {zoom:.0e}: no word to check");
                    continue;
                }
                let got = gpu.offset_endpoints(flame, &table, &jobs);
                let (mut n, mut plain, mut off) = (0usize, Vec::new(), Vec::new());
                for ((w, i), g) in which.iter().zip(&got) {
                    let p0 = seeds[*i];
                    let mut x = Some([p0[0] as f32 as f64, p0[1] as f32 as f64]);
                    for &s in &plan.words[*w].word {
                        x = x.and_then(|x| runs.forward(sym_transform(s), x));
                    }
                    let Some(x) = x else { continue };
                    let want = [x[0] - view.centre[0], x[1] - view.centre[1]];
                    if !(want[0].hypot(want[1]) <= 2.0 * view.radius) {
                        continue;
                    }
                    n += 1;
                    plain.push((g[0] as f64 - view.centre[0] - want[0]).hypot(g[1] as f64 - view.centre[1] - want[1]) / px);
                    if with > 0 {
                        off.push((g[2] as f64 - want[0]).hypot(g[3] as f64 - want[1]) / px);
                    }
                }
                let stats = |v: &mut Vec<f64>| {
                    if v.is_empty() {
                        return (f64::NAN, f64::NAN, f64::NAN);
                    }
                    v.sort_by(f64::total_cmp);
                    (v.iter().sum::<f64>() / v.len() as f64, v[(v.len() * 99 / 100).min(v.len() - 1)], *v.last().expect("some"))
                };
                let (pm, p99, pw) = stats(&mut plain);
                let (om, o99, ow) = stats(&mut off);
                println!(
                    "  {name} {zoom:.0e}: {} words of {} ({with} with references, {m_mean:.1} offset steps a word, {steps} in the table), planned in {took:.2?} of which the references {carrying:.2?}; {n} in view | plain: mean {pm:.3} p99 {p99:.3} worst {pw:.3} px | offsets: mean {om:.4} p99 {o99:.4} worst {ow:.4} px",
                    plan.words.len(),
                    plan.depth,
                );
                if n < 50 {
                    continue;
                }
                // The maps' agreement: f32 resolves this view.
                if zoom <= 1e2 && !(p99 <= 0.05) {
                    failures.push(format!("{name} {zoom:.0e}: the plain replay is {p99:.3} px (99th percentile) from the CPU's maps"));
                }
                if with > 0 {
                    deep_judged += 1;
                    if !(o99 <= 0.1) {
                        failures.push(format!("{name} {zoom:.0e}: the offset replay is {o99:.4} px (99th percentile) from f64"));
                    }
                }
            }
        }
        assert!(deep_judged > 0, "no plan with references was judged");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
