/// Minkowski spacetime: Lorentz boost / boost swirl / light-cone
/// inversion / Rindler unwrap on (xyz, w) with w timelike (2D: y
/// timelike), with causal coloring by the spacetime interval.
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Minkowski, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    mode: #{
        value: 0, choices: ["Boost", "Boost Swirl", "Inversion", "Rindler Wrap"],
        caption: "Mode",
        hint: "How the points are moved.\nBoost: Slides them along curves, toward the diagonals.\nBoost Swirl: Slides each one by its own distance, for a swirl.\nInversion: Turns the picture inside out, flaring near the diagonals.\nRindler Wrap: Unrolls the curves into straight strips.",
    },
    rapidity: #{
        value: 0.5, min: -4.0, max: 4.0,
        caption: "Rapidity",
        hint: "How strongly the picture is pushed along its diagonals.",
    },
    swirl: #{
        value: 1.0, min: -10.0, max: 10.0,
        caption: "Swirl",
        hint: "How strongly the picture swirls, and which way. For Boost Swirl.",
    },
    bx: #{
        value: 1.0, min: -1.0, max: 1.0, free: true,
        caption: "Boost X",
        hint: "The direction points are pushed, along X. For Boost in 3D.",
    },
    by: #{
        value: 0.0, min: -1.0, max: 1.0, free: true,
        caption: "Boost Y",
        hint: "The direction points are pushed, along Y. For Boost in 3D.",
    },
    bz: #{
        value: 0.0, min: -1.0, max: 1.0, free: true,
        caption: "Boost Z",
        hint: "The direction points are pushed, along Z. For Boost in 3D.",
    },
    size: #{
        value: 1.0, min: 0.05, max: 4.0,
        caption: "Size",
        hint: "The size of the picture.",
    },
    guard: #{
        value: 0.05, min: 0.001, max: 1.0,
        caption: "Cone Guard",
        hint: "How far points near the diagonals may fly out. Smaller gives sharper flares. For Inversion.",
    },
    dc_mode: #{
        value: 0, choices: ["Off", "Causal", "Interval"],
        caption: "Color Mode",
        hint: "What colors the points. Needs the transform's Direct Color above 0.\nCausal: Which side of the diagonals they are on.\nInterval: Repeating bands along the curves.",
    },
    dc_scale: #{
        value: 1.0, min: 0.0, max: 20.0,
        caption: "DC Scale",
        hint: "For Causal, how sharp the border between the colors is. For Interval, how many bands there are.",
    },
};

const INFO = #{ title: "Minkowski", name: "rhai_minkowski", category: "advanced_2d" };

fn variation(z, p, ctx) {
    let color = ctx.color;
    let mode = u32(to_float(p.mode));
    let rap = p.rapidity;
    let swirl = p.swirl;
    let size = p.size;
    let guard = max(1.0e-4, p.guard);
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let x = z.re;
    let t = z.im;
    let q = x * x - t * t;
    if (dc_mode == u32(1)) {
        color = 0.5 + 0.5 * tanh(q * dc_scale);
    } else if (dc_mode == u32(2)) {
        color = fract(abs(q) * dc_scale);
    }
    if (rap != 0.0) {
        let ch = cosh(rap);
        let sh = sinh(rap);
        let nx = x * ch + t * sh;
        t = x * sh + t * ch;
        x = nx;
    }
    if (mode == u32(1)) {
        let eta = clamp(swirl * q, -8.0, 8.0);
        let ch = cosh(eta);
        let sh = sinh(eta);
        let nx = x * ch + t * sh;
        t = x * sh + t * ch;
        x = nx;
    } else if (mode == u32(2)) {
        let qc = x * x - t * t;
        let dn = (if qc > 0.0 { 1.0 } else if qc < 0.0 { -1.0 } else { 0.0 }) * max(abs(qc), guard * guard);
        x = x / dn;
        t = t / dn;
    } else if (mode == u32(3)) {
        let qc = x * x - t * t;
        if (qc > 0.0) {
            let rho = sqrt(qc);
            let eta = atanh(clamp(t / x, -0.999999, 0.999999)) * (if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 });
            x = eta;
            t = clamp(ln(max(1.0e-9, rho)), -20.0, 20.0);
        } else if (qc < 0.0) {
            let rho = sqrt(-qc);
            let eta = atanh(clamp(x / t, -0.999999, 0.999999)) * (if t > 0.0 { 1.0 } else if t < 0.0 { -1.0 } else { 0.0 });
            x = clamp(ln(max(1.0e-9, rho)), -20.0, 20.0);
            t = eta;
        }
    }
    #{ z: complex(x, t) * size, color: color }
}

fn variation3(v, p, ctx) {
    let color = ctx.color;
    let w_out = 0.0;
    let mode = u32(to_float(p.mode));
    let rap = p.rapidity;
    let swirl = p.swirl;
    let bx = p.bx;
    let by = p.by;
    let bz = p.bz;
    let size = p.size;
    let guard = max(1.0e-4, p.guard);
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let s = v;
    let t = ctx.w;
    let q = dot(s, s) - t * t;
    if (dc_mode == u32(1)) {
        color = 0.5 + 0.5 * tanh(q * dc_scale);
    } else if (dc_mode == u32(2)) {
        color = fract(abs(q) * dc_scale);
    }
    if (rap != 0.0) {
        let n = vec3(bx, by, bz);
        let nl = length(n);
        n = (if nl > 1.0e-6 { n / nl } else { vec3(1.0, 0.0, 0.0) });
        let par = dot(s, n);
        let ch = cosh(rap);
        let sh = sinh(rap);
        let np = par * ch + t * sh;
        t = par * sh + t * ch;
        s = s + (np - par) * n;
    }
    if (mode == u32(1)) {
        let r = length(s);
        if (r > 1.0e-9) {
            let n = s / r;
            let eta = clamp(swirl * q, -8.0, 8.0);
            let ch = cosh(eta);
            let sh = sinh(eta);
            let nr = r * ch + t * sh;
            t = r * sh + t * ch;
            s = n * nr;
        }
    } else if (mode == u32(2)) {
        let qc = dot(s, s) - t * t;
        let dn = (if qc > 0.0 { 1.0 } else if qc < 0.0 { -1.0 } else { 0.0 }) * max(abs(qc), guard * guard);
        s = s / dn;
        t = t / dn;
    } else if (mode == u32(3)) {
        let r = length(s);
        let qc = r * r - t * t;
        if (r > 1.0e-9 && qc > 0.0) {
            let n = s / r;
            let rho = sqrt(qc);
            let eta = atanh(clamp(t / r, -0.999999, 0.999999));
            s = n * clamp(ln(max(1.0e-9, rho)), -20.0, 20.0);
            t = eta;
        } else if (qc < 0.0 && abs(t) > 1.0e-9) {
            let rho = sqrt(-qc);
            let eta = atanh(clamp(r / abs(t), 0.0, 0.999999));
            let n = vec3(1.0, 0.0, 0.0);
            if (r > 1.0e-9) {
                n = s / r;
            }
            s = n * eta;
            t = (if t > 0.0 { 1.0 } else if t < 0.0 { -1.0 } else { 0.0 }) * clamp(ln(max(1.0e-9, rho)), -20.0, 20.0);
        }
    }
    w_out = t;
    #{ z: s * size, color: color, w: w_out }
}
