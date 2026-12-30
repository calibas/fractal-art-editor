/// Honest 4D jubiq — the julian2/Möbius chimera with the k-component
/// classic jubiQ drops carried through.
///
/// # Authors
/// - Brad Stefanov
/// - Xyrus02
/// - zephyrtronium
/// - Fractals for All
/// - Claude Fable 5

// Jubiq 4D, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    power: #{
        value: 1, min: -50, max: 50,
        caption: "Power",
        hint: "How many arms there are. 0 puts everything at the center.",
    },
    dist: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Distance",
        hint: "How the distance from the center is stretched.",
    },
    a: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "Transforms the result: how much X goes into X.",
    },
    b: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "Transforms the result: how much Y goes into X.",
    },
    c: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "C",
        hint: "Transforms the result: how much X goes into Y.",
    },
    d: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "D",
        hint: "Transforms the result: how much Y goes into Y.",
    },
    e: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "E",
        hint: "Transforms the result: moves it along X.",
    },
    f: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "F",
        hint: "Transforms the result: moves it along Y.",
    },
    qat: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QA t",
        hint: "Reshapes the picture: the plain part of A in (A·z + B) / (C·z + D).",
    },
    qax: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QA x",
        hint: "Reshapes the picture: the i part of A in (A·z + B) / (C·z + D).",
    },
    qay: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QA y",
        hint: "Reshapes the picture: the j part of A in (A·z + B) / (C·z + D).",
    },
    qaz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QA z",
        hint: "Reshapes the picture: the k part of A in (A·z + B) / (C·z + D).",
    },
    qbt: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QB t",
        hint: "Reshapes the picture: the plain part of B in (A·z + B) / (C·z + D).",
    },
    qbx: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QB x",
        hint: "Reshapes the picture: the i part of B in (A·z + B) / (C·z + D).",
    },
    qby: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QB y",
        hint: "Reshapes the picture: the j part of B in (A·z + B) / (C·z + D).",
    },
    qbz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QB z",
        hint: "Reshapes the picture: the k part of B in (A·z + B) / (C·z + D).",
    },
    qct: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QC t",
        hint: "Reshapes the picture: the plain part of C in (A·z + B) / (C·z + D).",
    },
    qcx: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QC x",
        hint: "Reshapes the picture: the i part of C in (A·z + B) / (C·z + D).",
    },
    qcy: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QC y",
        hint: "Reshapes the picture: the j part of C in (A·z + B) / (C·z + D).",
    },
    qcz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QC z",
        hint: "Reshapes the picture: the k part of C in (A·z + B) / (C·z + D).",
    },
    qdt: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "QD t",
        hint: "Reshapes the picture: the plain part of D in (A·z + B) / (C·z + D).",
    },
    qdx: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QD x",
        hint: "Reshapes the picture: the i part of D in (A·z + B) / (C·z + D).",
    },
    qdy: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QD y",
        hint: "Reshapes the picture: the j part of D in (A·z + B) / (C·z + D).",
    },
    qdz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "QD z",
        hint: "Reshapes the picture: the k part of D in (A·z + B) / (C·z + D).",
    },
    k_input: #{
        value: 1.0, min: 0.0, max: 1.0,
        caption: "K Input",
        hint: "How much the fourth dimension takes part. 0 is the ordinary version, 1 the full one; animate it to move between them.",
    },
};

const INFO = #{ title: "Jubiq 4D", name: "rhai_jubiq4d", category: "full_3d", phase: "any" };

fn prepare(p) {
    let power = to_float(p.power);
    let dist = p.dist;
    let safe_power = (if abs(power) < 1.0e-30 { 1.0e-30 } else { power });
    #{ abs_n: abs(power), cn: dist / safe_power * 0.5 }
}

fn variation(z, p) {
    let power = to_int(to_float(p.power));
    if (power == 0) {
        return complex(0.0, 0.0);
    }
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d_p = p.d;
    let ep = p.e;
    let fp = p.f;
    let qat = p.qat;
    let qax = p.qax;
    let qay = p.qay;
    let qaz = p.qaz;
    let qbt = p.qbt;
    let qbx = p.qbx;
    let qby = p.qby;
    let qbz = p.qbz;
    let qct = p.qct;
    let qcx = p.qcx;
    let qcy = p.qcy;
    let qcz = p.qcz;
    let qdt = p.qdt;
    let qdx = p.qdx;
    let qdy = p.qdy;
    let qdz = p.qdz;
    let abs_n = p.abs_n;
    let cn = p.cn;
    let two_pi = 6.28318530717959;
    let t2 = z.re;
    let x2 = z.im;
    let nt = qat * t2 - qax * x2 + qbt;
    let nx = qat * x2 + qax * t2 + qbx;
    let ny = qay * t2 + qaz * x2 + qby;
    let nz = qaz * t2 - qay * x2 + qbz;
    let dt = qct * t2 - qcx * x2 + qdt;
    let dx = qct * x2 + qcx * t2 + qdx;
    let dy = qcy * t2 + qcz * x2 + qdy;
    let dz = qcz * t2 - qcy * x2 + qdz;
    let denom = dt * dt + dx * dx + dy * dy + dz * dz;
    let safe_denom = (if denom < 1.0e-30 { 1.0e-30 } else { denom });
    let ni = 1.0 / safe_denom;
    let x = a * z.re + b * z.im + (nt * dt + nx * dx + ny * dy + nz * dz) * ni + ep;
    let y = c * z.re + d_p * z.im + (nx * dt - nt * dx - ny * dz + nz * dy) * ni + fp;
    let abs_ni = max(to_int(abs_n), 1);
    let pick = to_int(rand() * to_float(abs_ni));
    let safe_pow = (if abs(to_float(power)) < 1.0e-30 { 1.0e-30 } else { to_float(power) });
    let angle = (atan2(y, x) + two_pi * to_float(pick)) / safe_pow;
    let r = pow(max(1.0e-30, x * x + y * y), cn);
    complex(r * cos(angle), r * sin(angle))
}

fn variation3(v, p, ctx) {
    let w_out = 0.0;
    let power = to_int(to_float(p.power));
    if (power == 0) {
        w_out = ctx.w;
        return #{ z: vec3(0.0, 0.0, v.z), w: w_out };
    }
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d_p = p.d;
    let ep = p.e;
    let fp = p.f;
    let qat = p.qat;
    let qax = p.qax;
    let qay = p.qay;
    let qaz = p.qaz;
    let qbt = p.qbt;
    let qbx = p.qbx;
    let qby = p.qby;
    let qbz = p.qbz;
    let qct = p.qct;
    let qcx = p.qcx;
    let qcy = p.qcy;
    let qcz = p.qcz;
    let qdt = p.qdt;
    let qdx = p.qdx;
    let qdy = p.qdy;
    let qdz = p.qdz;
    let abs_n = p.abs_n;
    let cn = p.cn;
    let two_pi = 6.28318530717959;
    let k_in = p.k_input;
    let t2 = v.x;
    let x2 = v.y;
    let y2 = v.z;
    let z2 = ctx.w * k_in;
    let nt = qat * t2 - qax * x2 - qay * y2 - qaz * z2 + qbt;
    let nx = qat * x2 + qax * t2 + qay * z2 - qaz * y2 + qbx;
    let ny = qat * y2 - qax * z2 + qay * t2 + qaz * x2 + qby;
    let nz = qat * z2 + qax * y2 - qay * x2 + qaz * t2 + qbz;
    let dt = qct * t2 - qcx * x2 - qcy * y2 - qcz * z2 + qdt;
    let dx = qct * x2 + qcx * t2 + qcy * z2 - qcz * y2 + qdx;
    let dy = qct * y2 - qcx * z2 + qcy * t2 + qcz * x2 + qdy;
    let dz = qct * z2 + qcx * y2 - qcy * x2 + qcz * t2 + qdz;
    let denom = dt * dt + dx * dx + dy * dy + dz * dz;
    let safe_denom = (if denom < 1.0e-30 { 1.0e-30 } else { denom });
    let ni = 1.0 / safe_denom;
    let x = a * v.x + b * v.y + (nt * dt + nx * dx + ny * dy + nz * dz) * ni + ep;
    let y = c * v.x + d_p * v.y + (nx * dt - nt * dx - ny * dz + nz * dy) * ni + fp;
    let abs_ni = max(to_int(abs_n), 1);
    let pick = to_int(rand() * to_float(abs_ni));
    let safe_pow = (if abs(to_float(power)) < 1.0e-30 { 1.0e-30 } else { to_float(power) });
    let angle = (atan2(y, x) + two_pi * to_float(pick)) / safe_pow;
    let r = pow(max(1.0e-30, x * x + y * y), cn);
    let z_half = v.z * 0.5;
    let r2d = v.x * v.x + v.y * v.y;
    let r3d = sqrt(r2d + z_half * z_half);
    let safe_r3d = max(1.0e-30, r3d);
    let r2_inv = 1.0 / (sqrt(safe_r3d) * safe_r3d);
    let nz_term = (ny * dt - nt * dy - nz * dx + nx * dz) * ni;
    w_out = (nz * dt - nt * dz + ny * dx - nx * dy) * ni;
    #{ z: vec3(r * cos(angle), r * sin(angle), nz_term + r2_inv * z_half), w: w_out }
}
