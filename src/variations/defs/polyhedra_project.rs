//! Polyhedron projection + solid-occluder variations (original).
//!
//! The `bubble` + `sphere_volume` pairing generalized to polyhedra:
//! project a fractal onto the SURFACE of a chosen solid with
//! [`POLYHEDRON`], and seal its interior for solid-rendering occlusion
//! with [`POLYHEDRON_VOLUME`] — same shape / size / center / rotation
//! params on both, so they pair exactly like bubble + sphere_volume.
//!
//! **Surface** (`polyhedron`): applies bubble's exact inverse-
//! stereographic sphere map (the whole plane onto the unit sphere),
//! then radially reprojects each sphere point onto the solid's surface
//! via its radial support function `r(dir) = min_i d_i/(n_i·dir)` —
//! the fractal is painted onto the polyhedron exactly as bubble paints
//! it onto a sphere. `spherify` blends the radial back toward the
//! sphere (1 = plain bubble), morphing solid ↔ sphere continuously.
//! Use as a final transform for the classic "fractal on a solid" look.
//!
//! **Volume** (`polyhedron_volume`): identical mechanics to
//! `sphere_volume` — a pure side-effect geometry emitter
//! (`VolumeSideEmit`): seals the depth buffer and shadow maps,
//! contributes nothing to the variation sum or image colors. The shell
//! conforms to the surface (radial fraction of the local surface
//! distance), so `thickness < 1` is a skin of even depth over every
//! face. Direction-uniform sampling slightly under-weights corners
//! relative to true volume-uniform — irrelevant for sealing geometry.
//!
//! Shapes: the five Platonic solids, the star tetrahedron (stella
//! octangula — union of two point-reflected tetrahedra), and three
//! bonus Archimedean/Catalan solids with clean face closed forms
//! (cuboctahedron, rhombic dodecahedron, truncated octahedron). All
//! normalized to circumradius 1 so `size` means the same thing bubble's
//! unit sphere does. Geometry lives in `shaders/core/polyhedra.wgsl`,
//! included once when either variation is active (they share it
//! without symbol collisions).
//!
//! No JWildfire/Apophysis counterpart — original to this project.

use crate::variations::{
    definition::{Feature, VariationDef},
    VariationCategory, VariationPhase,
};
use crate::param;

const SHAPES: &[&str] = &[
    "Tetrahedron",
    "Cube",
    "Octahedron",
    "Dodecahedron",
    "Icosahedron",
    "Star Tetrahedron",
    "Cuboctahedron",
    "Rhombic Dodecahedron",
    "Truncated Octahedron",
];

/// Polyhedron surface projection (the bubble sphere map generalized to
/// regular polyhedra).
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5
pub static POLYHEDRON: VariationDef = VariationDef {
    name: "polyhedron",
    aliases: &[],
    display_name: "Polyhedron",
    category: VariationCategory::Advanced2D,
    phase: VariationPhase::Any,
    features: &[Feature::AlwaysZ],
    init_param_count: 0,
    wgsl_init: None,
    state_count: 0,
    wgsl_state_init: None,
    parameters: &[
        param!("shape", "Shape", enum, 3, SHAPES, "Which solid to use."),
        param!("size", "Size", unlimited_float, 1.0, 0.0, 10.0, "The size of the solid. Give a paired Polyhedron Volume the same size to fill it exactly."),
        param!("spherify", "Spherify", float, 0.0, 0.0, 1.0, "How round the solid is. 0 leaves its flat faces, 1 makes a ball. Animate it to melt one into the other."),
        param!("cx", "Center X", unlimited_float, 0.0, -5.0, 5.0, "Moves the solid along X."),
        param!("cy", "Center Y", unlimited_float, 0.0, -5.0, 5.0, "Moves the solid along Y."),
        param!("cz", "Center Z", unlimited_float, 0.0, -5.0, 5.0, "Moves the solid along Z."),
        param!("rx", "Rotate X", angle, 0.0, "Turns the solid around the X axis."),
        param!("ry", "Rotate Y", angle, 0.0, "Turns the solid around the Y axis."),
        param!("rz", "Rotate Z", angle, 0.0, "Turns the solid around the Z axis."),
        param!("bevel", "Bevel", float, 0.0, 0.0, 1.0, "Rounds the edges. 0 is razor sharp, 1 very soft."),
        param!("stellation", "Stellation", float, 0.0, 0.0, 1.0, "Grows spikes from the faces, turning a dodecahedron into a star. Not much use on the cube."),
    ],
    // 2D: bubble's disc squeeze, warped by the solid's z = 0
    // cross-section — the plane maps into a polygon-shaped disc.
    wgsl_2d: r#"
fn variation_polyhedron(p: vec2<f32>, xform_id: u32, variation_id: u32) -> vec2<f32> {
    let shape = u32(get_param(xform_id, variation_id, 0u));
    let size = get_param(xform_id, variation_id, 1u);
    let spherify = get_param(xform_id, variation_id, 2u);
    let cx = get_param(xform_id, variation_id, 3u);
    let cy = get_param(xform_id, variation_id, 4u);
    let rx = get_param(xform_id, variation_id, 6u);
    let ry = get_param(xform_id, variation_id, 7u);
    let rz = get_param(xform_id, variation_id, 8u);
    let bevel = get_param(xform_id, variation_id, 9u);
    let stellation = get_param(xform_id, variation_id, 10u);

    let r2 = dot(p, p);
    let rr = r2 / 4.0 + 1.0;
    let s2 = p / rr;
    let len = max(length(s2), 1e-9);
    let dl = polyhedra_inverse_rotate(vec3<f32>(s2 / len, 0.0), rx, ry, rz);
    var rad = polyhedra_radial(dl, shape, bevel, stellation);
    rad = mix(rad, 1.0, spherify);
    return vec2<f32>(cx, cy) + s2 * (rad * size);
}
"#,
    wgsl_3d: r#"
fn variation_polyhedron(p: vec3<f32>, xform_id: u32, variation_id: u32) -> vec3<f32> {
    let shape = u32(get_param(xform_id, variation_id, 0u));
    let size = get_param(xform_id, variation_id, 1u);
    let spherify = get_param(xform_id, variation_id, 2u);
    let cx = get_param(xform_id, variation_id, 3u);
    let cy = get_param(xform_id, variation_id, 4u);
    let cz = get_param(xform_id, variation_id, 5u);
    let rx = get_param(xform_id, variation_id, 6u);
    let ry = get_param(xform_id, variation_id, 7u);
    let rz = get_param(xform_id, variation_id, 8u);
    let bevel = get_param(xform_id, variation_id, 9u);
    let stellation = get_param(xform_id, variation_id, 10u);

    // Bubble's exact sphere map (Apophysis): the output is exactly the
    // unit sphere, so it doubles as the projection direction.
    let r2 = dot(p.xy, p.xy);
    let rr = r2 / 4.0 + 1.0;
    let s = vec3<f32>(p.x / rr, p.y / rr, 2.0 / rr - 1.0);

    let dl = polyhedra_inverse_rotate(s, rx, ry, rz);
    var rad = polyhedra_radial(dl, shape, bevel, stellation);
    rad = mix(rad, 1.0, spherify);
    return vec3<f32>(cx, cy, cz) + s * (rad * size);
}
"#,
};

/// Polyhedron solid-occluder: a depth-only side-emit companion to
/// polyhedron.
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5
pub static POLYHEDRON_VOLUME: VariationDef = VariationDef {
    name: "polyhedron_volume",
    aliases: &[],
    display_name: "Polyhedron Volume (Solid)",
    category: VariationCategory::Full3D,
    phase: VariationPhase::Normal,
    features: &[Feature::NeedsRng, Feature::AlwaysZ, Feature::VolumeSideEmit],
    init_param_count: 0,
    wgsl_init: None,
    state_count: 0,
    wgsl_state_init: None,
    parameters: &[
        param!("shape", "Shape", enum, 3, SHAPES, "Which solid to fill. Match the paired solid's."),
        param!("size", "Size", unlimited_float, 1.0, 0.0, 10.0, "The size of the solid. Match the paired solid's."),
        param!("thickness", "Thickness", float, 1.0, 0.0, 1.0, "How deep the solid is filled. 1 fills it; small values leave an even skin."),
        param!("cx", "Center X", unlimited_float, 0.0, -5.0, 5.0, "Moves the solid along X. Match the paired solid's."),
        param!("cy", "Center Y", unlimited_float, 0.0, -5.0, 5.0, "Moves the solid along Y. Match the paired solid's."),
        param!("cz", "Center Z", unlimited_float, 0.0, -5.0, 5.0, "Moves the solid along Z. Match the paired solid's."),
        param!("rx", "Rotate X", angle, 0.0, "Turns the solid around the X axis. Match the paired solid's."),
        param!("ry", "Rotate Y", angle, 0.0, "Turns the solid around the Y axis. Match the paired solid's."),
        param!("rz", "Rotate Z", angle, 0.0, "Turns the solid around the Z axis. Match the paired solid's."),
        param!("bevel", "Bevel", float, 0.0, 0.0, 1.0, "Rounds the edges. Match the paired solid's Bevel."),
        param!("stellation", "Stellation", float, 0.0, 0.0, 1.0, "Grows spikes from the faces. Match the paired solid's Stellation."),
    ],
    // 2D: no volume exists — same no-op as sphere_volume.
    wgsl_2d: r#"
fn variation_polyhedron_volume(p: vec2<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>) -> vec2<f32> {
    return vec2<f32>(0.0);
}
"#,
    wgsl_3d: r#"
fn variation_polyhedron_volume(p: vec3<f32>, xform_id: u32, variation_id: u32, rng: ptr<function, RngState>) -> vec3<f32> {
    let shape = u32(get_param(xform_id, variation_id, 0u));
    let size = get_param(xform_id, variation_id, 1u);
    let thickness = clamp(get_param(xform_id, variation_id, 2u), 0.0, 1.0);
    let cx = get_param(xform_id, variation_id, 3u);
    let cy = get_param(xform_id, variation_id, 4u);
    let cz = get_param(xform_id, variation_id, 5u);
    let rx = get_param(xform_id, variation_id, 6u);
    let ry = get_param(xform_id, variation_id, 7u);
    let rz = get_param(xform_id, variation_id, 8u);
    let bevel = get_param(xform_id, variation_id, 9u);
    let stellation = get_param(xform_id, variation_id, 10u);

    // Uniform direction on the sphere.
    let z = rng_nextf(rng) * 2.0 - 1.0;
    let phi = rng_nextf(rng) * 6.28318530718;
    let rxy = sqrt(max(1.0 - z * z, 0.0));
    let dir = vec3<f32>(rxy * cos(phi), rxy * sin(phi), z);

    // Local surface distance along this direction, then a
    // surface-conformal shell position (cube-root radial like
    // sphere_volume keeps thick shells depth-uniform).
    let dl = polyhedra_inverse_rotate(dir, rx, ry, rz);
    let rmax = polyhedra_radial(dl, shape, bevel, stellation) * size;
    let ri = 1.0 - thickness;
    let ri3 = ri * ri * ri;
    let r = rmax * pow(mix(ri3, 1.0, rng_nextf(rng)), 0.33333333);

    volume_side_point = vec3<f32>(cx, cy, cz) + dir * r;
    volume_side_flag = true;
    // Pure side effect: contribute NOTHING to the variation sum.
    return vec3<f32>(0.0);
}
"#,
};
