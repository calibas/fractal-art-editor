//! `chladni` — Chladni-plate nodal-line attractor (original).
//!
//! Simulates the sand-on-a-vibrating-plate cymatics experiment. The
//! standing-wave field of a square plate with mode numbers (m, n) is
//!
//! ```text
//! f(x, y) = a·sin(π·m·x)·sin(π·n·y) + b·sin(π·n·x)·sin(π·m·y)
//! ```
//!
//! and real Chladni figures form where sand migrates to the nodal
//! lines (`f = 0`). This variation makes the chaos game do the same
//! thing: each call takes `steps` Newton steps toward the zero set,
//!
//! ```text
//! p' = p − f(p)·∇f(p) / |∇f(p)|²
//! ```
//!
//! so the nodal lines become an attractor in the IFS sense — points
//! condense onto the pattern and the flame's transforms scatter them
//! along it. `strength` blends between the raw input (0) and the fully
//! projected point (1) so it composes with other variations; `jitter`
//! adds isotropic noise for a sand-grain look.
//!
//! Direct color (`dc_mode` + the transform's Direct Color slider):
//! *Distance* colors by first-order distance to the nodal set
//! (`|f|/|∇f|`, cell-normalized — pairs well with low `strength`),
//! *Amplitude* colors the cells between nodal lines by the signed
//! field value (adjacent cells of a real plate vibrate in opposite
//! phase — this is that checkerboard), *Mode Mix* colors by which of
//! the two interfering terms dominates locally.
//!
//! The field is periodic (period `2·size` in each axis), so the
//! pattern tiles the whole plane rather than stopping at a plate edge
//! — zooming transforms extend the figure indefinitely.
//!
//! No JWildfire/Apophysis equivalent — original to this project.

use crate::variations::{
    definition::{Feature, VariationDef},
    VariationCategory, VariationPhase,
};
use crate::param;

/// Chladni-plate nodal-line attractor (sand-on-a-vibrating-plate
/// cymatics).
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5
pub static CHLADNI: VariationDef = VariationDef {
    name: "chladni",
    aliases: &[],
    display_name: "Chladni",
    category: VariationCategory::Advanced2D,
    phase: VariationPhase::Normal,
    features: &[Feature::NeedsRng, Feature::WritesColor],
    init_param_count: 0,
    wgsl_init: None,
    state_count: 0,
    wgsl_state_init: None,
    parameters: &[
        param!("m", "Mode M", float, 3.0, 1.0, 20.0, "How many waves go one way. Whole numbers give the classic figures; in between, they flow from one into the next."),
        param!("n", "Mode N", float, 5.0, 1.0, 20.0, "How many waves go the other way. Use a number other than Mode M's."),
        param!("a", "Mix A", float, 1.0, -2.0, 2.0, "How strong the first wave is. With Mix B the same or opposite, you get the classic figures."),
        param!("b", "Mix B", float, 1.0, -2.0, 2.0, "How strong the second wave is. A negative value gives figures along the diagonals."),
        param!("size", "Size", float, 1.0, 0.1, 4.0, "The size of the pattern. The figure stays the same."),
        param!("steps", "Steps", int, 3.0, 1.0, 6.0, "How crisp the lines are. 1 is soft, 3 or more is sharp."),
        param!("strength", "Strength", float, 0.9, 0.0, 1.0, "How firmly points snap to the lines. 0 leaves them alone, 1 is exact; in between mixes well with other variations."),
        param!("jitter", "Jitter", float, 0.01, 0.0, 0.2, "Scatters the points like grains of sand. 0 keeps the lines razor thin."),
        param!("dc_mode", "Color Mode", enum, 0, &["Off", "Distance", "Amplitude", "Mode Mix"], "What colors the figure. Needs the transform's Direct Color above 0.\nDistance: How near a point is to a line. Good at low Strength.\nAmplitude: The cells between the lines, like a checkerboard.\nMode Mix: The balance of the two waves, changing along each line."),
        param!("dc_scale", "Color Scale", float, 1.0, 0.1, 4.0, "How strong the contrast of the colors is."),
    ],
    wgsl_2d: WGSL_2D,
    wgsl_3d: WGSL_3D,
};

// Both bodies share the per-iteration math (the 3D body applies in XY
// and passes z through): `steps` damped-Newton iterations onto the
// zero set of the plate field, a strength blend, optional jitter, then
// the direct-color write. Two guards keep the projection stable:
//   * epsilon in the |∇f|² denominator — at antinodes the gradient
//     vanishes and a raw Newton step would fire the point to infinity;
//   * a step-length clamp (half a pattern cell) — points near critical
//     lines take several short steps instead of one wild one.

const WGSL_2D: &str = r#"
// Plate field at q: vec3(f, ∂f/∂x, ∂f/∂y).
fn chladni_field(q: vec2<f32>, m: f32, n: f32, a: f32, b: f32, size: f32) -> vec3<f32> {
    let pi = 3.14159265359;
    let sx = q / size * pi;
    let smx = sin(m * sx.x); let cmx = cos(m * sx.x);
    let snx = sin(n * sx.x); let cnx = cos(n * sx.x);
    let smy = sin(m * sx.y); let cmy = cos(m * sx.y);
    let sny = sin(n * sx.y); let cny = cos(n * sx.y);
    let k = pi / size;
    return vec3<f32>(
        a * smx * sny + b * snx * smy,
        k * (a * m * cmx * sny + b * n * cnx * smy),
        k * (a * n * smx * cny + b * m * snx * cmy),
    );
}

fn variation_chladni(p: vec2<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>, vc: ptr<function, f32>) -> vec2<f32> {
    let m = get_param(xform_id, variation_id, 0u);
    let n = get_param(xform_id, variation_id, 1u);
    let a = get_param(xform_id, variation_id, 2u);
    let b = get_param(xform_id, variation_id, 3u);
    let size = max(get_param(xform_id, variation_id, 4u), 1e-6);
    let steps = i32(get_param(xform_id, variation_id, 5u));
    let strength = get_param(xform_id, variation_id, 6u);
    let jitter = get_param(xform_id, variation_id, 7u);
    let dc_mode = u32(get_param(xform_id, variation_id, 8u));
    let dc_scale = get_param(xform_id, variation_id, 9u);

    // Longest nodal-cell dimension — used to clamp Newton steps and to
    // normalize the Distance color mode.
    let cell = size / max(min(m, n), 1e-3);
    let max_step = 0.5 * cell;

    var q = p;
    for (var i = 0; i < steps; i = i + 1) {
        let fd = chladni_field(q, m, n, a, b, size);
        let g = fd.yz;
        var step = fd.x * g / (dot(g, g) + 1e-6);
        let sl = length(step);
        if (sl > max_step) {
            step = step * (max_step / sl);
        }
        q = q - step;
    }

    // Direct color — evaluated at the incoming point, so it reflects
    // where the point was relative to the figure, not the (near-zero)
    // residual after projection.
    if (dc_mode != 0u) {
        let fd = chladni_field(p, m, n, a, b, size);
        if (dc_mode == 1u) {
            let dist = abs(fd.x) / (length(fd.yz) + 1e-6);
            *vc = exp(-6.0 * dc_scale * dist / cell);
        } else if (dc_mode == 2u) {
            let f_norm = abs(a) + abs(b) + 1e-6;
            *vc = 0.5 + 0.5 * tanh(2.0 * dc_scale * fd.x / f_norm);
        } else {
            // Signed difference of the two terms: on the nodal set the
            // terms cancel (t1 = -t2), so their DIFFERENCE equals 2*t1
            // and varies along the figure — a ratio would be a
            // constant 0.5 everywhere on the attractor.
            let pi = 3.14159265359;
            let sx = p / size * pi;
            let t1 = a * sin(m * sx.x) * sin(n * sx.y);
            let t2 = b * sin(n * sx.x) * sin(m * sx.y);
            let f_norm = abs(a) + abs(b) + 1e-6;
            *vc = 0.5 + 0.5 * tanh(2.0 * dc_scale * (t1 - t2) / f_norm);
        }
    }

    var out = mix(p, q, strength);
    if (jitter > 0.0) {
        out = out + vec2<f32>(rng_nextf(rng) - 0.5, rng_nextf(rng) - 0.5) * (2.0 * jitter);
    }
    return out;
}
"#;

const WGSL_3D: &str = r#"
// Plate field at q: vec3(f, ∂f/∂x, ∂f/∂y).
fn chladni_field(q: vec2<f32>, m: f32, n: f32, a: f32, b: f32, size: f32) -> vec3<f32> {
    let pi = 3.14159265359;
    let sx = q / size * pi;
    let smx = sin(m * sx.x); let cmx = cos(m * sx.x);
    let snx = sin(n * sx.x); let cnx = cos(n * sx.x);
    let smy = sin(m * sx.y); let cmy = cos(m * sx.y);
    let sny = sin(n * sx.y); let cny = cos(n * sx.y);
    let k = pi / size;
    return vec3<f32>(
        a * smx * sny + b * snx * smy,
        k * (a * m * cmx * sny + b * n * cnx * smy),
        k * (a * n * smx * cny + b * m * snx * cmy),
    );
}

fn variation_chladni(p: vec3<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>, vc: ptr<function, f32>) -> vec3<f32> {
    let m = get_param(xform_id, variation_id, 0u);
    let n = get_param(xform_id, variation_id, 1u);
    let a = get_param(xform_id, variation_id, 2u);
    let b = get_param(xform_id, variation_id, 3u);
    let size = max(get_param(xform_id, variation_id, 4u), 1e-6);
    let steps = i32(get_param(xform_id, variation_id, 5u));
    let strength = get_param(xform_id, variation_id, 6u);
    let jitter = get_param(xform_id, variation_id, 7u);
    let dc_mode = u32(get_param(xform_id, variation_id, 8u));
    let dc_scale = get_param(xform_id, variation_id, 9u);

    let cell = size / max(min(m, n), 1e-3);
    let max_step = 0.5 * cell;

    var q = p.xy;
    for (var i = 0; i < steps; i = i + 1) {
        let fd = chladni_field(q, m, n, a, b, size);
        let g = fd.yz;
        var step = fd.x * g / (dot(g, g) + 1e-6);
        let sl = length(step);
        if (sl > max_step) {
            step = step * (max_step / sl);
        }
        q = q - step;
    }

    if (dc_mode != 0u) {
        let fd = chladni_field(p.xy, m, n, a, b, size);
        if (dc_mode == 1u) {
            let dist = abs(fd.x) / (length(fd.yz) + 1e-6);
            *vc = exp(-6.0 * dc_scale * dist / cell);
        } else if (dc_mode == 2u) {
            let f_norm = abs(a) + abs(b) + 1e-6;
            *vc = 0.5 + 0.5 * tanh(2.0 * dc_scale * fd.x / f_norm);
        } else {
            // Signed difference of the two terms: on the nodal set the
            // terms cancel (t1 = -t2), so their DIFFERENCE equals 2*t1
            // and varies along the figure — a ratio would be a
            // constant 0.5 everywhere on the attractor.
            let pi = 3.14159265359;
            let sx = p.xy / size * pi;
            let t1 = a * sin(m * sx.x) * sin(n * sx.y);
            let t2 = b * sin(n * sx.x) * sin(m * sx.y);
            let f_norm = abs(a) + abs(b) + 1e-6;
            *vc = 0.5 + 0.5 * tanh(2.0 * dc_scale * (t1 - t2) / f_norm);
        }
    }

    var out = mix(p.xy, q, strength);
    if (jitter > 0.0) {
        out = out + vec2<f32>(rng_nextf(rng) - 0.5, rng_nextf(rng) - 0.5) * (2.0 * jitter);
    }
    return vec3<f32>(out, p.z);
}
"#;
