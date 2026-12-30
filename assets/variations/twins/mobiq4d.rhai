/// Honest 4D quaternionic Möbius (GL(2,ℍ) on S⁴) — carries the
/// k-component classic mobiq drops.
///
/// # Authors
/// - zephyrtronium
/// - Brad Stefanov
/// - Fractals for All
/// - Claude Fable 5

// Mobiq 4D, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    qat: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "qa.t",
        hint: "Reshapes the picture: the first of the eight numbers in the formula's top half.",
    },
    qax: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qa.x",
        hint: "Reshapes the picture: the x part of A in (A·z + B) / (C·z + D).",
    },
    qay: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qa.y",
        hint: "Reshapes the picture: the y part of A in (A·z + B) / (C·z + D).",
    },
    qaz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qa.z",
        hint: "Reshapes the picture: the z part of A in (A·z + B) / (C·z + D).",
    },
    qbt: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qb.t",
        hint: "Moves the picture: the plain part of B in (A·z + B) / (C·z + D).",
    },
    qbx: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qb.x",
        hint: "Moves the picture: the x part of B in (A·z + B) / (C·z + D).",
    },
    qby: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qb.y",
        hint: "Moves the picture: the y part of B in (A·z + B) / (C·z + D).",
    },
    qbz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qb.z",
        hint: "Moves the picture: the z part of B in (A·z + B) / (C·z + D).",
    },
    qct: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qc.t",
        hint: "Bends the picture: the plain part of C in (A·z + B) / (C·z + D).",
    },
    qcx: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qc.x",
        hint: "Bends the picture: the x part of C in (A·z + B) / (C·z + D).",
    },
    qcy: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qc.y",
        hint: "Bends the picture: the y part of C in (A·z + B) / (C·z + D).",
    },
    qcz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qc.z",
        hint: "Bends the picture: the z part of C in (A·z + B) / (C·z + D).",
    },
    qdt: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "qd.t",
        hint: "Reshapes the picture: the plain part of D in (A·z + B) / (C·z + D).",
    },
    qdx: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qd.x",
        hint: "Reshapes the picture: the x part of D in (A·z + B) / (C·z + D).",
    },
    qdy: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qd.y",
        hint: "Reshapes the picture: the y part of D in (A·z + B) / (C·z + D).",
    },
    qdz: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "qd.z",
        hint: "Reshapes the picture: the z part of D in (A·z + B) / (C·z + D).",
    },
    k_input: #{
        value: 1.0, min: 0.0, max: 1.0,
        caption: "K Input",
        hint: "How much the fourth dimension takes part. 0 is the ordinary version, 1 the full, crisper one; animate it to move between them.",
    },
};

const INFO = #{ title: "Mobiq 4D", name: "rhai_mobiq4d", category: "full_3d", phase: "any" };

fn variation(z, p) {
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
    let tx = z.re;
    let xx = z.im;
    let nt = qat * tx - qax * xx + qbt;
    let nx = qat * xx + qax * tx + qbx;
    let ny = qat * 0.0 + qay * tx + qaz * xx + qby;
    let nz = qaz * tx - qay * xx + qbz;
    let dt = qct * tx - qcx * xx + qdt;
    let dx = qct * xx + qcx * tx + qdx;
    let dy = qcy * tx + qcz * xx + qdy;
    let dz = qcz * tx - qcy * xx + qdz;
    let denom = max(1.0e-30, dt * dt + dx * dx + dy * dy + dz * dz);
    let ni = 1.0 / denom;
    complex((nt * dt + nx * dx + ny * dy + nz * dz) * ni, (nx * dt - nt * dx - ny * dz + nz * dy) * ni)
}

fn variation3(v, p, ctx) {
    let w_out = 0.0;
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
    let tx = v.x;
    let xx = v.y;
    let yy = v.z;
    let k_in = p.k_input;
    let zz = ctx.w * k_in;
    let nt = qat * tx - qax * xx - qay * yy - qaz * zz + qbt;
    let nx = qat * xx + qax * tx + qay * zz - qaz * yy + qbx;
    let ny = qat * yy - qax * zz + qay * tx + qaz * xx + qby;
    let nz = qat * zz + qax * yy - qay * xx + qaz * tx + qbz;
    let dt = qct * tx - qcx * xx - qcy * yy - qcz * zz + qdt;
    let dx = qct * xx + qcx * tx + qcy * zz - qcz * yy + qdx;
    let dy = qct * yy - qcx * zz + qcy * tx + qcz * xx + qdy;
    let dz = qct * zz + qcx * yy - qcy * xx + qcz * tx + qdz;
    let denom = max(1.0e-30, dt * dt + dx * dx + dy * dy + dz * dz);
    let ni = 1.0 / denom;
    w_out = (nz * dt - nt * dz + ny * dx - nx * dy) * ni;
    #{ z: vec3((nt * dt + nx * dx + ny * dy + nz * dz) * ni, (nx * dt - nt * dx - ny * dz + nz * dy) * ni, (ny * dt - nt * dy - nz * dx + nx * dz) * ni), w: w_out }
}
