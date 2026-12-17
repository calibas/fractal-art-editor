//! **A built-in variation's forward difference, derived from its Rhai
//! twin** (docs/projects/general-deep-zoom.md, section 13, item 1).
//!
//! Past f32 a forced sample is carried as an offset `d` from a reference
//! orbit the CPU ran in f64, each map applied as `F(Z + d) - F(Z)` formed
//! without the subtraction. The inverse walk has those differences for
//! nine kernels, written by hand (`scene::forward_delta`,
//! `replay_delta.wgsl`). `lang::delta::variation_difference` derives one
//! from a variation's own source, which was built for Rhai variations that
//! declare an inverse (`user_inverse`). This is the same pair -- the map
//! and its difference, for the interpreter and as WGSL -- for any built-in
//! whose twin derives, with no inverse asked for: 377 of the registry's
//! 647 (`which_variations_derive_a_difference`).
//!
//! A transform as a sum of them, the rows and the references are
//! `scene::carried` (section 13's items 2 to 4).

use crate::lang::builtins::C64;
use crate::lang::interp::{Env, ParamValues, VariationRun};
use crate::lang::ir::Program;
use std::sync::Arc;

/// A built-in's map and its derived difference.
pub struct Derived {
    /// The offset replay's name for it: a row names a difference by this
    /// and the shader switches on it (`user_inverse::difference_id`, so a
    /// shader that kept a variation the flame dropped still picks the
    /// right one).
    pub id: u32,
    /// The twin's transformation, its draws read from the colour channel
    /// where it draws (`delta::draw_as_color`): the map at a given draw.
    forward: Program,
    /// `F(Z + d) - F(Z)`: the reference point its input, the deviation its
    /// `ctx.accum`, the draw its colour channel.
    difference: Program,
    /// The difference as the offset replay calls it
    /// (`lang::wgsl::difference_kernel`): `fn fd_derived_{id}(z, d, base,
    /// u)`, its values read through `get_param(base, 0u, slot)`.
    pub wgsl: String,
    /// Whether the map draws.
    pub draws: bool,
    /// Whether a replay may carry it as an offset: it draws nothing and
    /// reads no colour (the offset steps have neither), and it is not a
    /// hash of its point ([`STEEP`]).
    pub carried: bool,
}

/// Variations whose map is a hash of the point (`sin(12.9898 x + 78.233
/// y) * 43758.5453`, its fraction an angle): the derived form is one
/// branch's, and holds for offsets under about 1e-11 only
/// (`each_derived_difference_is_its_maps`). A replay keeps them absolute.
const STEEP: [&str; 2] = ["circular", "circular2"];

impl Derived {
    /// `name`'s, where its twin compiles as a 2D transformation, its
    /// difference derives, and the difference lowers to WGSL that
    /// validates. `None` otherwise: a replay keeps such a variation's
    /// steps absolute.
    pub fn of(name: &str) -> Option<Derived> {
        let source = crate::variations::twins::source(name)?;
        let twin = crate::lang::rhai::transformation(source).ok()?;
        let difference = crate::lang::delta::variation_difference(&twin)?;
        let id = crate::variations::user_inverse::difference_id(name);
        let wgsl = crate::lang::wgsl::difference_kernel(&difference, &wgsl_name(id)).ok()?;
        #[cfg(not(target_arch = "wasm32"))]
        crate::lang::wgsl::validate_inverse_kernel(&wgsl).ok()?;
        let shape = crate::lang::wgsl::variation_shape(&twin).ok()?;
        let draws = shape.rng;
        let forward = if draws { crate::lang::delta::draw_as_color(&twin)? } else { twin };
        let carried = !draws && !shape.color && !STEEP.contains(&name);
        Some(Derived { id, forward, difference, wgsl, draws, carried })
    }

    /// [`Self::of`], made once a name and kept for the session: a twin's
    /// source is the binary's own, so its answer never changes. (Each
    /// costs a Rhai compile, a derivation and a naga validation.)
    pub fn cached(name: &str) -> Option<Arc<Derived>> {
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};
        static KEPT: OnceLock<Mutex<HashMap<String, Option<Arc<Derived>>>>> = OnceLock::new();
        let kept = KEPT.get_or_init(Default::default);
        if let Some(hit) = kept.lock().unwrap_or_else(|e| e.into_inner()).get(name) {
            return hit.clone();
        }
        // Made outside the lock: a derivation is slow, and two threads
        // making the same one agree.
        let made = Self::of(name).map(Arc::new);
        kept.lock().unwrap_or_else(|e| e.into_inner()).entry(name.to_string()).or_insert(made).clone()
    }

    /// The values both programs run at: the parameters' slots as a flame
    /// packs them (a twin carries its built-in's parameters exactly, in
    /// order).
    pub fn params(&self, slots: &[f32]) -> ParamValues {
        ParamValues::from_slots(&self.forward, slots)
    }

    /// What the shader's difference reads through `get_param(base, 0u,
    /// slot)`: the parameters' slots, then the difference's `prepare`
    /// values.
    pub fn values(&self, slots: &[f32]) -> Vec<f32> {
        let mut v = slots.to_vec();
        v.extend(crate::lang::interp::globals(&self.difference, &self.params(slots), &Env::at(C64::ZERO, 1)));
        v
    }

    /// A run of the map at `params`, kept by a caller that calls it often
    /// ([`forward_with`](Self::forward_with)).
    pub fn forward_run<'a>(&'a self, params: &'a ParamValues) -> VariationRun<'a> {
        VariationRun::new(&self.forward, params, 1)
    }

    /// A run of the difference at `params`
    /// ([`difference_with`](Self::difference_with)).
    pub fn difference_run<'a>(&'a self, params: &'a ParamValues) -> VariationRun<'a> {
        VariationRun::new(&self.difference, params, 1)
    }

    /// The map at `z` and the draw `u`, on a kept run.
    pub fn forward_with(run: &mut VariationRun, z: [f64; 2], u: f64) -> [f64; 2] {
        run.reset_locals();
        run.set_color(u);
        let out = run.call(C64::new(z[0], z[1]), C64::ZERO, 1.0).0;
        [out.re, out.im]
    }

    /// `F(z + d) - F(z)` at the draw `u`, on a kept run.
    pub fn difference_with(run: &mut VariationRun, z: [f64; 2], d: [f64; 2], u: f64) -> [f64; 2] {
        run.reset_locals();
        run.set_color(u);
        let out = run.call(C64::new(z[0], z[1]), C64::new(d[0], d[1]), 1.0).0;
        [out.re, out.im]
    }

    /// The map at `z`, at its parameters' defaults and the draw `u`.
    pub fn forward(&self, z: [f64; 2], u: f64) -> [f64; 2] {
        let params = ParamValues::defaults(&self.forward);
        Self::forward_with(&mut self.forward_run(&params), z, u)
    }

    /// `F(z + d) - F(z)` without the subtraction, at its parameters'
    /// defaults and the draw `u`.
    pub fn difference(&self, z: [f64; 2], d: [f64; 2], u: f64) -> [f64; 2] {
        let params = ParamValues::defaults(&self.difference);
        Self::difference_with(&mut self.difference_run(&params), z, d, u)
    }
}

/// The shader's name for the difference `id`.
pub fn wgsl_name(id: u32) -> String {
    format!("fd_derived_{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Each derived difference is its map's difference.** For every
    /// variation of the registry whose twin derives: at points of the
    /// plane and at an offset of 3e-4 and one of 2e-8, the derived
    /// `F(Z + d) - F(Z)` against the map taken twice and subtracted, which
    /// f64 still gives to eight digits at the smaller offset. Counted and
    /// printed; the variations that disagree are named.
    #[test]
    #[ignore = "a census that prints"]
    fn each_derived_difference_is_its_maps() {
        let names: Vec<String> = {
            let reg = crate::variations::global_registry();
            let mut names = reg.names().to_vec();
            names.sort();
            names
        };
        let mut state = 0x5EED_D1FFu64;
        let mut unit = move || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((state >> 11) as f64) / ((1u64 << 53) as f64)
        };
        let points: Vec<[f64; 2]> = (0..8).map(|_| [unit() * 1.8 - 0.9, unit() * 1.8 - 0.9]).collect();
        let finite = |p: [f64; 2]| p[0].is_finite() && p[1].is_finite();
        let (mut derived, mut agree, mut unjudged) = (0usize, 0usize, Vec::new());
        let mut wrong: Vec<(String, f64)> = Vec::new();
        for name in &names {
            let Some(v) = Derived::of(name) else { continue };
            derived += 1;
            let (mut judged, mut worst) = (0usize, 0.0f64);
            for z in &points {
                for d in [[3e-4, -2e-4], [2e-8, 3e-8]] {
                    let u = 0.37;
                    let (a, b) = (v.forward(*z, u), v.forward([z[0] + d[0], z[1] + d[1]], u));
                    let got = v.difference(*z, d, u);
                    if !(finite(a) && finite(b) && finite(got)) {
                        continue;
                    }
                    let want = [b[0] - a[0], b[1] - a[1]];
                    let size = want[0].hypot(want[1]);
                    // A step across a branch of the map is no small
                    // difference: the form is of one branch.
                    if size > 100.0 * d[0].hypot(d[1]) * (1.0 + a[0].hypot(a[1])) {
                        continue;
                    }
                    judged += 1;
                    let off = (got[0] - want[0]).hypot(got[1] - want[1]);
                    worst = worst.max(off / (size + 1e-9 * d[0].hypot(d[1]) + 1e-300));
                }
            }
            if judged < 4 {
                unjudged.push(name.clone());
            } else if worst <= 1e-5 {
                agree += 1;
            } else {
                wrong.push((name.clone(), worst));
            }
        }
        println!("{derived} variations derive; {agree} agree with their map's difference to 1e-5, {} do not, {} had too few points to judge", wrong.len(), unjudged.len());
        wrong.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, worst) in &wrong {
            println!("  off: {name} (by {worst:.2e} of the difference)");
        }
        println!("  not judged: {}", unjudged.join(", "));
        assert!(derived > 300, "only {derived} variations derive");
    }
}
