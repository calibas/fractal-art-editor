//! `su_mobius` — SU(n)-reduced SL(2,ℂ) Möbius group limit sets
//! (Roger Bagula).
//!
//! Faithful ports of Roger Bagula's SU(n) triquasiconformal Möbius
//! group fractals (Programing4, July 2026). Each is a chaos game over
//! a baked set of 2×2 base matrices plus their inverses, every element
//! conjugated by the tunable triquasiconformal deformation
//! `C = dk(δ)·s0·qf(θ + iη)` (`dk = [[1+iδ,1],[1,1−iδ]]`,
//! `s0 = [[1,-i],[-i,1]]/√2`, `qf = rotate(θ + iη)`), read as a Möbius
//! map `z ↦ (Az+B)/(Cz+D)` of the Riemann sphere. Iterating the
//! variation plots the group's limit set (Bagula's McMullen-style
//! random-IFS orbit `NestList[maps[[RandomInteger]]]`).
//!
//! `group` selects the SU(n) family:
//! - **SU(2) 6-Group** — the "plugged two ways" 6 matrices + inverses
//!   (12 generators). Bagula's *hyper*triquasiconformal setting is the
//!   HYPERBOLIC rotation `qf = rotate(iπ/4)`: set Angle = 0, Hyper
//!   Angle = 45°. This compacts the lattice-6 group into an Apollonian
//!   disk.
//! - **SU(3) Reduced** — the eight Gell-Mann matrices reduced 3×3→2×2
//!   (`u0[i] = tt·λ[i]·t`) + inverses (16 generators). Bagula's
//!   triquasiconformal setting is the ELLIPTIC `qf = rotate(π/4)`:
//!   Angle = 45°, Hyper Angle = 0 (the defaults) — three disks down
//!   the real axis, central isospin disk most active.
//!
//! The distinction between the two families' conjugators is exactly
//! the elliptic-vs-hyperbolic rotation angle, exposed here as two
//! sliders — so the "45" and the "hyper" are both live, and the base
//! tables (in `shaders/core/su_mobius.wgsl`) are the only thing a new
//! SU(n) member would add.
//!
//! This variation covers the BAKED generator tables only (group
//! indices 0–4: SU(2) 6-Group, SU(3), SU(4), SU(5), SO(5) reduced).
//! The live reduction-tensor groups (Reduce sliders + init pass) live
//! in [`su_custom`](super::su_custom); Bagula's ⟨2,3,12⟩ Kleinian
//! *triangle* group is a separate construction (not a special-unitary
//! reduction) and lives in [`fuchsian_triangle`](super::fuchsian_triangle).
//! All three share the SL(2,ℂ) machinery in `shaders/core/su_mobius.wgsl`.
//!
//! `avoid_reversal` skips a generator's inverse right after it (no
//! `g·g⁻¹` backtracking; the inverse of local index j is
//! `(j + count/2) mod count`), drifting through the limit set instead
//! of dithering — as in `klein_group`.
//!
//! Fundamentally a map of the complex plane; the 3D body applies it in
//! xy and passes z through. Original constructions by Roger Bagula;
//! ported here.

use crate::variations::{
    definition::{Feature, VariationDef},
    VariationCategory, VariationPhase,
};
use crate::param;

/// SU(n)-reduced SL(2,ℂ) Möbius group limit sets from baked generator
/// tables (triquasiconformal conjugation).
///
/// # Authors
/// - Roger Bagula
/// - Fractals for All
/// - Claude Fable 5
pub static SU_MOBIUS: VariationDef = VariationDef {
    name: "su_mobius",
    // Kept so flames/presets referring to the pre-generalization name
    // still resolve to this variation.
    aliases: &["su3_mobius"],
    display_name: "SU(n) Möbius",
    category: VariationCategory::Advanced2D,
    phase: VariationPhase::Normal,
    features: &[Feature::NeedsRng, Feature::WritesColor, Feature::NeedsMobiusLib, Feature::AlwaysZ],
    // Slot 0: previous generator index (avoid_reversal). Slot 1: color
    // register for the Generator color mode.
    state_count: 2,
    wgsl_state_init: None,
    parameters: &[
        param!("group", "Group", enum, 1, &["SU(2) 6-Group", "SU(3) Reduced", "SU(4) Reduced", "SU(5) Reduced", "SO(5) Reduced"], "Which pattern to draw. SU(2) looks best with Angle 0 and Hyper Angle 45, SU(3) with 45 and 0, SU(5) with 4-Fold symmetry."),
        param!("avoid_reversal", "Avoid Reversal", bool, true, "Never undoes the step just taken, which spreads the points more evenly. Off, all moves are equally likely."),
        param!("conj_angle", "Angle", angle, 45.0, "Turns the pattern within its warp, which changes its whole shape."),
        param!("conj_hyper", "Hyper Angle", angle, 0.0, "How strongly the pattern is drawn into discs. 45° with Angle at 0 gives the classic SU(2) picture."),
        param!("qc_strength", "QC Strength", float, 1.0, 0.0, 2.0, "How strongly the pattern is stretched. 1 is the original; toward 0 it collapses."),
        param!("dc_mode", "Color Mode", enum, 0, &["Off", "Generator"], "What colors the pattern. Needs the transform's Direct Color above 0.\nGenerator: Each move has its own color, mixed at Color Speed."),
        param!("dc_scale", "Color Scale", float, 1.0, 0.1, 8.0, "How far apart the colors are."),
        param!("color_speed", "Color Speed", float, 0.5, 0.0, 1.0, "How quickly the colors mix. Low gives long blends, 1 clear patches."),
        param!("space", "Space", enum, 0, &["Euclidean", "Hyperbolic H3"], "3D only.\nEuclidean: The flat picture.\nHyperbolic H3: The discs grow into spheres."),
        param!("symmetry", "Symmetry", enum, 0, &["None", "2-Fold Point", "2-Fold Mirror", "4-Fold"], "Mirrors the pattern.\n2-Fold Point: Adds a copy turned half around.\n2-Fold Mirror: Adds a reflection.\n4-Fold: Adds both."),
    ],
    init_param_count: 0,
    wgsl_init: None,
    wgsl_2d: WGSL_2D,
    wgsl_3d: WGSL_3D,
};

const WGSL_2D: &str = r#"
fn variation_su_mobius(p: vec2<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>, vc: ptr<function, f32>) -> vec2<f32> {

    let group = u32(get_param(xform_id, variation_id, 0u));
    let avoid = get_param(xform_id, variation_id, 1u) > 0.5;
    let theta = get_param(xform_id, variation_id, 2u) * 0.01745329252;
    let eta = get_param(xform_id, variation_id, 3u) * 0.01745329252;
    let delta = get_param(xform_id, variation_id, 4u);
    let dc_mode = u32(get_param(xform_id, variation_id, 5u));
    let dc_scale = get_param(xform_id, variation_id, 6u);
    let color_speed = get_param(xform_id, variation_id, 7u);

    let rc = su_group_range(group);
    let cnt = rc.y;
    let half = cnt / 2u;
    let cj = su_conjugator(theta, eta, delta);
    let cji = su_matinv(cj);

    var k = min(u32(rng_nextf(rng) * f32(cnt)), cnt - 1u);
    if (avoid) {
        let prev = u32(get_state(xform_id, variation_id, 0u));
        if (prev < cnt && k == (prev + half) % cnt) {
            k = (k + 1u) % cnt;
        }
    }
    set_state(xform_id, variation_id, 0u, f32(k));

    if (dc_mode == 1u) {
        var creg = get_state(xform_id, variation_id, 1u);
        creg = mix(creg, fract((f32(k) + 0.5) / f32(cnt) * dc_scale), color_speed);
        set_state(xform_id, variation_id, 1u, creg);
        *vc = creg;
    }

    var out = su_mobius_apply(rc.x + k, p, cj, cji);
    let symm = u32(get_param(xform_id, variation_id, 9u));
    if (symm == 1u) { if (rng_nextf(rng) < 0.5) { out = -out; } }
    else if (symm == 2u) { if (rng_nextf(rng) < 0.5) { out = vec2<f32>(out.x, -out.y); } }
    else if (symm == 3u) {
        let r = min(u32(rng_nextf(rng) * 4.0), 3u);
        if (r == 1u) { out = -out; }
        else if (r == 2u) { out = vec2<f32>(out.x, -out.y); }
        else if (r == 3u) { out = vec2<f32>(-out.x, out.y); }
    }
    return out;
}
"#;

const WGSL_3D: &str = r#"
fn variation_su_mobius(p: vec3<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>, vc: ptr<function, f32>) -> vec3<f32> {

    let group = u32(get_param(xform_id, variation_id, 0u));
    let avoid = get_param(xform_id, variation_id, 1u) > 0.5;
    let theta = get_param(xform_id, variation_id, 2u) * 0.01745329252;
    let eta = get_param(xform_id, variation_id, 3u) * 0.01745329252;
    let delta = get_param(xform_id, variation_id, 4u);
    let dc_mode = u32(get_param(xform_id, variation_id, 5u));
    let dc_scale = get_param(xform_id, variation_id, 6u);
    let color_speed = get_param(xform_id, variation_id, 7u);

    let rc = su_group_range(group);
    let cnt = rc.y;
    let half = cnt / 2u;
    let cj = su_conjugator(theta, eta, delta);
    let cji = su_matinv(cj);

    var k = min(u32(rng_nextf(rng) * f32(cnt)), cnt - 1u);
    if (avoid) {
        let prev = u32(get_state(xform_id, variation_id, 0u));
        if (prev < cnt && k == (prev + half) % cnt) {
            k = (k + 1u) % cnt;
        }
    }
    set_state(xform_id, variation_id, 0u, f32(k));

    if (dc_mode == 1u) {
        var creg = get_state(xform_id, variation_id, 1u);
        creg = mix(creg, fract((f32(k) + 0.5) / f32(cnt) * dc_scale), color_speed);
        set_state(xform_id, variation_id, 1u, creg);
        *vc = creg;
    }

    let gidx = rc.x + k;
    let space = u32(get_param(xform_id, variation_id, 8u));
    var out: vec3<f32>;
    if (space == 1u) {
        out = su_mobius_apply3(gidx, p, cj, cji);
    } else {
        out = vec3<f32>(su_mobius_apply(gidx, p.xy, cj, cji), p.z);
    }
    let symm = u32(get_param(xform_id, variation_id, 9u));
    if (symm == 1u) { if (rng_nextf(rng) < 0.5) { out = vec3<f32>(-out.x, -out.y, out.z); } }
    else if (symm == 2u) { if (rng_nextf(rng) < 0.5) { out = vec3<f32>(out.x, -out.y, out.z); } }
    else if (symm == 3u) {
        let r = min(u32(rng_nextf(rng) * 4.0), 3u);
        if (r == 1u) { out = vec3<f32>(-out.x, -out.y, out.z); }
        else if (r == 2u) { out = vec3<f32>(out.x, -out.y, out.z); }
        else if (r == 3u) { out = vec3<f32>(-out.x, out.y, out.z); }
    }
    return out;
}
"#;
