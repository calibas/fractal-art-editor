//! Colouring definitions — field state to `(rgb, coverage)`.
//!
//! One `static SimColoringDef` per colouring, mirroring
//! `src/escape/colorings.rs`. Registered in `super::COLORINGS`
//! (append-only). Phase 1 ships `channel` alone; `two_channel`, `age`
//! and `hillshade` follow in phase 2.
//!
//! The template provides:
//!
//! * `cparam(i)` — this colouring's `i`th parameter, declaration order.
//! * `sim_palette(t)` — the shared palette LUT at `t` in [0, 1], bound
//!   exactly as escape binds it.
//! * `x: SimSample` — everything a colouring may read at the sample
//!   point: `x.s` the state; `x.gx`/`x.gy` the gradient of every
//!   channel (`NeedsGradient`); `x.dist` the signed distance to the
//!   matte's edge in cells (`NeedsDistance`); `x.tensor` the structure
//!   tensor of `.x` (`NeedsStructure`). Each is zero unless declared,
//!   and the template skips the reads it would have cost. The resolve
//!   builds one per cell and INTERPOLATES it, so under a magnifying
//!   filter a colouring sees smoothly varying derived quantities
//!   without ever reading a neighbour itself.
//! * `sim_grad_of(x, c)` — the gradient of channel `c` as a vec2.
//!
//! **The output convention is the flame accumulator's**, which is what
//! lets the whole tonemap → effects → readback tail work unchanged:
//! The matte (`SimMatte`, applied in the colour template rather than
//! here) multiplies into whatever coverage a colouring returns, so a
//! colouring never has to think about which cells are background: it
//! answers "what colour is this cell", and the matte answers "is this
//! cell drawn at all".
//!
//! `rgb` is colour and `a` is coverage, 1.0 for a cell that is part of
//! the picture. Because the tonemap reads alpha as a hit count, the
//! mode enters with Linear tonemapping — a flame's Log-calibrated
//! exposure would render a unit-range field black.

use super::{ColoringFeature, SimColoringDef};
use crate::params::{ParamDef, Spec};

/// Map one channel through the palette.
///
/// The workhorse: every model has at least one channel whose value is
/// the picture. Scale and offset place the interesting part of the
/// range across the palette, because a field that lives in [0, 0.4]
/// otherwise uses less than half of it.
pub static CHANNEL: SimColoringDef = SimColoringDef {
    name: "channel",
    display_name: "Channel",
    description: "One state channel through the palette, with scale and offset.",
    features: &[],
    parameters: &[
        ParamDef::new(
            "channel",
            "Channel",
            "Which of the simulation's values is colored.",
            Spec::choice(1, &["A / x", "B / y", "Age / z", "Spare / w"]),
        ),
        ParamDef::new(
            "scale",
            "Scale",
            "How fast the palette moves with the value. Raise it when the picture uses only a few colors.",
            Spec::float(3.0, -20.0, 20.0),
        ),
        ParamDef::new(
            "offset",
            "Offset",
            "Moves the colors along the palette.",
            Spec::float(0.0, -1.0, 1.0),
        ),
        ParamDef::new(
            "wrap",
            "Wrap",
            "What happens past the ends of the palette. Clamp keeps the last color; Wrap starts over, which suits states that repeat.",
            Spec::choice(0, &["Clamp", "Wrap"]),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    // Channel select without dynamic indexing: a vec4 cannot be
    // indexed by a runtime value in WGSL, and unrolling it is free.
    let which = i32(round(clamp(cparam(0u), 0.0, 3.0)));
    var v = x.s.x;
    if (which == 1) { v = x.s.y; }
    else if (which == 2) { v = x.s.z; }
    else if (which == 3) { v = x.s.w; }

    var t = v * cparam(1u) + cparam(2u);
    if (cparam(3u) >= 0.5) {
        t = fract(t);
    } else {
        t = clamp(t, 0.0, 1.0);
    }
    // Coverage is 1.0: every cell is part of the picture. Models with a
    // notion of empty (growth, percolation) get the `occupancy`
    // colouring in a later phase rather than overloading this one.
    return vec4<f32>(sim_palette(t), 1.0);
}
"#,
};


/// Two channels at once: one through the palette, the other as
/// brightness.
///
/// The reaction-diffusion set is the reason it exists. Those models
/// carry two concentrations, and showing one throws away half of what
/// the simulation computed -- a Brusselator's spots and the inhibitor
/// field that spaces them are different pictures.
pub static TWO_CHANNEL: SimColoringDef = SimColoringDef {
    name: "two_channel",
    display_name: "Two Channel",
    description: "First channel picks the palette color, second scales its brightness.",
    features: &[],
    parameters: &[
        ParamDef::new(
            "hue_channel",
            "Color from",
            "Which value sets the color.",
            Spec::choice(1, &["A / x", "B / y", "Age / z", "Spare / w"]),
        ),
        ParamDef::new(
            "hue_scale",
            "Color scale",
            "How fast the palette moves with that value.",
            Spec::float(3.0, -20.0, 20.0),
        ),
        ParamDef::new(
            "value_channel",
            "Brightness from",
            "Which value sets the brightness.",
            Spec::choice(0, &["A / x", "B / y", "Age / z", "Spare / w"]),
        ),
        ParamDef::new(
            "value_scale",
            "Brightness scale",
            "How strongly that value changes the brightness. Negative inverts it.",
            Spec::float(1.0, -8.0, 8.0),
        ),
        ParamDef::new(
            "value_offset",
            "Brightness offset",
            "Makes everything brighter. Raise it to keep the dark parts visible.",
            Spec::float(0.0, -1.0, 2.0),
        ),
    ],
    wgsl: r#"
fn tc_pick(s: vec4<f32>, which: f32) -> f32 {
    // No dynamic vector indexing in WGSL; unrolling is free.
    let i = i32(round(clamp(which, 0.0, 3.0)));
    var v = s.x;
    if (i == 1) { v = s.y; }
    else if (i == 2) { v = s.z; }
    else if (i == 3) { v = s.w; }
    return v;
}

fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let t = clamp(tc_pick(x.s, cparam(0u)) * cparam(1u), 0.0, 1.0);
    let b = clamp(tc_pick(x.s, cparam(2u)) * cparam(3u) + cparam(4u), 0.0, 1.0);
    return vec4<f32>(sim_palette(t) * b, 1.0);
}
"#,
};


/// Time since a cell last changed, through the palette.
///
/// The colouring the automata and growth models want: a cyclic CA's
/// spiral arms, a growth front's rings and an Ising domain's coarsening
/// are all a story about WHEN, and `channel` on the state itself shows
/// only the final frame of it.
///
/// Reads `.z`, which every model writes as the step at which the cell
/// last changed appreciably. Held rather than counted, so it is a
/// timestamp and this colouring is the thing that turns it into an age.
pub static AGE: SimColoringDef = SimColoringDef {
    name: "age",
    display_name: "Age",
    description: "How long since each cell last changed. Growth rings, spiral arms and \
                  coarsening fronts.",
    features: &[],
    parameters: &[
        ParamDef::new(
            "window",
            "Window (steps)",
            "How many steps back the palette reaches.",
            Spec::float(64.0, 1.0, 10000.0),
        ),
        ParamDef::new(
            "invert",
            "Direction",
            "Which end of the palette the latest changes take.",
            Spec::choice(0, &["Recent first", "Oldest first"]),
        ),
        ParamDef::new(
            "wrap",
            "Wrap",
            "What happens past the end of the palette. Clamp fades once; Wrap repeats it, which draws growth rings.",
            Spec::choice(0, &["Clamp", "Wrap"]),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let window = max(cparam(0u), 1.0);
    // Age relative to NOW, so the picture reads the same at step 500
    // and step 50,000 rather than saturating as the run goes on.
    let elapsed = max(f32(sim_step_index()) - x.s.z, 0.0);
    var t = elapsed / window;
    if (cparam(2u) >= 0.5) {
        t = fract(t);
    } else {
        t = clamp(t, 0.0, 1.0);
    }
    if (cparam(1u) >= 0.5) {
        t = 1.0 - t;
    }
    return vec4<f32>(sim_palette(t), 1.0);
}
"#,
};


/// Categorical colour from a cluster label.
///
/// Percolation's labels are CELL INDICES, so they correlate with
/// position: colouring them directly through `channel` draws horizontal
/// stripes, because a label is roughly its row number times the width.
/// Hashing decorrelates them, which is what makes neighbouring clusters
/// legible as different things.
pub static LABEL: SimColoringDef = SimColoringDef {
    name: "label",
    display_name: "Label",
    description: "Hashes a cluster label to a palette position, so adjacent clusters get \
                  unrelated colors instead of a positional gradient.",
    features: &[],
    parameters: &[
        ParamDef::new(
            "channel",
            "Label from",
            "Which value holds the label.",
            Spec::choice(0, &["A / x", "B / y", "Age / z", "Spare / w"]),
        ),
        ParamDef::new(
            "mask_channel",
            "Masked by",
            "Hides cells whose chosen channel is below 0.5: closed sites, or the empty space around a growing shape.",
            Spec::choice(1, &["None", "B / y", "Age / z", "Spare / w"]),
        ),
    ],
    wgsl: r#"
fn lab_pick(s: vec4<f32>, which: f32) -> f32 {
    let i = i32(round(clamp(which, 0.0, 3.0)));
    var v = s.x;
    if (i == 1) { v = s.y; }
    else if (i == 2) { v = s.z; }
    else if (i == 3) { v = s.w; }
    return v;
}

fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let m = i32(round(clamp(cparam(1u), 0.0, 3.0)));
    if (m != 0 && lab_pick(x.s, cparam(1u)) < 0.5) {
        // Zero coverage: the shared tonemap composites the configured
        // background, exactly as for an empty region of a flame.
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    // The same PCG the rest of the engine uses, so a label maps to a
    // stable colour across runs and grid sizes.
    let h = sim_pcg(u32(max(lab_pick(x.s, cparam(0u)), 0.0)));
    let t = f32(h >> 8u) * (1.0 / 16777216.0);
    return vec4<f32>(sim_palette(t), 1.0);
}
"#,
};


/// Which scale fired, as hue, with the field as brightness: the look
/// later McCabe implementations gave the rule.
///
/// The step writes the firing scale's index into `.y`; this spreads
/// the indices across the palette and darkens by `.x`, so the nested
/// scales read as nested colours.
pub static SCALE_MIX: SimColoringDef = SimColoringDef {
    name: "scale_mix",
    display_name: "Scale Mix",
    description: "Hue from which scale is driving each cell, brightness from the field: \
                  the multi-scale look, where each nesting level has its own color.",
    features: &[],
    parameters: &[
        ParamDef::new(
            "scales",
            "Scales across palette",
            "How many scales the palette covers. Match the number in the model.",
            Spec::float(6.0, 1.0, 8.0),
        ),
        ParamDef::new(
            "value_scale",
            "Brightness range",
            "How much the field darkens the color. 0 shows the scale alone.",
            Spec::float(0.5, 0.0, 1.0),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let n = max(cparam(0u), 1.0);
    // Scale index to palette position, centred in its band.
    let t = clamp((x.s.y + 0.5) / n, 0.0, 1.0);
    // The field runs roughly [-1, 1]; darken toward the low end.
    let v = clamp(x.s.x * 0.5 + 0.5, 0.0, 1.0);
    let b = mix(1.0, v, cparam(1u));
    return vec4<f32>(sim_palette(t) * b, 1.0);
}
"#,
};


/// Where the agents ARE, rather than where they have been.
///
/// An agent model's step writes the deposit it just collected into
/// `.w`; this draws that. It is a grainier, more immediate picture
/// than the trail -- individual filaments of moving agents rather
/// than the smoothed network they maintain.
pub static OCCUPANCY: SimColoringDef = SimColoringDef {
    name: "occupancy",
    display_name: "Occupancy",
    description: "Agent density this step: the moving population itself, grainier and more \
                  immediate than the trail it leaves behind.",
    features: &[],
    parameters: &[
        ParamDef::new(
            "scale",
            "Scale",
            "How fast the palette moves with the density.",
            Spec::float(0.2, 0.001, 2.0),
        ),
        ParamDef::new(
            "soften",
            "Soften",
            "Tones down the brightest cells so the rest stay visible. 0 leaves them alone.",
            Spec::float(1.0, 0.0, 1.0),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let v = max(x.s.w, 0.0) * cparam(0u);
    // A soft knee rather than a clamp: agent counts are spiky, and
    // 1 - exp(-v) keeps a cell with one agent visible next to a cell
    // with ten.
    let t = mix(clamp(v, 0.0, 1.0), 1.0 - exp(-v), cparam(1u));
    return vec4<f32>(sim_palette(t), 1.0);
}
"#,
};


/// The gradient of one channel as a flow picture: direction through
/// the palette, magnitude as brightness.
///
/// The classic vector-field image, and it works on every model
/// because every field has a slope. On a reaction–diffusion pattern it
/// draws the fronts; on the fingering model, the gradient of the
/// pressure (`.y`) points along the flow -- the true velocity also
/// scales with the mobility, so this is its direction exactly and its
/// speed up to a per-cell factor.
///
/// Direction is `ff_atan2` of the gradient -- Metal's `atan2` is wrong
/// at zero pairs, and a flat cell is exactly that -- mapped so that a
/// full turn is the palette once. Brightness is the magnitude scaled
/// and clamped, so flat cells are dark whatever hue the noise in their
/// direction would have given them.
pub static GRADIENT: SimColoringDef = SimColoringDef {
    name: "gradient",
    display_name: "Gradient",
    description: "The slope of a channel as a flow picture: which way it rises, through the \
                  palette, and how steeply, as brightness. Fronts, edges and flow lines.",
    features: &[ColoringFeature::NeedsGradient],
    parameters: &[
        ParamDef::new(
            "channel",
            "Channel",
            "Which value's slope is drawn. For fingering, y points along the flow.",
            Spec::choice(0, &["A / x", "B / y", "Age / z", "Spare / w"]),
        ),
        ParamDef::new(
            "scale",
            "Scale",
            "How bright the slopes are.",
            Spec::float(4.0, 0.1, 100.0),
        ),
        ParamDef::new(
            "rotate",
            "Rotate",
            "Turns the colors around the circle of directions.",
            Spec::float(0.0, 0.0, 1.0),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let c = i32(round(clamp(cparam(0u), 0.0, 3.0)));
    let g = sim_grad_of(x, c);
    let mag = clamp(length(g) * cparam(1u), 0.0, 1.0);
    // A full turn is the palette once; ff_atan2 is IEEE-exact at the
    // zero pair a flat cell hands it.
    let t = fract(ff_atan2(g.y, g.x) / 6.283185307 + 0.5 + cparam(2u));
    return vec4<f32>(sim_palette(t) * mag, 1.0);
}
"#,
};

/// The structure tensor of channel `.x`: the local texture's
/// orientation and how strongly it is oriented.
///
/// The gradient's outer product, smoothed over a 3x3 window, is a 2x2
/// symmetric matrix whose eigenvectors are the texture's along- and
/// across-directions and whose eigenvalues say how much variation each
/// carries. From it: ORIENTATION, the across-direction (a line's
/// normal, defined up to sign, so half a turn is the palette once);
/// COHERENCE, (l1 - l2) / (l1 + l2) in [0, 1], which is 1 on a ridge
/// or a line and 0 on a blob or a flat, and separates the labyrinth's
/// walls from its junctions; ENERGY, the trace, which is the smoothed
/// gradient magnitude squared.
pub static STRUCTURE: SimColoringDef = SimColoringDef {
    name: "structure",
    display_name: "Structure",
    description: "The local texture's grain: which way lines run, how line-like the place is, \
                  or how much is going on. Stripes and labyrinths by direction, walls apart \
                  from junctions.",
    features: &[ColoringFeature::NeedsStructure],
    parameters: &[
        ParamDef::new(
            "mode",
            "Draw",
            "What the colors show.\nOrientation: The direction the lines run, bright where they are clear.\nCoherence: How line-like each place is.\nEnergy: How much the pattern varies there.",
            Spec::choice(0, &["Orientation", "Coherence", "Energy"]),
        ),
        ParamDef::new(
            "scale",
            "Scale",
            "How strongly the structure shows: its brightness, or its color for Energy.",
            Spec::float(4.0, 0.1, 100.0),
        ),
        ParamDef::new(
            "rotate",
            "Rotate",
            "Turns the colors around the circle of directions.",
            Spec::float(0.0, 0.0, 1.0),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let jxx = x.tensor.x;
    let jxy = x.tensor.y;
    let jyy = x.tensor.z;
    let energy = jxx + jyy;
    let strength = clamp(sqrt(max(energy, 0.0)) * cparam(1u), 0.0, 1.0);
    let mode = i32(round(clamp(cparam(0u), 0.0, 2.0)));
    if (mode == 1) {
        // (l1 - l2) / (l1 + l2), the eigenvalue spread over the trace.
        let spread = sqrt((jxx - jyy) * (jxx - jyy) + 4.0 * jxy * jxy);
        let coherence = select(0.0, spread / energy, energy > 1.0e-12);
        return vec4<f32>(sim_palette(clamp(coherence, 0.0, 1.0)), 1.0);
    }
    if (mode == 2) {
        return vec4<f32>(sim_palette(strength), 1.0);
    }
    // The dominant eigenvector's angle, from the tensor's own
    // half-angle form; defined modulo pi, so half a turn is the
    // palette once.
    let theta = 0.5 * ff_atan2(2.0 * jxy, jxx - jyy);
    let t = fract(theta / 3.14159265 + 0.5 + cparam(2u));
    return vec4<f32>(sim_palette(t) * strength, 1.0);
}
"#,
};

/// The signed distance to the matte's edge, in cells.
///
/// Reads the field phase C of the derived-fields plan built. The
/// matte must be on -- it is what says which cells are the figure --
/// and the renderer builds the distance field for this colouring
/// whatever the matte's own edge setting. With the matte off there is
/// nothing to be distant from and every cell reads 0.
///
/// The matte also CUTS everything outside the figure, so a mode that
/// coloured the outside would never be seen: every mode colours the
/// figure by its own depth, and the space around a cluster is
/// coloured by inverting the matte, which makes that space the figure.
pub static DISTANCE: SimColoringDef = SimColoringDef {
    name: "distance",
    display_name: "Distance",
    description: "How far each cell is from the matte's edge, in cells: a glow outward from \
                  the figure, an outline along it, or the signed distance through the \
                  palette. Needs the matte on.",
    features: &[ColoringFeature::NeedsDistance],
    parameters: &[
        ParamDef::new(
            "mode",
            "Draw",
            "What the colors show.\nSigned: Both sides of the figure's edge, from outside to inside.\nDepth: How far inside the edge a cell is.\nOutline: Brightest at the edge, fading inward.",
            Spec::choice(1, &["Signed", "Depth", "Outline"]),
        ),
        ParamDef::new(
            "scale",
            "Scale (cells)",
            "How far one run of the palette reaches, in cells.",
            Spec::float(8.0, 0.5, 256.0),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let d = x.dist;
    let scale = max(cparam(1u), 1.0e-6);
    let mode = i32(round(clamp(cparam(0u), 0.0, 2.0)));
    var t = 0.0;
    if (mode == 0) {
        t = clamp(d / (2.0 * scale) + 0.5, 0.0, 1.0);
    } else if (mode == 1) {
        t = clamp(d / scale, 0.0, 1.0);
    } else {
        t = clamp(1.0 - abs(d) / scale, 0.0, 1.0);
    }
    return vec4<f32>(sim_palette(t), 1.0);
}
"#,
};

/// Line integral convolution: white noise smeared along the field's
/// flow lines, so the picture IS the streamlines.
///
/// From each cell, walk the direction field forward and back `length`
/// steps of one cell, averaging a per-cell noise value at each stop.
/// Along a streamline the noise correlates and across it does not,
/// which is what draws the lines. The direction is the gradient of a
/// channel, or its perpendicular -- along contours -- with the sign
/// kept continuous step to step, since a contour direction is only
/// defined up to sign.
///
/// This colouring READS THE CELL: it has to walk the field, so it
/// declares `ReadsCell` and is computed at cell resolution under an
/// interpolating resolve, then interpolated -- which for a texture is
/// its nature. The noise is keyed by cell and seed alone, not by the
/// step, so the texture holds still while the run advances. Cost is
/// 2 x length x 4 reads per tap; measured in `phase_d_colouring_cost`.
pub static LIC: SimColoringDef = SimColoringDef {
    name: "lic",
    display_name: "Flow lines (LIC)",
    description: "Noise smeared along the field's flow lines, so the streamlines themselves \
                  are the picture. Line integral convolution.",
    features: &[ColoringFeature::ReadsCell],
    parameters: &[
        ParamDef::new(
            "channel",
            "Channel",
            "Which value's slope the lines follow. For fingering, y points along the flow.",
            Spec::choice(0, &["A / x", "B / y", "Age / z", "Spare / w"]),
        ),
        ParamDef::new(
            "direction",
            "Follow",
            "Which way the lines run.\nContours: Along the pattern's shapes.\nGradient: Across them, uphill.",
            Spec::choice(0, &["Contours", "Gradient"]),
        ),
        ParamDef::new(
            "length",
            "Length (cells)",
            "How long the lines are, in cells. Longer is smoother and slower.",
            Spec::float(8.0, 1.0, 32.0),
        ),
        ParamDef::new(
            "contrast",
            "Contrast",
            "Spreads the noise over more of the palette. Raise it when the lines look flat and gray.",
            Spec::float(1.0, 0.1, 4.0),
        ),
    ],
    wgsl: r#"
// Per-cell white noise keyed by cell and seed, NOT by step: the
// texture must hold still while the run advances.
fn lic_noise(q: vec2<i32>) -> f32 {
    let g = sim_grid();
    let idx = u32(q.y * g.x + q.x);
    let h = sim_pcg(sim_pcg(idx ^ params.seed_lo) ^ params.seed_hi ^ 0x11cu);
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

// The unit direction at a cell: the gradient of the chosen channel,
// or its perpendicular.
fn lic_dir(q: vec2<i32>, c: i32, along: bool) -> vec2<f32> {
    let r = sim_read(q + vec2<i32>(1, 0));
    let l = sim_read(q - vec2<i32>(1, 0));
    let u = sim_read(q + vec2<i32>(0, 1));
    let d = sim_read(q - vec2<i32>(0, 1));
    var gx = r.x - l.x;
    var gy = u.x - d.x;
    if (c == 1) { gx = r.y - l.y; gy = u.y - d.y; }
    else if (c == 2) { gx = r.z - l.z; gy = u.z - d.z; }
    else if (c == 3) { gx = r.w - l.w; gy = u.w - d.w; }
    var v = vec2<f32>(gx, gy);
    let n = length(v);
    if (n < 1.0e-9) {
        return vec2<f32>(0.0, 0.0);
    }
    v = v / n;
    return select(v, vec2<f32>(-v.y, v.x), along);
}

fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let c = i32(round(clamp(cparam(0u), 0.0, 3.0)));
    let along = cparam(1u) < 0.5;
    let len = i32(round(clamp(cparam(2u), 1.0, 32.0)));
    let g = sim_grid();

    var acc = lic_noise(p);
    var n = 1.0;
    // Forward, then back, each keeping its direction continuous.
    for (var leg = 0; leg < 2; leg = leg + 1) {
        var pos = vec2<f32>(p) + vec2<f32>(0.5, 0.5);
        var prev = vec2<f32>(0.0, 0.0);
        for (var i = 0; i < len; i = i + 1) {
            let q = vec2<i32>(floor(pos));
            if (q.x < 0 || q.y < 0 || q.x >= g.x || q.y >= g.y) {
                break;
            }
            var v = lic_dir(q, c, along);
            if (leg == 1) {
                v = -v;
            }
            if (dot(v, prev) < 0.0) {
                v = -v;
            }
            if (dot(v, v) < 0.5) {
                break;
            }
            prev = v;
            pos = pos + v;
            let s = vec2<i32>(floor(pos));
            if (s.x < 0 || s.y < 0 || s.x >= g.x || s.y >= g.y) {
                break;
            }
            acc = acc + lic_noise(s);
            n = n + 1.0;
        }
    }
    // The mean of n uniforms has spread 0.289 / sqrt(n) about a half;
    // stretch it back to one noise value's spread, then by the
    // contrast. (Unit spread was tried: it clamps half the pixels and
    // the picture is nearly binary.)
    let mean = acc / n;
    let t = clamp(0.5 + (mean - 0.5) * sqrt(n) * cparam(3u), 0.0, 1.0);
    return vec4<f32>(sim_palette(t), 1.0);
}
"#,
};


/// Four fields as one hue: the circular mean of the four channels
/// placed a quarter turn apart around the palette.
///
/// For a field whose channels are four competing patterns (the
/// coupled Turing lattice), the natural picture is which one leads
/// and by how much. A and C are placed opposite, B and D opposite, so
/// the vector (A − C, B − D) points at the leading field; its angle
/// is the hue and its length the brightness. A cell whose four fields
/// chase one another sweeps smoothly through the palette in place,
/// and a cell where all four balance -- a membrane between regions --
/// is dark.
pub static SPECIES: SimColoringDef = SimColoringDef {
    name: "species",
    display_name: "Four-way mix",
    description: "The four channels a quarter turn apart around the palette: the hue is which \
                  leads, the brightness by how much, and balanced cells go dark. For the \
                  coupled Turing lattice.",
    features: &[],
    parameters: &[
        ParamDef::new(
            "scale",
            "Scale",
            "How bright the leading field is.",
            Spec::float(1.0, 0.1, 10.0),
        ),
        ParamDef::new(
            "rotate",
            "Rotate",
            "Moves the colors around the fields.",
            Spec::float(0.0, 0.0, 1.0),
        ),
        ParamDef::new(
            "fields",
            "Fields",
            "How many of the fields are colored. Three leaves out the fourth, for the lattice that keeps a memory there.",
            Spec::choice(0, &["Four", "Three"]),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    var c = vec2<f32>(x.s.x - x.s.z, x.s.y - x.s.w);
    if (cparam(2u) >= 0.5) {
        // A at 0, B at 120 degrees, C at 240.
        c = vec2<f32>(x.s.x - 0.5 * (x.s.y + x.s.z), 0.8660254 * (x.s.y - x.s.z));
    }
    let hue = fract(ff_atan2(c.y, c.x) / 6.283185307 + cparam(1u));
    let bright = clamp(length(c) * cparam(0u), 0.0, 1.0);
    return vec4<f32>(sim_palette(hue) * bright, 1.0);
}
"#,
};

/// McCabe's colour with memory: each scale a band of the palette, and
/// each cell the mix of the bands its memory holds -- Softology's
/// colour lerp, applied at display time from the weights the model
/// keeps (mccabe-multiscale plan, section 2). Black where nothing has
/// won yet, as the reference starts.
///
/// The field sets the brightness one of two ways (plan section 9):
/// Softology's, multiplying the colour by it, or Chau's, making it the
/// colour's luminance -- "mapping the concentration value directly to
/// the luminance component" in YUV, the memory's colour giving the
/// chroma. Replacing Y while U and V stay is adding the same amount to
/// all three channels (Y's weights sum to 1, and U and V depend only on
/// B - Y and R - Y), so no colour-space round trip is written out.
pub static SCALE_MEMORY: SimColoringDef = SimColoringDef {
    name: "scale_memory",
    display_name: "Scale Memory",
    description: "Each cell colored by the scales that have been winning it, blended over \
                  time: smooth color regions where scale_mix speckles. Needs the model's \
                  Color memory on; without it the picture is black.",
    features: &[ColoringFeature::ReadsMemory],
    parameters: &[
        ParamDef::new(
            "scales",
            "Scales across palette",
            "How many scales the palette covers. Match the number in the model.",
            Spec::float(6.0, 1.0, 8.0),
        ),
        ParamDef::new(
            "value_scale",
            "Brightness range",
            "How much the field changes the brightness. 0 shows the memory's color alone.",
            Spec::float(0.5, 0.0, 1.0),
        ),
        ParamDef::new(
            "brightness",
            "Brightness from",
            "How the field changes the brightness.\nMultiply: Darkens the color, so low parts go black.\nLuminance (YUV): Lightens and darkens it, keeping every color visible.",
            Spec::choice(0, &["Multiply", "Luminance (YUV)"]),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    let n = max(cparam(0u), 1.0);
    // The weights as the resolve left them, made a mix again. Every
    // weight the step writes is in [0, 1] and they sum to at most 1, but
    // the bicubic resolve interpolates them with Catmull-Rom, whose
    // negative lobes overshoot across a sharp boundary: a weight below 0
    // subtracts its band's colour and leaves the others', a colour
    // outside the palette -- red fringes on an all-blue one. Clamped,
    // then scaled back to the total the interpolation gave, the colour
    // is a mix of the palette's bands at the brightness it would have
    // had. Under Nearest and Bilinear this changes nothing.
    let m0 = clamp(x.m0, vec4<f32>(0.0), vec4<f32>(1.0));
    let m1 = clamp(x.m1, vec4<f32>(0.0), vec4<f32>(1.0));
    let ones = vec4<f32>(1.0);
    let total = clamp(dot(x.m0, ones) + dot(x.m1, ones), 0.0, 1.0);
    let kept = dot(m0, ones) + dot(m1, ones);
    // Exactly 1 where the clamp changed nothing, rather than a ratio of
    // two equal sums -- which fast-math need not round to 1.
    let k = select(total / max(kept, 1.0e-6), 1.0, kept == total);
    // Sum of weight times band colour, band i centred at (i + 1/2) / n
    // as in scale_mix. Written out: a dynamic index into a value array
    // is not portable WGSL.
    var c = m0.x * sim_palette(0.5 / n);
    c = c + m0.y * sim_palette(1.5 / n);
    c = c + m0.z * sim_palette(2.5 / n);
    c = c + m0.w * sim_palette(3.5 / n);
    c = c + m1.x * sim_palette(4.5 / n);
    c = c + m1.y * sim_palette(5.5 / n);
    c = c + m1.z * sim_palette(6.5 / n);
    c = c + m1.w * sim_palette(7.5 / n);
    c = c * k;
    let v = clamp(x.s.x * 0.5 + 0.5, 0.0, 1.0);
    if (cparam(2u) >= 0.5) {
        // Luminance: Y from the field, U and V from the memory, then
        // clipped to the display's gamut.
        let y = dot(c, vec3<f32>(0.299, 0.587, 0.114));
        let target_y = mix(y, v, cparam(1u));
        return vec4<f32>(clamp(c + vec3<f32>(target_y - y), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }
    let b = mix(1.0, v, cparam(1u));
    return vec4<f32>(c * b, 1.0);
}
"#,
};

/// Relief (mccabe-multiscale plan, section 10): one channel of the
/// source layer as a height, smoothed on the grid and lit -- the paper's
/// raised and recessed look. A grey layer centred on mid-grey, meant for
/// the colour stack under Hard light, where mid-grey changes nothing:
/// below it multiplies toward black and above it screens toward white,
/// each by the distance from mid-grey -- the escape relief's shadow and
/// highlight exactly. Overlay works too, but on a light base its shadow
/// barely lands.
///
/// The light is the escape relief's (`EscapeShading`): an angle
/// counter-clockwise from east, 135 (upper left) by default; the signed
/// tilt toward it, or Lambert's law with the light raised. The height
/// comes from the renderer's relief stage, not from here: a Gaussian of
/// the softness and its derivative, so the slope is the smoothed
/// height's own. The same texture is the height a 3D height-field mode
/// would displace by.
pub static RELIEF: SimColoringDef = SimColoringDef {
    name: "relief",
    display_name: "Relief",
    description: "One channel as a height, smoothed and lit: gray, centered on mid-gray, for the \
                  color stack under Hard light, where it shades whatever is beneath. Add it \
                  with Add relief.",
    features: &[ColoringFeature::NeedsRelief],
    parameters: &[
        // Slots 0 and 1 are read by the renderer's relief stage too.
        ParamDef::new(
            "channel",
            "Height from",
            "Which value is used as the height.",
            Spec::choice(0, &["x", "y", "z", "w"]),
        ),
        ParamDef::new(
            "softness",
            "Softness",
            "How much the relief is smoothed before it is lit. 0 is grainy; 2 gives raised cells with fine texture inside.",
            Spec::float(2.0, 0.0, 8.0),
        ),
        ParamDef::new(
            "height",
            "Height",
            "How strong the relief is.",
            Spec::float(12.0, 0.0, 100.0),
        ),
        ParamDef::new(
            "light",
            "Light angle",
            "Where the light comes from, counter-clockwise from the right. From the upper left, detail looks raised; from below, sunken.",
            Spec::float(135.0, 0.0, 360.0),
        ),
        ParamDef::new(
            "model",
            "Lighting",
            "How the relief is lit.\nTilt: By slope alone: as bright on one side as it is dark on the other.\nLambert: By a light at the chosen height. The lower it is, the more falls into shadow.",
            Spec::choice(0, &["Tilt", "Lambert"]),
        ),
        ParamDef::new(
            "elevation",
            "Light elevation",
            "How high the light is. For Lambert.",
            Spec::float(30.0, 1.0, 89.0),
        ),
        ParamDef::new(
            "shadow",
            "Shadow",
            "How dark the side away from the light is.",
            Spec::float(0.8, 0.0, 1.0),
        ),
        ParamDef::new(
            "highlight",
            "Highlight",
            "How bright the side toward the light is.",
            Spec::float(0.6, 0.0, 1.0),
        ),
    ],
    wgsl: r#"
fn sim_color(x: SimSample, p: vec2<i32>) -> vec4<f32> {
    // The slope, exaggerated. The grid's y runs down the screen, so d/dy
    // is negated to put the light where its angle says, as the escape
    // relief does.
    let g = vec2<f32>(-x.relief.y, x.relief.z) * cparam(2u);
    let a = radians(cparam(3u));
    let light = vec2<f32>(cos(a), sin(a));
    let norm = inverseSqrt(1.0 + dot(g, g));
    // The signed tilt toward the light: 0 on flat ground, monotonic and
    // symmetric in the slope, saturating rather than blowing out.
    var response = dot(g, light) * norm;
    if (cparam(4u) >= 0.5) {
        // Lambert with the light raised, measured from what flat ground
        // receives, so flat still reads 0.
        let e = radians(clamp(cparam(5u), 1.0, 89.0));
        let se = sin(e);
        let l = vec3<f32>(light * cos(e), se);
        let lambert = max(dot(vec3<f32>(g, 1.0), l) * norm, 0.0);
        response = select(
            (lambert - se) / max(se, 1.0e-4),
            (lambert - se) / max(1.0 - se, 1.0e-4),
            lambert >= se,
        );
    }
    let hi = clamp(response, 0.0, 1.0) * cparam(7u);
    let lo = clamp(-response, 0.0, 1.0) * cparam(6u);
    let v = 0.5 + 0.5 * (hi - lo);
    return vec4<f32>(v, v, v, 1.0);
}
"#,
};

