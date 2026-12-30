//! jubiq (Brad Stefanov)
//!
//! A mix of julian2 (Xyrus02) and Mobiq (zephyrtronium): quaternion
//! Mobius transformation in 4D, then Julia-style angular sampling +
//! radial scaling, plus an extra preserve-z radial inversion term.
//!
//! 24 user params:
//!   - power (int), dist
//!   - a, b, c, d, e, f (julian2-style 2D affine wrapper)
//!   - qat, qax, qay, qaz (Mobiq numerator quaternion A)
//!   - qbt, qbx, qby, qbz (Mobiq numerator quaternion B)
//!   - qct, qcx, qcy, qcz (Mobiq denominator quaternion C)
//!   - qdt, qdx, qdy, qdz (Mobiq denominator quaternion D)
//! + 2 init slots:
//!   - _absN = |power|
//!   - _cN = dist / power · 0.5
//!
//! 26 slots total — was over the old 16-slot ceiling. Port enabled
//! by the packed-variation-params buffer.
//!
//! Body factors cleanly through outer multiplier (cpp's `ni = VVAR /
//! denom` and `r = VVAR · pow(...)` and `r2 = VVAR / ...` all carry
//! the factor through). RNG (1 call/iter for the angular Julia
//! branch).
//!
//! Source: `output/jwildfire-vars/output/jubiq.cpp`.

use crate::variations::{
    definition::{Feature, VariationDef},
    VariationCategory, VariationPhase,
};
use crate::param;

/// Hybrid of julian2 and Mobiq — first applies a quaternion Möbius
/// transform `M(q) = (A·q + B) / (C·q + D)` in 4D (with `q = (FTx, FTy,
/// FTz, 0)`), then a `julian`-style angular pick (one of `|power|` equally-
/// spaced angles, scaled by `dist`) and radial scaling, then wraps the XY
/// output with an affine (`a..f`). In 3D, the Z output adds the quaternion
/// Z component to a preserve-Z radial inversion term derived from `1 /
/// (r3d^1.5)`. Mathematically a chimera; visually a way to combine the
/// quaternion-Möbius distortion of `mobiq` with the radial-symmetry blow-up
/// of `julian2`.
///
/// # Authors
/// - Brad Stefanov
pub static JUBIQ: VariationDef = VariationDef {
    name: "jubiQ",
    aliases: &[],
    display_name: "Jubiq",
    category: VariationCategory::Full3D,
    phase: VariationPhase::Any,
    features: &[Feature::NeedsRng, Feature::AlwaysZ],
    parameters: &[
        param!("power", "Power", int, 1.0, -50.0, 50.0, "How many arms there are. 0 puts everything at the center."),
        param!("dist", "Distance", unlimited_float, 1.0, -10.0, 10.0, "How the distance from the center is stretched. Negative values turn it inside out."),
        param!("a", "A", unlimited_float, 1.0, -10.0, 10.0, "Transforms the result: how much X goes into X."),
        param!("b", "B", unlimited_float, 0.0, -10.0, 10.0, "Transforms the result: how much Y goes into X."),
        param!("c", "C", unlimited_float, 0.0, -10.0, 10.0, "Transforms the result: how much X goes into Y."),
        param!("d", "D", unlimited_float, 1.0, -10.0, 10.0, "Transforms the result: how much Y goes into Y."),
        param!("e", "E", unlimited_float, 0.0, -10.0, 10.0, "Transforms the result: moves it along X."),
        param!("f", "F", unlimited_float, 0.0, -10.0, 10.0, "Transforms the result: moves it along Y."),
        param!("qat", "QA t", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the plain part of A in (A·z + B) / (C·z + D)."),
        param!("qax", "QA x", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the x part of A in (A·z + B) / (C·z + D)."),
        param!("qay", "QA y", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the y part of A in (A·z + B) / (C·z + D)."),
        param!("qaz", "QA z", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the z part of A in (A·z + B) / (C·z + D)."),
        param!("qbt", "QB t", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the plain part of B in (A·z + B) / (C·z + D)."),
        param!("qbx", "QB x", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the X part of B in (A·z + B) / (C·z + D)."),
        param!("qby", "QB y", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the Y part of B in (A·z + B) / (C·z + D)."),
        param!("qbz", "QB z", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the Z part of B in (A·z + B) / (C·z + D)."),
        param!("qct", "QC t", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the plain part of C in (A·z + B) / (C·z + D)."),
        param!("qcx", "QC x", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the X part of C in (A·z + B) / (C·z + D)."),
        param!("qcy", "QC y", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the Y part of C in (A·z + B) / (C·z + D)."),
        param!("qcz", "QC z", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the Z part of C in (A·z + B) / (C·z + D)."),
        param!("qdt", "QD t", unlimited_float, 1.0, -10.0, 10.0, "Reshapes the picture: the plain part of D in (A·z + B) / (C·z + D)."),
        param!("qdx", "QD x", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the X part of D in (A·z + B) / (C·z + D)."),
        param!("qdy", "QD y", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the Y part of D in (A·z + B) / (C·z + D)."),
        param!("qdz", "QD z", unlimited_float, 0.0, -10.0, 10.0, "Reshapes the picture: the Z part of D in (A·z + B) / (C·z + D)."),
    ],
    init_param_count: 2,
    wgsl_init: Some(r#"
fn init_jubiQ(user: array<f32, 24>) -> array<f32, 2> {
    let power = user[0];
    let dist = user[1];
    let safe_power = select(power, 1e-30, abs(power) < 1e-30);
    var out: array<f32, 2>;
    out[0] = abs(power);                  // _absN
    out[1] = dist / safe_power * 0.5;     // _cN
    return out;
}
"#),
    state_count: 0,
    wgsl_state_init: None,
    wgsl_2d: r#"
fn variation_jubiQ(p: vec2<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>) -> vec2<f32> {
    let power = i32(get_param(xform_id, variation_id, 0u));
    if (power == 0) {
        return vec2<f32>(0.0, 0.0);
    }
    let a = get_param(xform_id, variation_id, 2u);
    let b = get_param(xform_id, variation_id, 3u);
    let c = get_param(xform_id, variation_id, 4u);
    let d_p = get_param(xform_id, variation_id, 5u);
    let ep = get_param(xform_id, variation_id, 6u);
    let fp = get_param(xform_id, variation_id, 7u);
    let qat = get_param(xform_id, variation_id, 8u);
    let qax = get_param(xform_id, variation_id, 9u);
    let qay = get_param(xform_id, variation_id, 10u);
    let qaz = get_param(xform_id, variation_id, 11u);
    let qbt = get_param(xform_id, variation_id, 12u);
    let qbx = get_param(xform_id, variation_id, 13u);
    let qby = get_param(xform_id, variation_id, 14u);
    let qbz = get_param(xform_id, variation_id, 15u);
    let qct = get_param(xform_id, variation_id, 16u);
    let qcx = get_param(xform_id, variation_id, 17u);
    let qcy = get_param(xform_id, variation_id, 18u);
    let qcz = get_param(xform_id, variation_id, 19u);
    let qdt = get_param(xform_id, variation_id, 20u);
    let qdx = get_param(xform_id, variation_id, 21u);
    let qdy = get_param(xform_id, variation_id, 22u);
    let qdz = get_param(xform_id, variation_id, 23u);
    let abs_n = get_param(xform_id, variation_id, 24u);
    let cn = get_param(xform_id, variation_id, 25u);
    let two_pi = 6.28318530717959;

    // 2D Mobiq sub: treat z=0 in the quaternion math (z becomes the FTz=0 case).
    let t2 = p.x; let x2 = p.y; let y2 = 0.0;
    let nt = qat * t2 - qax * x2 - qay * y2 + qbt;
    let nx = qat * x2 + qax * t2 - qaz * y2 + qbx;
    let ny = qat * y2 + qay * t2 + qaz * x2 + qby;
    let nz = qaz * t2 + qax * y2 - qay * x2 + qbz;
    let dt = qct * t2 - qcx * x2 - qcy * y2 + qdt;
    let dx = qct * x2 + qcx * t2 - qcz * y2 + qdx;
    let dy = qct * y2 + qcy * t2 + qcz * x2 + qdy;
    let dz = qcz * t2 + qcx * y2 - qcy * x2 + qdz;
    let denom = dt * dt + dx * dx + dy * dy + dz * dz;
    let safe_denom = select(denom, 1e-30, denom < 1e-30);
    let ni = 1.0 / safe_denom;

    let x = a * p.x + b * p.y + (nt * dt + nx * dx + ny * dy + nz * dz) * ni + ep;
    let y = c * p.x + d_p * p.y + (nx * dt - nt * dx - ny * dz + nz * dy) * ni + fp;
    let abs_ni = max(i32(abs_n), 1);
    let pick = i32(rng_nextf(rng) * f32(abs_ni));
    let safe_pow = select(f32(power), 1e-30, abs(f32(power)) < 1e-30);
    let angle = (atan2(y, x) + two_pi * f32(pick)) / safe_pow;
    let r = pow(max(x * x + y * y, 1e-30), cn);
    return vec2<f32>(r * cos(angle), r * sin(angle));
}
"#,
    wgsl_3d: r#"
fn variation_jubiQ(p: vec3<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>) -> vec3<f32> {
    let power = i32(get_param(xform_id, variation_id, 0u));
    if (power == 0) {
        return vec3<f32>(0.0, 0.0, p.z);
    }
    let a = get_param(xform_id, variation_id, 2u);
    let b = get_param(xform_id, variation_id, 3u);
    let c = get_param(xform_id, variation_id, 4u);
    let d_p = get_param(xform_id, variation_id, 5u);
    let ep = get_param(xform_id, variation_id, 6u);
    let fp = get_param(xform_id, variation_id, 7u);
    let qat = get_param(xform_id, variation_id, 8u);
    let qax = get_param(xform_id, variation_id, 9u);
    let qay = get_param(xform_id, variation_id, 10u);
    let qaz = get_param(xform_id, variation_id, 11u);
    let qbt = get_param(xform_id, variation_id, 12u);
    let qbx = get_param(xform_id, variation_id, 13u);
    let qby = get_param(xform_id, variation_id, 14u);
    let qbz = get_param(xform_id, variation_id, 15u);
    let qct = get_param(xform_id, variation_id, 16u);
    let qcx = get_param(xform_id, variation_id, 17u);
    let qcy = get_param(xform_id, variation_id, 18u);
    let qcz = get_param(xform_id, variation_id, 19u);
    let qdt = get_param(xform_id, variation_id, 20u);
    let qdx = get_param(xform_id, variation_id, 21u);
    let qdy = get_param(xform_id, variation_id, 22u);
    let qdz = get_param(xform_id, variation_id, 23u);
    let abs_n = get_param(xform_id, variation_id, 24u);
    let cn = get_param(xform_id, variation_id, 25u);
    let two_pi = 6.28318530717959;

    let t2 = p.x; let x2 = p.y; let y2 = p.z;
    let nt = qat * t2 - qax * x2 - qay * y2 + qbt;
    let nx = qat * x2 + qax * t2 - qaz * y2 + qbx;
    let ny = qat * y2 + qay * t2 + qaz * x2 + qby;
    let nz = qaz * t2 + qax * y2 - qay * x2 + qbz;
    let dt = qct * t2 - qcx * x2 - qcy * y2 + qdt;
    let dx = qct * x2 + qcx * t2 - qcz * y2 + qdx;
    let dy = qct * y2 + qcy * t2 + qcz * x2 + qdy;
    let dz = qcz * t2 + qcx * y2 - qcy * x2 + qdz;
    let denom = dt * dt + dx * dx + dy * dy + dz * dz;
    let safe_denom = select(denom, 1e-30, denom < 1e-30);
    let ni = 1.0 / safe_denom;

    let x = a * p.x + b * p.y + (nt * dt + nx * dx + ny * dy + nz * dz) * ni + ep;
    let y = c * p.x + d_p * p.y + (nx * dt - nt * dx - ny * dz + nz * dy) * ni + fp;
    let abs_ni = max(i32(abs_n), 1);
    let pick = i32(rng_nextf(rng) * f32(abs_ni));
    let safe_pow = select(f32(power), 1e-30, abs(f32(power)) < 1e-30);
    let angle = (atan2(y, x) + two_pi * f32(pick)) / safe_pow;
    let r = pow(max(x * x + y * y, 1e-30), cn);

    // Z output: cpp combines the quaternion z component with a preserve-z
    // radial inversion. The "z = FTz / 2" line and the r2 inversion reduce
    // to: nz_term + (1 / (sqrt(r3d) * r3d)) * (FTz/2). Body factors cleanly.
    let z_half = p.z * 0.5;
    let r2d = p.x * p.x + p.y * p.y;
    let r3d = sqrt(r2d + z_half * z_half);
    let safe_r3d = max(r3d, 1e-30);
    let r2_inv = 1.0 / (sqrt(safe_r3d) * safe_r3d);
    let nz_term = (ny * dt - nt * dy - nz * dx + nx * dz) * ni;

    return vec3<f32>(r * cos(angle), r * sin(angle), nz_term + r2_inv * z_half);
}
"#,
};
