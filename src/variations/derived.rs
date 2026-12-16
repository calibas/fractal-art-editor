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
//! Nothing draws with these yet: the rows, the references and the replay
//! that use them are section 13's items 2 to 4.

use crate::lang::interp::{ParamValues, VariationRun};
use crate::lang::ir::Program;
use crate::lang::builtins::C64;

/// The name the difference is lowered under, for validating it; a replay
/// names its own.
const WGSL_NAME: &str = "fd_derived_dif";

/// A built-in's map and its derived difference.
pub struct Derived {
    /// The twin's transformation, its draws read from the colour channel
    /// where it draws (`delta::draw_as_color`): the map at a given draw.
    forward: Program,
    /// `F(Z + d) - F(Z)`: the reference point its input, the deviation its
    /// `ctx.accum`, the draw its colour channel.
    difference: Program,
    /// The difference as the offset replay would call it
    /// (`lang::wgsl::difference_kernel`).
    pub wgsl: String,
    /// Whether the map draws.
    pub draws: bool,
}

impl Derived {
    /// `name`'s, where its twin compiles as a 2D transformation, its
    /// difference derives, and the difference lowers to WGSL that
    /// validates. `None` otherwise: a replay keeps such a variation's
    /// steps absolute.
    pub fn of(name: &str) -> Option<Derived> {
        let source = crate::variations::twins::source(name)?;
        let twin = crate::lang::rhai::transformation(source).ok()?;
        let difference = crate::lang::delta::variation_difference(&twin)?;
        let wgsl = crate::lang::wgsl::difference_kernel(&difference, WGSL_NAME).ok()?;
        #[cfg(not(target_arch = "wasm32"))]
        crate::lang::wgsl::validate_inverse_kernel(&wgsl).ok()?;
        let draws = crate::lang::wgsl::variation_shape(&twin).is_ok_and(|s| s.rng);
        let forward = if draws { crate::lang::delta::draw_as_color(&twin)? } else { twin };
        Some(Derived { forward, difference, wgsl, draws })
    }

    /// The map at `z`, at its parameters' defaults and the draw `u`.
    pub fn forward(&self, z: [f64; 2], u: f64) -> [f64; 2] {
        let params = ParamValues::defaults(&self.forward);
        let mut run = VariationRun::new(&self.forward, &params, 1);
        run.set_color(u);
        let out = run.call(C64::new(z[0], z[1]), C64::ZERO, 1.0).0;
        [out.re, out.im]
    }

    /// `F(z + d) - F(z)` without the subtraction, at its parameters'
    /// defaults and the draw `u`.
    pub fn difference(&self, z: [f64; 2], d: [f64; 2], u: f64) -> [f64; 2] {
        let params = ParamValues::defaults(&self.difference);
        let mut run = VariationRun::new(&self.difference, &params, 1);
        run.set_color(u);
        let out = run.call(C64::new(z[0], z[1]), C64::new(d[0], d[1]), 1.0).0;
        [out.re, out.im]
    }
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
