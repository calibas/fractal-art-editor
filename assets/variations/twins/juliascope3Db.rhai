/// 3D extension of [`JULIASCOPE`] with Brad Stefanov's added Z-warp
/// controls. Inherits the kaleidoscope's mirror-branch dispatch
/// (random branch index ∈ [0, |power|), sign of the angle flipped
/// on odd branches) but layers a configurable Z output on top:
///   - `za`, `zb` rescale X² and Y² in the 2D radius term;
///   - `warp` offsets the input Z before participating;
///   - `zamount`, `zdist` scale the radial Z power (`pow(r2d + z²,
///     cPower × zdist)`);
///   - `mode = 1` multiplies the Z output by `sin(wave1) × cos(wave2)`
///     for a per-iteration depth ripple;
///   - `type = 1` switches the XY radial power to use the full 3D
///     length `sqrt(x²+y²+z²)` instead of just `sqrt(x²+y²)`.
///
/// `power` is intentionally unconstrained; values close to 0 NaN
/// the trig branch, so the body guards with `abs_power = max(|int
/// power|, 1)` for the random pick and an `|power| < EPS` early-out.
///
/// # Authors
/// - Brad Stefanov
/// - Scott Draves

// JuliaScope 3Db, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    power: #{
        value: 3, min: -20, max: 20, free: true,
        caption: "Power",
        hint: "How many mirror images there are. Negative values turn the other way; 0 turns it off.",
    },
    dist: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Distance",
        hint: "How the distance from the center is stretched.",
    },
    type: #{
        value: false,
        caption: "Type",
        hint: "Uses the distance in 3D instead of 2D. It changes X and Y only.",
    },
    warp: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Warp",
        hint: "Moves the picture along Z before it is bent.",
    },
    za: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "za",
        hint: "How much X counts in the distance used for Z.",
    },
    zb: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "zb",
        hint: "How much Y counts in the distance used for Z.",
    },
    zamount: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Z Amount",
        hint: "How strong the effect is along Z.",
    },
    zdist: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Z Distance",
        hint: "How quickly Z grows away from the center.",
    },
    mode: #{
        value: false,
        caption: "Mode",
        hint: "Lets Wave 1 and Wave 2 change the depth.",
    },
    wave1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Wave 1",
        hint: "Changes the depth in a wave. For Mode on.",
    },
    wave2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Wave 2",
        hint: "Changes the depth in a wave. For Mode on.",
    },
};

const INFO = #{ title: "JuliaScope 3Db", name: "rhai_juliascope3db", category: "full_3d", phase: "any" };

fn variation(z, p) {
    let PI = 3.14159265359;
    let power = to_float(p.power);
    let dist = p.dist;
    if (abs(power) < 1.0e-6) {
        return complex(0.0, 0.0);
    }
    let c_power = dist / power * 0.5;
    let abs_power = max(to_int(abs(power)), 1);
    let rnd = to_int(rand() * to_float(abs_power));
    let theta = atan2(z.im, z.re);
    let a = (if (rnd & 1) == 0 { (2.0 * PI() * to_float(rnd) + theta) / power } else { (2.0 * PI() * to_float(rnd) - theta) / power });
    let r2 = z.re * z.re + z.im * z.im;
    let r = pow(r2, c_power);
    complex(r * cos(a), r * sin(a))
}

fn variation3(v, p) {
    let PI = 3.14159265359;
    let power = to_float(p.power);
    let dist = p.dist;
    let type_ = to_int(to_float(p.type));
    let warp = p.warp;
    let za = p.za;
    let zb = p.zb;
    let zamount = p.zamount;
    let zdist = p.zdist;
    let mode = to_int(to_float(p.mode));
    let wave1 = p.wave1;
    let wave2 = p.wave2;
    if (abs(power) < 1.0e-6) {
        return vec3(0.0, 0.0, 0.0);
    }
    let c_power = dist / power * 0.5;
    let abs_power = max(to_int(abs(power)), 1);
    let abs_power_f = to_float(abs_power);
    let z = v.z / abs_power_f + warp;
    let r2d = v.x * v.x * za + v.y * v.y * zb;
    let rz = zamount * pow(max(1.0e-30, r2d + z * z), c_power * zdist);
    let rnd = to_int(rand() * abs_power_f);
    let theta = atan2(v.y, v.x);
    let a = (if (rnd & 1) == 0 { (2.0 * PI() * to_float(rnd) + theta) / power } else { (2.0 * PI() * to_float(rnd) - theta) / power });
    let xy2 = v.x * v.x + v.y * v.y;
    let r2 = (if type_ != 0 { xy2 + v.z * v.z } else { xy2 });
    let r = pow(max(1.0e-30, r2), c_power);
    let z_factor = (if mode != 0 { sin(wave1) * cos(wave2) } else { 1.0 });
    vec3(r * cos(a), r * sin(a), rz * z * z_factor)
}
