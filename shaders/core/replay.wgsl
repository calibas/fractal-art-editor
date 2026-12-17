// A forced symbol, applied -- the ONE definition of how a word of a
// cylinder plan is replayed. Appended to a flame's definitions (through
// the template processor) when CYLINDER_REPLAY is on, so the render's
// replay arm (`main_template.wgsl`) and the planner's GPU kernel
// (`plan_eval.wgsl`) call the same function: a plan decides a word
// lands in the view by the very arithmetic the render then plots with.
// See docs/archive/deep-zoom/gpu-cylinder-planning.md.

// The arm a replayed symbol forces on a many-valued variation, or -1
// between symbols so the free orbit draws its own. A word's symbol
// carries the transform in its low byte and the arm above it (see
// `cylinder::sym_of`); `ct_apply_symbol` sets this before applying the
// transform, and an armed variation's draw is wrapped by the shader
// builder to read it. Private, because the forced prefix and the free
// orbit run on the same thread and the same variation function. The
// caller clears it after the word.
var<private> ct_forced_arm: i32 = -1;

fn ff_forced_arm_f(drawn: f32) -> f32 {
    return select(drawn, f32(ct_forced_arm), ct_forced_arm >= 0);
}

fn ff_forced_arm_i(drawn: i32) -> i32 {
    return select(drawn, ct_forced_arm, ct_forced_arm >= 0);
}

// Apply symbol `w` to `p` exactly as the chaos game applies its
// transform: affine, variations, post affine. `colour` seeds the
// variations' colour register, which is discarded -- a forced prefix
// takes its colour from the fold the CPU composed, not from here. So is
// the hide flag: the plot is gated by the free iteration's own.
// **A generator whose next two draws are given**
// (docs/projects/general-deep-zoom.md, step 3b). `rng_next` returns a
// permutation of the state it is called on (PCG's RXS-M-XS), so the state
// whose output is `v` is that permutation undone; and the increment that
// takes the first state to the second makes the second draw `v2`. Nothing
// in the generator or in a variation changes: a step run on this draws
// `v1`, then `v2`, then a stream that is a hash of the two.
fn ct_rng_unhash(v: u32) -> u32 {
    // `w ^ (w >> 22)` undoes itself; the multiplier's inverse mod 2^32;
    // then `s ^ (s >> k)`, whose top four bits are `s`'s and say `k`.
    let t = (v ^ (v >> 22u)) * 2897767785u;
    let k = (t >> 28u) + 4u;
    var s = t;
    for (var i = 0u; i < 8u; i = i + 1u) {
        s = t ^ (s >> k);
    }
    return s;
}

fn ct_rng_steered(v1: u32, v2: u32) -> RngState {
    var r: RngState;
    r.state = ct_rng_unhash(v1);
    r.inc = ct_rng_unhash(v2) - r.state * 747796405u;
    return r;
}

// A step's draws from its coordinates `d` (`scene::ladder`): the first
// draw in cell `d >> 16` of 65,536, the second in cell `d & 65535`, where
// in each cell a hash of `d` says. The same `d`, the same draws.
fn ct_rng_at(d: u32) -> RngState {
    let h = pcg_hash(d ^ 0x7F4A7C15u);
    return ct_rng_steered((d & 0xFFFF0000u) | (h & 0xFFFFu), (d << 16u) | (h >> 16u));
}

{{#if RENDER_3D}}
fn ct_apply_symbol(p: vec3<f32>, w: u32, rng: ptr<function, RngState>, colour: f32) -> vec3<f32> {
{{else}}
fn ct_apply_symbol(p: vec2<f32>, w: u32, rng: ptr<function, RngState>, colour: f32) -> vec2<f32> {
{{/if}}
    let sym = w & 255u;
    ct_forced_arm = i32(w >> 8u);
    let xf = transforms[sym];
    let aff = apply_affine(xf, p);
    var hide = false;
{{#if HAS_ANALYTIC_BLUR}}
{{#if RENDER_3D}}
    var blur = vec3<f32>(0.0, 0.0, 0.0);
{{else}}
    var blur = vec2<f32>(0.0, 0.0);
{{/if}}
{{/if}}
{{#if HAS_DC}}
    // Fresh registers: writing the iteration's own `vc`/`vrc` here
    // would leak the forced prefix's colour into the plot.
    var vc: f32 = colour;
{{/if}}
{{#if HAS_RGB}}
    var vrc: vec3<f32> = vec3<f32>(-1.0e30);
{{/if}}
{{#if HAS_DC}}
{{#if HAS_RGB}}
    var q = apply_variations(xf, sym, aff, rng, &vc, &vrc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{else}}
    var q = apply_variations(xf, sym, aff, rng, &vc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{/if}}
{{else}}
{{#if HAS_RGB}}
    var q = apply_variations(xf, sym, aff, rng, &vrc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{else}}
    var q = apply_variations(xf, sym, aff, rng, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{/if}}
{{/if}}
    if (HAS_POST_AFFINE) {
        if (xf.post_enabled > 0.5) {
            q = apply_post_affine(xf, q);
        }
    }
    return q;
}

{{#if CYLINDER_COLOUR}}
// **A forced symbol applied, the colour carried**
// (docs/projects/general-deep-zoom.md, step 2), for a flame whose
// variations write the colour register or an RGB: a word's colour is
// then no fold of two coefficients, so each symbol runs the iteration's
// own colour flow (`main_template.wgsl`: the base blended toward the
// transform's colour, the register the variations may write, the
// direct-colour blend back) on `colour`, and leaves in `rgb` what its
// variations wrote of one (the sentinel where none did). The position is
// `ct_apply_symbol`'s.
{{#if RENDER_3D}}
fn ct_apply_symbol_coloured(p: vec3<f32>, w: u32, rng: ptr<function, RngState>, colour: ptr<function, f32>, rgb: ptr<function, vec3<f32>>) -> vec3<f32> {
{{else}}
fn ct_apply_symbol_coloured(p: vec2<f32>, w: u32, rng: ptr<function, RngState>, colour: ptr<function, f32>, rgb: ptr<function, vec3<f32>>) -> vec2<f32> {
{{/if}}
    let sym = w & 255u;
    ct_forced_arm = i32(w >> 8u);
    let xf = transforms[sym];
    let aff = apply_affine(xf, p);
    var hide = false;
{{#if HAS_ANALYTIC_BLUR}}
{{#if RENDER_3D}}
    var blur = vec3<f32>(0.0, 0.0, 0.0);
{{else}}
    var blur = vec2<f32>(0.0, 0.0);
{{/if}}
{{/if}}
    // The palette's flow, as the iteration's; Speed colours by the
    // step, which a forced sample does not have, and leaves the index.
    let palette = COLOR_MODE == 0u || COLOR_MODE == 2u;
    var c_base = *colour;
    if (palette) {
        c_base = *colour * (1.0 + xf.color_speed) * 0.5 + xf.color * (1.0 - xf.color_speed) * 0.5;
    }
{{#if HAS_DC}}
    var vc: f32 = c_base;
{{/if}}
{{#if HAS_RGB}}
    var vrc: vec3<f32> = vec3<f32>(-1.0e30);
{{/if}}
{{#if HAS_DC}}
{{#if HAS_RGB}}
    var q = apply_variations(xf, sym, aff, rng, &vc, &vrc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{else}}
    var q = apply_variations(xf, sym, aff, rng, &vc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{/if}}
{{else}}
{{#if HAS_RGB}}
    var q = apply_variations(xf, sym, aff, rng, &vrc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{else}}
    var q = apply_variations(xf, sym, aff, rng, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{/if}}
{{/if}}
    if (palette) {
{{#if HAS_DC}}
        *colour = c_base + xf.direct_color * (vc - c_base);
{{else}}
        *colour = c_base;
{{/if}}
    }
{{#if HAS_RGB}}
    *rgb = vrc;
{{else}}
    *rgb = vec3<f32>(-1.0e30);
{{/if}}
    if (HAS_POST_AFFINE) {
        if (xf.post_enabled > 0.5) {
            q = apply_post_affine(xf, q);
        }
    }
    return q;
}
{{/if}}

{{#if RENDER_3D}}
{{else}}
// **The finals attached to symbol `w`'s transform**, applied to `p` as the
// render plots a point (`main_template.wgsl`): for the planner's view of
// the plot (`PlanView::plotted`, tracker C7). Their colour and hide flag
// are discarded, and the point they make feeds nothing forward.
fn ct_apply_finals(p: vec2<f32>, w: u32, rng: ptr<function, RngState>) -> vec2<f32> {
{{#if HAS_ATTACHMENTS}}
    let attach = attachments[w & 255u];
    var q = p;
    for (var fi = 0u; fi < attach.final_count; fi = fi + 1u) {
        let fid = attach.final_[fi];
        let fxform = transforms[fid];
        let faff = apply_affine(fxform, q);
        var hide = false;
{{#if HAS_ANALYTIC_BLUR}}
        var blur = vec2<f32>(0.0, 0.0);
{{/if}}
{{#if HAS_DC}}
        var vc: f32 = 0.0;
{{/if}}
{{#if HAS_RGB}}
        var vrc: vec3<f32> = vec3<f32>(-1.0e30);
{{/if}}
{{#if HAS_DC}}
{{#if HAS_RGB}}
        q = apply_variations(fxform, fid, faff, rng, &vc, &vrc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{else}}
        q = apply_variations(fxform, fid, faff, rng, &vc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{/if}}
{{else}}
{{#if HAS_RGB}}
        q = apply_variations(fxform, fid, faff, rng, &vrc, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{else}}
        q = apply_variations(fxform, fid, faff, rng, &hide{{#if HAS_ANALYTIC_BLUR}}, &blur{{/if}});
{{/if}}
{{/if}}
        if (HAS_POST_AFFINE) {
            if (fxform.post_enabled > 0.5) {
                q = apply_post_affine(fxform, q);
            }
        }
    }
    return q;
{{else}}
    return p;
{{/if}}
}
{{/if}}
