//! **A solid's distance from its nearest pass to a trap**
//! (docs/projects/solid-trap-distance.md). Every solid with an orbit --
//! the Mandelbox, the Mandelbulb, the quaternion Julia, the KIFS and a Rhai
//! solid that keeps `dr` -- can draw its surface from the closest its orbit
//! comes to a shape, through the running derivative, instead of from its
//! last iterate: `min over k of trap(z_k) / dr_k` (Hvidtfeldt's "Geometric
//! Orbit Trapping"). One block of settings for whichever solid renders
//! (`EscapeConfig::solid_distance`, by these definitions' names), in the
//! per-picture uniform's `fdata[46..50]`; the kernels' three marker lines
//! (`//__TRAP_DECL__`, `//__TRAP_PASS__ <point> <dr>`,
//! `//__TRAP_DISTANCE__`) become the running minimum only where the mode is
//! on (`assembler::assemble_ifs_user`), so every solid's WGSL is the text it
//! was with it off.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use crate::params::layout::{ParamLayout, ShowIf};
use crate::params::{ParamDef, Spec};

/// The trap shapes, in the `trap` choice's order.
pub const TRAPS: &[&str] = &["Point", "Sphere shell", "Plane", "Cylinder", "Box", "Torus"];

/// The block's parameters. Sizes and positions are in units of the
/// solid's ball (a shell at half the ball, whatever the solid), as are Max
/// Step, Thickness and Reach.
pub static PARAMS: [ParamDef; 16] = [
    ParamDef::new(
        "mode",
        "Distance",
        "The solid's own estimate, from its last iterate; or the nearest its orbit passes to a trap, through the running derivative (Hvidtfeldt's geometric orbit trapping): another surface, shaped by the trap",
        Spec::choice(0, &["The solid's own", "Nearest pass to a trap"]),
    ),
    ParamDef::new("trap", "Trap", "The shape the orbit's nearest pass is measured to", Spec::choice(1, TRAPS)),
    ParamDef::new("axis", "Axis", "The plane's normal, the cylinder's or the torus's axis", Spec::choice(2, &["X", "Y", "Z"])),
    ParamDef::new("centre_x", "Centre X", "The point's or the box's centre, in units of the ball", Spec::float(0.0, -1.0, 1.0)),
    ParamDef::new("centre_y", "Centre Y", "The point's or the box's centre, in units of the ball", Spec::float(0.0, -1.0, 1.0)),
    ParamDef::new("centre_z", "Centre Z", "The point's or the box's centre, in units of the ball", Spec::float(0.0, -1.0, 1.0)),
    ParamDef::new("radius", "Radius", "The shell's, the cylinder's or the torus's ring, in units of the ball", Spec::float(0.5, 0.0, 2.0)),
    ParamDef::new("offset", "Offset", "Where the plane lies along its axis, in units of the ball", Spec::float(0.0, -1.0, 1.0)),
    ParamDef::new("size_x", "Half Size X", "The box's half sizes, in units of the ball", Spec::float(0.4, 0.0, 2.0)),
    ParamDef::new("size_y", "Half Size Y", "The box's half sizes, in units of the ball", Spec::float(0.4, 0.0, 2.0)),
    ParamDef::new("size_z", "Half Size Z", "The box's half sizes, in units of the ball", Spec::float(0.4, 0.0, 2.0)),
    ParamDef::new("tube", "Tube", "The torus's tube radius, in units of the ball", Spec::float(0.1, 0.0, 1.0)),
    ParamDef::new(
        "factor",
        "Step Factor",
        "The distance's scale: the nearest pass is no bound, so the march steps by less of it. Lower it (about 0.2) for the Mandelbulb or a point trap, or wherever thin parts break up into dust",
        Spec::float(0.35, 0.01, 1.0),
    ),
    ParamDef::new(
        "max_step",
        "Max Step",
        "The most one march step may take, in units of the ball: far from the solid the derivative is small and the reading large",
        Spec::float(0.25, 0.005, 2.0),
    ),
    ParamDef::new("thickness", "Thickness", "Taken off the distance, in units of the ball: thickens fine dust into surface", Spec::float(0.0, 0.0, 0.2)),
    ParamDef::new(
        "reach",
        "Reach",
        "How far from the trap a pass counts in full, in units of the ball; farther passes count for less. Lower shows the trap's own shape (on the Mandelbulb, under about 1, or the solid swells into a smooth ball); higher steps the march more safely, the farther passes acting as the solid's own distance",
        Spec::float(1.0, 0.1, 8.0),
    ),
];

/// Which trap each size belongs to: shown only for it (Point 0, Shell 1,
/// Plane 2, Cylinder 3, Box 4, Torus 5), and nothing but the mode while
/// the solid's own distance is drawn.
pub fn layout() -> Arc<ParamLayout> {
    static L: OnceLock<Arc<ParamLayout>> = OnceLock::new();
    Arc::clone(L.get_or_init(|| {
        let when = |traps: &[f32]| ShowIf(vec![("mode".to_string(), vec![1.0]), ("trap".to_string(), traps.to_vec())]);
        let on = ShowIf(vec![("mode".to_string(), vec![1.0])]);
        let mut show_if = vec![("trap".to_string(), on.clone())];
        for (name, traps) in [
            ("axis", &[2.0, 3.0, 5.0][..]),
            ("centre_x", &[0.0, 4.0]),
            ("centre_y", &[0.0, 4.0]),
            ("centre_z", &[0.0, 4.0]),
            ("radius", &[1.0, 3.0, 5.0]),
            ("offset", &[2.0]),
            ("size_x", &[4.0]),
            ("size_y", &[4.0]),
            ("size_z", &[4.0]),
            ("tube", &[5.0]),
        ] {
            show_if.push((name.to_string(), when(traps)));
        }
        for name in ["factor", "max_step", "thickness", "reach"] {
            show_if.push((name.to_string(), on.clone()));
        }
        Arc::new(ParamLayout { show_if, grids: Vec::new() })
    }))
}

/// A parameter's definition by its name.
pub fn def(name: &str) -> Option<&'static ParamDef> {
    PARAMS.iter().find(|d| d.name == name)
}

/// A parameter's value in `block`: what is stored, or its default.
pub fn value(block: &BTreeMap<String, f32>, name: &str) -> f32 {
    block.get(name).copied().or_else(|| def(name).map(ParamDef::slot_default)).unwrap_or(0.0)
}

/// Whether the block asks for the nearest pass.
pub fn wanted(block: &BTreeMap<String, f32>) -> bool {
    value(block, "mode").round() as i32 == 1
}

/// Whether `def` can draw it: its walk carries the kernel's markers (the
/// built-in solids with an orbit, and a Rhai solid that keeps `dr`); not
/// the flame walks.
pub fn supports(def: &super::ifs::IfsDef) -> bool {
    def.solid && def.wgsl.contains("//__TRAP_PASS__")
}

/// Whether the solid `def` renders by its nearest pass.
pub fn active(escape: &crate::config::escape::EscapeConfig, def: &super::ifs::IfsDef) -> bool {
    wanted(&escape.solid_distance) && supports(def)
}

/// The block into `fdata[46..50]`, its sizes scaled by the solid's ball:
/// `[factor, max step, thickness, trap]`, `[centre, axis]`,
/// `[radius, offset, tube, reach]`, `[half sizes, 0]`.
pub fn pack(block: &BTreeMap<String, f32>, ball: f32, fdata: &mut [[f32; 4]]) {
    let v = |n: &str| {
        let d = def(n).expect("a block parameter");
        let (lo, hi) = d.slot_range();
        let x = value(block, n);
        if x.is_finite() { x.clamp(lo, hi) } else { d.slot_default() }
    };
    let ball = if ball.is_finite() && ball > 0.0 { ball } else { 1.0 };
    fdata[46] = [v("factor"), v("max_step") * ball, v("thickness") * ball, v("trap").round()];
    fdata[47] = [v("centre_x") * ball, v("centre_y") * ball, v("centre_z") * ball, v("axis").round()];
    fdata[48] = [v("radius") * ball, v("offset") * ball, v("tube") * ball, v("reach") * ball];
    fdata[49] = [v("size_x") * ball, v("size_y") * ball, v("size_z") * ball, 0.0];
}

/// The two functions the markers call: a trap's distance from a point of
/// the orbit over the derivative there, and the distance the march takes
/// from the least of them. The trap is measured where the colourings'
/// trap is (`ifs_trap_point`, the iterate through the Orbit
/// transformations), so the two agree.
///
/// An iterate farther from the trap than the REACH reads more than its
/// distance over the derivative: that times how many reaches off it is.
/// The reading is the derivative's linear model of how far the point is
/// from where the orbit would touch the trap, good while the iterate is
/// near it; far off it only undershoots. Past the Mandelbulb's bailout,
/// `|z| / dr` is `2 / log |z|` of Hart's estimate, and with every iterate
/// counted as it is each ray stopped where it entered the ball (measured:
/// the whole disc, for every trap). Leaving the far iterates out instead
/// made the reading jump where one crossed the reach, and the march
/// overstepped (solid-trap-distance.md, section 5): grown, it stays
/// continuous.
pub const TRAP_WGSL: &str = r#"
// The nearest pass to a trap (escape::trap; solid-trap-distance.md): one
// iterate's reading, the trap's unsigned distance over the derivative.
fn ifs_trap_pass(p: vec3<f32>, dr: f32) -> f32 {
    let g = params.fdata[46];
    let a = params.fdata[47];
    let b = params.fdata[48];
    let h = params.fdata[49];
    let kind = u32(g.w);
    let axis = u32(a.w);
    // Along the axis, and the length across it.
    var along = p.z;
    var across = length(p.xy);
    if (axis == 0u) {
        along = p.x;
        across = length(p.yz);
    } else if (axis == 1u) {
        along = p.y;
        across = length(p.zx);
    }
    var d = 0.0;
    switch kind {
        case 0u: { d = length(p - a.xyz); }
        case 1u: { d = abs(length(p) - b.x); }
        case 2u: { d = abs(along - b.y); }
        case 3u: { d = abs(across - b.x); }
        case 4u: {
            let q = abs(p - a.xyz) - h.xyz;
            d = abs(length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0));
        }
        default: { d = abs(length(vec2<f32>(across - b.x, along)) - b.z); }
    }
    // Past the trap's reach, the reading grows by how many reaches off
    // the iterate is (see `TRAP_WGSL`'s note).
    return d / max(abs(dr), 1.0e-30) * max(d / b.w, 1.0);
}

// The distance the march takes from the nearest pass: scaled by the Step
// Factor, the Thickness off, then capped at Max Step -- in that order, so
// the cap bounds a step and never moves the surface (capped after the
// Thickness came off, a Max Step under it read inside everywhere and the
// whole ball was drawn).
fn ifs_trap_distance(near: f32) -> f32 {
    let g = params.fdata[46];
    return min(g.x * near - g.z, g.y);
}

// The Step Factor, which the lighting divides back out (`CLEARANCE`).
fn ifs_trap_factor() -> f32 {
    return max(params.fdata[46].x, 1.0e-6);
}
"#;

/// The lines of the solid's walk that read its distance as a CLEARANCE --
/// the soft shadow's penumbra (`k d / t`) and the occlusion probes'
/// openness (`d / h`), in the lit walk's functions and in its state
/// machine -- and what each becomes with the trap distance on: the Step
/// Factor divided back out, so the lighting reads how near the surface
/// is, where the march reads how far it may safely step. Read scaled, a
/// Factor of 0.37 put every surface 2.7 times nearer than it is to its
/// shadows and probes: faces fell into a penumbra the march sampled only
/// at its steps, in fan-shaped bands. Spliced line for line
/// (`assembler::assemble_ifs_user`), so a solid without the mode is the
/// text it was; a solid marched only to its inside keeps its own (hard)
/// versions of these lines.
pub const CLEARANCE: &[(&str, &str)] = &[
    (
        "let vis = clamp(ifs_distance_at(p + dir * h, h * 0.01) / h, 0.0, 1.0);",
        "let vis = clamp(ifs_distance_at(p + dir * h, h * 0.01) / (ifs_trap_factor() * h), 0.0, 1.0);",
    ),
    ("shade = min(shade, k * d / t);", "shade = min(shade, k * d / (ifs_trap_factor() * t));"),
    ("let vis = clamp(r / h, 0.0, 1.0);", "let vis = clamp(r / (ifs_trap_factor() * h), 0.0, 1.0);"),
    (
        "sh_shade = min(sh_shade, fparam(4u) * sd / sh_t);",
        "sh_shade = min(sh_shade, fparam(4u) * sd / (ifs_trap_factor() * sh_t));",
    ),
];

/// What a trimmed line of the walk becomes with the trap distance on, if
/// it changes (`CLEARANCE`).
pub fn clearance(trimmed: &str) -> Option<&'static str> {
    CLEARANCE.iter().find(|(from, _)| *from == trimmed).map(|(_, to)| *to)
}

/// The WGSL a kernel's trap marker line becomes, with the mode on; `None`
/// for any other line. `//__TRAP_PASS__ <point> <dr>` takes the kernel's
/// own names (the point a 3D expression without spaces, the derivative
/// the rest of the line).
pub fn marker(line: &str) -> Option<String> {
    let t = line.trim();
    if t == "//__TRAP_DECL__" {
        return Some("    var trap_near = 1.0e30;".to_string());
    }
    if t == "//__TRAP_DISTANCE__" {
        return Some("    res.distance = ifs_trap_distance(trap_near);".to_string());
    }
    let rest = t.strip_prefix("//__TRAP_PASS__")?.trim();
    let (point, dr) = rest.split_once(' ')?;
    Some(format!("        trap_near = min(trap_near, ifs_trap_pass(ifs_trap_point({point}), {}));", dr.trim()))
}

/// Whether a line is one of the trap's markers (dropped with the mode
/// off).
pub fn is_marker(line: &str) -> bool {
    line.trim().starts_with("//__TRAP_")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The markers become the running minimum and the distance, with the
    /// kernel's own names; anything else is no marker.
    #[test]
    fn the_markers_become_the_running_minimum() {
        assert_eq!(marker("    //__TRAP_DECL__").as_deref(), Some("    var trap_near = 1.0e30;"));
        assert_eq!(marker("//__TRAP_DISTANCE__").as_deref(), Some("    res.distance = ifs_trap_distance(trap_near);"));
        assert_eq!(
            marker("        //__TRAP_PASS__ z pow(s, f32(k))").as_deref(),
            Some("        trap_near = min(trap_near, ifs_trap_pass(ifs_trap_point(z), pow(s, f32(k))));")
        );
        assert_eq!(marker("//__TRAP_PASS__ z"), None, "a pass needs its derivative");
        assert_eq!(marker("    let r = length(z);"), None);
        assert!(is_marker("  //__TRAP_DECL__") && !is_marker("// trap"));
    }

    /// An empty block is the solid's own distance; the layout names only
    /// the block's parameters; the pack scales the sizes by the ball and
    /// clamps what is out of range.
    #[test]
    fn the_block_packs_in_units_of_the_ball() {
        let mut block = BTreeMap::new();
        assert!(!wanted(&block));
        block.insert("mode".to_string(), 1.0);
        assert!(wanted(&block));
        for (name, _) in &layout().show_if {
            assert!(def(name).is_some(), "the layout names `{name}`, no parameter");
        }
        block.insert("trap".to_string(), 4.0);
        block.insert("centre_y".to_string(), 0.5);
        block.insert("factor".to_string(), 7.0);
        block.insert("thickness".to_string(), f32::NAN);
        let mut fdata = [[0.0f32; 4]; 64];
        pack(&block, 2.0, &mut fdata);
        assert_eq!(fdata[46], [1.0, 0.5, 0.0, 4.0], "factor clamped to 1, Max Step 0.25 of a ball of 2, Thickness its default");
        assert_eq!(fdata[47], [0.0, 1.0, 0.0, 2.0]);
        assert_eq!(fdata[48], [1.0, 0.0, 0.2, 2.0], "the reach, in units of the ball");
        assert_eq!(fdata[49], [0.8, 0.8, 0.8, 0.0]);
    }
}
