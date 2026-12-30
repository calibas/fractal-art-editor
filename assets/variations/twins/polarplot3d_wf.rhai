/// 3D polar surface plot — samples random angles `(t, u)`, evaluates a
/// preset radius formula `r = f(t, u)`, and emits the point in spherical
/// (default) or cylindrical coordinates. The 10 presets are JWildfire's
/// stock polar surfaces (all take `param_a..c`). Custom JWF formulas are
/// not supported.
///
/// # Authors
/// - Andreas Maschke

// Polar-Plot 3D WF, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    preset_id: #{
        value: 0, min: -1, max: 9,
        caption: "Preset ID",
        hint: "Which surface is drawn, from 0 to 9. Custom JWildfire formulas (-1) cannot be drawn.",
    },
    tmin: #{
        value: -3.1415927, min: -100.0, max: 100.0, free: true,
        caption: "T Min",
        hint: "The angle around where the surface starts.",
    },
    tmax: #{
        value: 3.1415927, min: -100.0, max: 100.0, free: true,
        caption: "T Max",
        hint: "The angle around where the surface ends.",
    },
    umin: #{
        value: 0.0, min: -100.0, max: 100.0, free: true,
        caption: "U Min",
        hint: "The angle up and down where the surface starts.",
    },
    umax: #{
        value: 3.1415927, min: -100.0, max: 100.0, free: true,
        caption: "U Max",
        hint: "The angle up and down where the surface ends.",
    },
    rmin: #{
        value: -2.0, min: -10.0, max: 10.0, free: true,
        caption: "R Min",
        hint: "The distance from the center where the R colors start.",
    },
    rmax: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "R Max",
        hint: "The distance from the center where the R colors end.",
    },
    cylindrical: #{
        value: false,
        caption: "Cylindrical",
        hint: "Wraps the surface around a cylinder. Off, around a ball.",
    },
    direct_color: #{
        value: true,
        caption: "Direct Color",
        hint: "Colors the shape as Color Mode says. Needs the transform's Direct Color above 0.",
    },
    color_mode: #{
        value: 2, choices: ["Colormap (unsupported)", "T", "U", "R", "T×U"],
        caption: "Color Mode",
        hint: "What colors the surface. A picture as a color map is not supported.\nT: The angle around.\nU: The angle up and down.\nR: The distance from the center.\nT×U: Both angles together.",
    },
    blend_colormap: #{
        value: 1, min: 0, max: 1,
        caption: "Blend Colormap",
        hint: "Does nothing here. Kept so JWildfire flames load.",
    },
    displ_amount: #{
        value: 0.1, min: -10.0, max: 10.0, free: true,
        caption: "Displ Amount",
        hint: "Does nothing here. Kept so JWildfire flames load.",
    },
    blend_displ_map: #{
        value: 1, min: 0, max: 1,
        caption: "Blend Displ Map",
        hint: "Does nothing here. Kept so JWildfire flames load.",
    },
    param_a: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param A",
        hint: "Changes the shape. All the presets use it; each means something else by it.",
    },
    param_b: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param B",
        hint: "Changes the shape, for the presets that use it.",
    },
    param_c: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param C",
        hint: "Changes the shape, for the presets that use it.",
    },
    param_d: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param D",
        hint: "Does nothing with the built-in presets.",
    },
    param_e: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param E",
        hint: "Does nothing with the built-in presets.",
    },
    param_f: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param F",
        hint: "Does nothing with the built-in presets.",
    },
};

const INFO = #{ title: "Polar-Plot 3D WF", name: "rhai_polarplot3d_wf", category: "full_3d", phase: "any" };

fn prepare(p) {
    let out = array(6, 0.0);
    let tmin = p.tmin;
    let tmax = p.tmax;
    if (tmin > tmax) {
        let t = tmin;
        tmin = tmax;
        tmax = t;
    }
    out[0] = tmin;
    out[1] = tmax - tmin;
    let umin = p.umin;
    let umax = p.umax;
    if (umin > umax) {
        let t = umin;
        umin = umax;
        umax = t;
    }
    out[2] = umin;
    out[3] = umax - umin;
    let rmin = p.rmin;
    let rmax = p.rmax;
    if (rmin > rmax) {
        let t = rmin;
        rmin = rmax;
        rmax = t;
    }
    out[4] = rmin;
    out[5] = rmax - rmin;
    #{ tmin_s: out[0], dt: out[1], umin_s: out[2], du: out[3], rmin_s: out[4], dr: out[5] }
}

fn polarplot3d_wf_sqr(v) {
    v * v
}

fn polarplot3d_wf_formula(id, t, u, param_a, param_b, param_c, param_d, param_e, param_f) {
    let pi = 3.14159265358979;
    if (id == 0) {
        return sin(param_a * u) + param_b;
    }
    if (id == 1) {
        return sin(param_a * u) + param_b;
    }
    if (id == 2) {
        return u;
    }
    if (id == 3) {
        return (sin(param_a * t) + cos(param_b * u)) + param_c;
    }
    if (id == 4) {
        return (sin(param_a * t + param_b * u)) + param_c;
    }
    if (id == 5) {
        return (sin(param_a * t + param_b * u)) + param_c;
    }
    if (id == 6) {
        return sin(param_a * t) + param_b * u;
    }
    if (id == 7) {
        return t / (param_a + u) + param_b;
    }
    if (id == 8) {
        return polarplot3d_wf_sqr(u) + param_a;
    }
    if (id == 9) {
        return cos(param_a * t + sin(param_b * u)) + param_c;
    }
    0.0
}

fn variation(z, p, ctx) {
    let color = ctx.color;
    let preset_id = to_int(to_float(p.preset_id));
    let cylindrical = to_int(to_float(p.cylindrical));
    let direct_color = to_int(to_float(p.direct_color));
    let color_mode = to_int(to_float(p.color_mode));
    let pa = p.param_a;
    let pb = p.param_b;
    let pc = p.param_c;
    let pd = p.param_d;
    let pe = p.param_e;
    let pf = p.param_f;
    let tmin_s = p.tmin_s;
    let dt = p.dt;
    let umin_s = p.umin_s;
    let du = p.du;
    let rmin_s = p.rmin_s;
    let dr = p.dr;
    let rand_t = rand();
    let rand_u = rand();
    let t = tmin_s + rand_t * dt;
    let u = umin_s + rand_u * du;
    let r = polarplot3d_wf_formula(preset_id, t, u, pa, pb, pc, pd, pe, pf);
    let x = 0.0;
    let y = 0.0;
    if (cylindrical == 0) {
        x = r * sin(u) * cos(t);
        y = r * sin(u) * sin(t);
    } else {
        x = r * cos(t);
        y = r * sin(t);
    }
    if (direct_color > 0) {
        let c = color;
        if (color_mode == 1) {
            c = (t - tmin_s) / dt;
        } else if (color_mode == 3) {
            c = (r - rmin_s) / dr;
        } else if (color_mode == 4) {
            c = (t - tmin_s) / dt * (u - umin_s) / du;
        } else if (color_mode != 0) {
            c = (u - umin_s) / du;
        }
        color = clamp(c, 0.0, 1.0);
    }
    #{ z: complex(x, y), color: color }
}

fn variation3(v, p, ctx) {
    let color = ctx.color;
    let preset_id = to_int(to_float(p.preset_id));
    let cylindrical = to_int(to_float(p.cylindrical));
    let direct_color = to_int(to_float(p.direct_color));
    let color_mode = to_int(to_float(p.color_mode));
    let pa = p.param_a;
    let pb = p.param_b;
    let pc = p.param_c;
    let pd = p.param_d;
    let pe = p.param_e;
    let pf = p.param_f;
    let tmin_s = p.tmin_s;
    let dt = p.dt;
    let umin_s = p.umin_s;
    let du = p.du;
    let rmin_s = p.rmin_s;
    let dr = p.dr;
    let rand_t = rand();
    let rand_u = rand();
    let t = tmin_s + rand_t * dt;
    let u = umin_s + rand_u * du;
    let r = polarplot3d_wf_formula(preset_id, t, u, pa, pb, pc, pd, pe, pf);
    let x = 0.0;
    let y = 0.0;
    let z = 0.0;
    if (cylindrical == 0) {
        x = r * sin(u) * cos(t);
        y = r * sin(u) * sin(t);
        z = r * cos(u);
    } else {
        x = r * cos(t);
        y = r * sin(t);
        z = u;
    }
    if (direct_color > 0) {
        let c = color;
        if (color_mode == 1) {
            c = (t - tmin_s) / dt;
        } else if (color_mode == 3) {
            c = (r - rmin_s) / dr;
        } else if (color_mode == 4) {
            c = (t - tmin_s) / dt * (u - umin_s) / du;
        } else if (color_mode != 0) {
            c = (u - umin_s) / du;
        }
        color = clamp(c, 0.0, 1.0);
    }
    #{ z: vec3(x, y, z), color: color }
}
