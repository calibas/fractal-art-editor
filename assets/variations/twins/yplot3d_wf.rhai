/// 3D surface plot — samples a random `(x, z)` in the configured rectangle,
/// evaluates a preset height formula `y = f(x, z)`, and emits `(x, y, z)`.
/// The 7 presets are JWildfire's stock yplot3d formulas (ripples, waves,
/// radial decay patterns). Direct-color maps the x/y/z position (or x·z)
/// onto the palette. Custom JWF formulas are not supported — only presets.
///
/// # Authors
/// - Andreas Maschke

// Y-Plot 3D WF, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    preset_id: #{
        value: 0, min: -1, max: 6,
        caption: "Preset ID",
        hint: "Which surface is drawn, from 0 to 6. Custom JWildfire formulas (-1) cannot be drawn.",
    },
    xmin: #{
        value: -3.0, min: -10.0, max: 10.0, free: true,
        caption: "X Min",
        hint: "Where the surface starts along X.",
    },
    xmax: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "X Max",
        hint: "Where the surface ends along X.",
    },
    ymin: #{
        value: -4.0, min: -10.0, max: 10.0, free: true,
        caption: "Y Min",
        hint: "The height where the Y colors start.",
    },
    ymax: #{
        value: 4.0, min: -10.0, max: 10.0, free: true,
        caption: "Y Max",
        hint: "The height where the Y colors end.",
    },
    zmin: #{
        value: -2.0, min: -10.0, max: 10.0, free: true,
        caption: "Z Min",
        hint: "Where the surface starts along Z.",
    },
    zmax: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Z Max",
        hint: "Where the surface ends along Z.",
    },
    direct_color: #{
        value: true,
        caption: "Direct Color",
        hint: "Colors the shape as Color Mode says. Needs the transform's Direct Color above 0.",
    },
    color_mode: #{
        value: 3, choices: ["Colormap (unsupported)", "X", "Y", "Z", "X×Z"],
        caption: "Color Mode",
        hint: "What colors the surface. A picture as a color map is not supported.\nX: The position along X.\nY: The height.\nZ: The position along Z.\nX×Z: Both positions together.",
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
        hint: "Does nothing with the built-in presets.",
    },
    param_b: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param B",
        hint: "Does nothing with the built-in presets.",
    },
    param_c: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Param C",
        hint: "Does nothing with the built-in presets.",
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

const INFO = #{ title: "Y-Plot 3D WF", name: "rhai_yplot3d_wf", category: "full_3d", phase: "any" };

fn prepare(p) {
    let out = array(6, 0.0);
    let xmin = p.xmin;
    let xmax = p.xmax;
    if (xmin > xmax) {
        let t = xmin;
        xmin = xmax;
        xmax = t;
    }
    out[0] = xmin;
    out[1] = xmax - xmin;
    let ymin = p.ymin;
    let ymax = p.ymax;
    if (ymin > ymax) {
        let t = ymin;
        ymin = ymax;
        ymax = t;
    }
    out[2] = ymin;
    out[3] = ymax - ymin;
    let zmin = p.zmin;
    let zmax = p.zmax;
    if (zmin > zmax) {
        let t = zmin;
        zmin = zmax;
        zmax = t;
    }
    out[4] = zmin;
    out[5] = zmax - zmin;
    #{ xmin_s: out[0], dx: out[1], ymin_s: out[2], dy: out[3], zmin_s: out[4], dz: out[5] }
}

fn yplot3d_wf_formula(id, x, z) {
    let pi = 3.14159265358979;
    let r2 = x * x + z * z;
    if (id == 0) {
        return sin(2.0 * exp(-4.0 * r2));
    }
    if (id == 1) {
        return cos(x * z * 12.0) / 6.0;
    }
    if (id == 2) {
        return cos(sqrt(r2) * 14.0) * exp(-2.0 * r2);
    }
    if (id == 3) {
        let safe_z = (if abs(z) < 1.0e-30 { 1.0e-30 } else { z });
        return cos(atan(x / safe_z) * 8.0) / 4.0 * sin(sqrt(r2) * 3.0);
    }
    if (id == 4) {
        return (sin(x) * sin(x) + cos(z) * cos(z)) / (5.0 + r2);
    }
    if (id == 5) {
        return cos(2.0 * pi * (x + z)) * (1.0 - sqrt(r2));
    }
    if (id == 6) {
        return sin(r2);
    }
    0.0
}

fn variation(w, p, ctx) {
    let color = ctx.color;
    let preset_id = to_int(to_float(p.preset_id));
    let direct_color = to_int(to_float(p.direct_color));
    let color_mode = to_int(to_float(p.color_mode));
    let xmin_s = p.xmin_s;
    let dx = p.dx;
    let ymin_s = p.ymin_s;
    let dy = p.dy;
    let zmin_s = p.zmin_s;
    let dz = p.dz;
    let rand_u = rand();
    let rand_v = rand();
    let x = xmin_s + rand_u * dx;
    let z = zmin_s + rand_v * dz;
    let y = yplot3d_wf_formula(preset_id, x, z);
    if (direct_color > 0) {
        let c = color;
        if (color_mode == 1) {
            c = (x - xmin_s) / dx;
        } else if (color_mode == 2) {
            c = (y - ymin_s) / dy;
        } else if (color_mode == 4) {
            c = (x - xmin_s) / dx * (z - zmin_s) / dz;
        } else if (color_mode != 0) {
            c = (z - zmin_s) / dz;
        }
        color = clamp(c, 0.0, 1.0);
    }
    #{ z: complex(x, y), color: color }
}

fn variation3(v, p, ctx) {
    let color = ctx.color;
    let preset_id = to_int(to_float(p.preset_id));
    let direct_color = to_int(to_float(p.direct_color));
    let color_mode = to_int(to_float(p.color_mode));
    let xmin_s = p.xmin_s;
    let dx = p.dx;
    let ymin_s = p.ymin_s;
    let dy = p.dy;
    let zmin_s = p.zmin_s;
    let dz = p.dz;
    let rand_u = rand();
    let rand_v = rand();
    let x = xmin_s + rand_u * dx;
    let z = zmin_s + rand_v * dz;
    let y = yplot3d_wf_formula(preset_id, x, z);
    if (direct_color > 0) {
        let c = color;
        if (color_mode == 1) {
            c = (x - xmin_s) / dx;
        } else if (color_mode == 2) {
            c = (y - ymin_s) / dy;
        } else if (color_mode == 4) {
            c = (x - xmin_s) / dx * (z - zmin_s) / dz;
        } else if (color_mode != 0) {
            c = (z - zmin_s) / dz;
        }
        color = clamp(c, 0.0, 1.0);
    }
    #{ z: vec3(x, y, z), color: color }
}
