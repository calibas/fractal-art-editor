/// 4D quaternion Julia-N map q' = qⁿ + c.
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Quaternion Julia (N), the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    cx: #{
        value: -0.2, min: -2.0, max: 2.0,
        caption: "Constant X",
        hint: "Reshapes the Julia set: the x part of its number c.",
    },
    cy: #{
        value: 0.4, min: -2.0, max: 2.0,
        caption: "Constant Y",
        hint: "Reshapes the Julia set: the y part of its number c.",
    },
    cz: #{
        value: 0.0, min: -2.0, max: 2.0,
        caption: "Constant Z",
        hint: "Reshapes the Julia set: the z part of its number c. 3D only.",
    },
    cw: #{
        value: 0.0, min: -2.0, max: 2.0,
        caption: "Constant W",
        hint: "Reshapes the Julia set in the fourth dimension: the plain part of its number c. 3D only.",
    },
    power: #{
        value: 2, min: -16, max: 16,
        caption: "Power (N)",
        hint: "The power in the formula: 2 is the classic. It also sets how many arms the shape has.",
    },
    dist: #{
        value: 1.0, min: -4.0, max: 4.0, free: true,
        caption: "Distance",
        hint: "How the distance from the center is stretched. 1 is the true Julia set. For Inverse only.",
    },
    projection: #{
        value: 0, min: 0, max: 2, free: true,
        caption: "Projection",
        hint: "How four dimensions become three: 0 leaves W out, 1 shows it as Z, 2 as perspective. Each gives a different shape.",
    },
    inverse: #{
        value: 0, min: 0, max: 1, free: true,
        caption: "Inverse (Julia set)",
        hint: "1 draws the true Julia set; use it with a plain transform of weight 1. 0 runs the formula forward, which gives another shape.",
    },
    w_color: #{
        value: 0.0, min: 0.0, max: 8.0,
        caption: "Color by W",
        hint: "Colors by the fourth dimension. 0 is off. Needs the transform's Direct Color above 0.",
    },
    w_bright: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Brightness by W",
        hint: "Brightens or darkens by the fourth dimension. 0 is off. 3D only. Needs the transform's Direct Color above 0.",
    },
    w_sat: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Saturation by W",
        hint: "Makes colors stronger or grayer by the fourth dimension. 0 is off. 3D only. Needs the transform's Direct Color above 0.",
    },
};

const INFO = #{ title: "Quaternion Julia (N)", name: "rhai_quaternion_julia", category: "advanced_2d" };

fn srgb_to_linear(c) {
    let t1 = max(c, vec3(0.0, 0.0, 0.0));
    let t2 = vec3(2.2, 2.2, 2.2);
    vec3(pow(t1.x, t2.x), pow(t1.y, t2.y), pow(t1.z, t2.z))
}

fn qjulia_qpow(q, n) {
    let mag = sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w) + 1.0e-12;
    let rad = pow(mag, n);
    let ang = acos(clamp(q.w / mag, -1.0, 1.0)) * n;
    let vlen = length(vec3(q.x, q.y, q.z));
    let nhat = (if vlen > 1.0e-9 { vec3(q.x, q.y, q.z) / vlen } else { vec3(1.0, 0.0, 0.0) });
    let t1 = rad * sin(ang) * nhat;
    vec4(t1.x, t1.y, t1.z, rad * cos(ang))
}

fn qjulia_qroot(q, n, branch, dist) {
    let mag = sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w) + 1.0e-12;
    let rad = pow(mag, dist / n);
    let ang = (acos(clamp(q.w / mag, -1.0, 1.0)) + branch * 6.28318530718) / n;
    let vlen = length(vec3(q.x, q.y, q.z));
    let nhat = (if vlen > 1.0e-9 { vec3(q.x, q.y, q.z) / vlen } else { vec3(1.0, 0.0, 0.0) });
    let t1 = rad * sin(ang) * nhat;
    vec4(t1.x, t1.y, t1.z, rad * cos(ang))
}

fn variation(z, p, ctx) {
    let color = ctx.color;
    let rgb = ctx.rgb;
    let cx = p.cx;
    let cy = p.cy;
    let n = to_float(p.power);
    let dist = p.dist;
    let safe_n = (if abs(n) < 1.0e-6 { 1.0e-6 } else { n });
    let out = complex(0.0, 0.0);
    if (to_float(p.inverse) > 0.5) {
        let d = z - complex(cx, cy);
        let branch = to_float(floor(rand() * max(1.0, abs(n))));
        let theta = (atan2(d.im, d.re) + branch * 6.28318530718) / safe_n;
        out = pow(d.abs(), dist / safe_n) * complex(cos(theta), sin(theta));
    } else {
        let theta = atan2(z.im, z.re) * n;
        out = pow(z.abs(), n) * complex(cos(theta), sin(theta)) + complex(cx, cy);
    }
    let wcol = p.w_color;
    if (wcol > 1.0e-6) {
        color = fract(out.abs() * wcol);
    }
    #{ z: out, color: color, rgb: rgb }
}

fn variation3(v, p, ctx) {
    let color = ctx.color;
    let rgb_v = ctx.rgb;
    let w_out = 0.0;
    let result = vec3(0.0, 0.0, 0.0);
    let q = vec4(v.x, v.y, v.z, ctx.w);
    let c = vec4(p.cx, p.cy, p.cz, p.cw);
    let n = to_float(p.power);
    let dist = p.dist;
    let safe_n = (if abs(n) < 1.0e-6 { 1.0e-6 } else { n });
    let r = vec4(0.0, 0.0, 0.0, 0.0);
    if (to_float(p.inverse) > 0.5) {
        let branch = to_float(floor(rand() * max(1.0, abs(n))));
        r = qjulia_qroot(q - c, safe_n, branch, dist);
    } else {
        r = qjulia_qpow(q, n) + c;
    }
    let wcol = p.w_color;
    if (wcol > 1.0e-6) {
        color = fract(r.w * wcol);
    }
    let wb = p.w_bright;
    let ws = p.w_sat;
    if (abs(wb) > 1.0e-6 || abs(ws) > 1.0e-6) {
        let srgb = palette_srgb(clamp(color, 0.0, 1.0));
        let col = srgb_to_linear(srgb) * clamp(1.0 + wb * r.w, 0.0, 4.0);
        let luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
        col = mix(vec3(luma, luma, luma), col, clamp(1.0 + ws * r.w, 0.0, 2.0));
        rgb_v = col;
    }
    let mode = u32(to_float(p.projection) + 0.5);
    let t2 = (mode);
    if t2 == u32(1) {
        w_out = r.z;
        result = vec3(r.x, r.y, r.w);
    } else if t2 == u32(2) {
        w_out = r.w;
        let denom = 1.0 - r.w;
        let safe = (if abs(denom) < 1.0e-3 { 1.0e-3 } else { denom });
        result = vec3(r.x, r.y, r.z) / safe;
    } else {
        w_out = r.w;
        result = vec3(r.x, r.y, r.z);
    }
    #{ z: result, color: color, rgb: rgb_v, w: w_out }
}
