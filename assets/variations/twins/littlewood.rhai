/// Littlewood-polynomial IFS attractor A(λ) of the pair z ↦ (z±1)/λ
/// (Barnsley–Harrington).
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Littlewood, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    lambda_re: #{
        value: 1.0, min: -3.0, max: 3.0, free: true,
        caption: "Lambda re",
        hint: "Reshapes the fractal: the real part of λ. The farther λ is from 0, the smaller and more scattered the pieces.",
    },
    lambda_im: #{
        value: 1.0, min: -3.0, max: 3.0, free: true,
        caption: "Lambda im",
        hint: "Reshapes the fractal: the imaginary part of λ.",
    },
    coeffs: #{
        value: 0, choices: ["±1 (Littlewood)", "0, ±1 (Borwein)", "±1, ±i (Gaussian)"],
        caption: "Coefficients",
        hint: "How many copies the fractal is made of: two, three or four. Four gives it a square symmetry.",
    },
    w1: #{
        value: 1.0, min: 0.0, max: 1.0,
        caption: "Digit 1",
        hint: "How often the first copy is taken. Uneven weights light the fractal unevenly; 0 removes a copy.",
    },
    w2: #{
        value: 1.0, min: 0.0, max: 1.0,
        caption: "Digit 2",
        hint: "How often the second copy is taken.",
    },
    w3: #{
        value: 1.0, min: 0.0, max: 1.0,
        caption: "Digit 3",
        hint: "How often the third copy is taken. For the sets of three and four.",
    },
    w4: #{
        value: 1.0, min: 0.0, max: 1.0,
        caption: "Digit 4",
        hint: "How often the fourth copy is taken. For the set of four.",
    },
    dc_mode: #{
        value: 0, choices: ["Off", "Branch", "Branch Blend"],
        caption: "Color Mode",
        hint: "What colors the fractal. Needs the transform's Direct Color above 0.\nBranch: The copy just taken.\nBranch Blend: The last few copies, for the classic two-tone dragon.",
    },
    dc_scale: #{
        value: 1.0, min: 0.1, max: 8.0,
        caption: "Color Scale",
        hint: "How far apart the colors are.",
    },
    color_speed: #{
        value: 0.3, min: 0.01, max: 1.0,
        caption: "Color Speed",
        hint: "How fast the colors change. Low colors large pieces; high colors fine detail. For Branch Blend.",
    },
};

const INFO = #{ title: "Littlewood", name: "rhai_littlewood", category: "advanced_2d", z: "preserve_z" };

fn init(p) {
    #{ creg: 0.0 }
}

fn cmul(a, b) {
    complex(a.re * b.re - a.im * b.im, a.re * b.im + a.im * b.re)
}

fn cconj(a) {
    complex(a.re, -a.im)
}

fn cmag2(a) {
    a.re * a.re + a.im * a.im
}

fn cdiv(a, b) {
    let denom = cmag2(b);
    let safe_denom = (if denom < 1.0e-30 { 1.0e-30 } else { denom });
    cmul(a, cconj(b)) / safe_denom
}

fn lw_digit(dset, k) {
    if (dset == u32(1)) {
        if (k == u32(0)) {
            return complex(1.0, 0.0);
        }
        if (k == u32(1)) {
            return complex(-1.0, 0.0);
        }
        return complex(0.0, 0.0);
    }
    if (dset == u32(2)) {
        if (k == u32(0)) {
            return complex(1.0, 0.0);
        }
        if (k == u32(1)) {
            return complex(-1.0, 0.0);
        }
        if (k == u32(2)) {
            return complex(0.0, 1.0);
        }
        return complex(0.0, -1.0);
    }
    if (k == u32(0)) {
        return complex(1.0, 0.0);
    }
    complex(-1.0, 0.0)
}

fn lw_pick(r, w1, w2, w3, w4, cnt) {
    let tot = w1 + w2;
    if (cnt >= u32(3)) {
        tot = tot + w3;
    }
    if (cnt >= u32(4)) {
        tot = tot + w4;
    }
    let x = r * max(1.0e-9, tot);
    if (x < w1) {
        return u32(0);
    }
    if (x < w1 + w2) {
        return u32(1);
    }
    if (cnt >= u32(4) && x >= w1 + w2 + w3) {
        return u32(3);
    }
    u32(2)
}

fn variation(z, p, ctx) {
    let color = ctx.color;
    let lam = complex(p.lambda_re, p.lambda_im);
    let dset = u32(to_float(p.coeffs));
    let w1 = p.w1;
    let w2 = p.w2;
    let w3 = p.w3;
    let w4 = p.w4;
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let cspeed = p.color_speed;
    let cnt = u32(2);
    if (dset == u32(1)) {
        cnt = u32(3);
    } else if (dset == u32(2)) {
        cnt = u32(4);
    }
    let k = lw_pick(rand(), w1, w2, w3, w4, cnt);
    let out = cdiv(z + lw_digit(dset, k), lam);
    if (dc_mode == u32(1)) {
        color = fract((to_float(k) + 0.5) / to_float(cnt) * dc_scale);
    } else if (dc_mode == u32(2)) {
        let creg = this.creg;
        creg = mix(creg, (to_float(k) + 0.5) / to_float(cnt), cspeed);
        this.creg = creg;
        color = fract(creg * dc_scale);
    }
    #{ z: out, color: color }
}

fn variation3(v, p, ctx) {
    let color = ctx.color;
    let lam = complex(p.lambda_re, p.lambda_im);
    let dset = u32(to_float(p.coeffs));
    let w1 = p.w1;
    let w2 = p.w2;
    let w3 = p.w3;
    let w4 = p.w4;
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let cspeed = p.color_speed;
    let cnt = u32(2);
    if (dset == u32(1)) {
        cnt = u32(3);
    } else if (dset == u32(2)) {
        cnt = u32(4);
    }
    let k = lw_pick(rand(), w1, w2, w3, w4, cnt);
    let out = cdiv(complex(v.x, v.y) + lw_digit(dset, k), lam);
    if (dc_mode == u32(1)) {
        color = fract((to_float(k) + 0.5) / to_float(cnt) * dc_scale);
    } else if (dc_mode == u32(2)) {
        let creg = this.creg;
        creg = mix(creg, (to_float(k) + 0.5) / to_float(cnt), cspeed);
        this.creg = creg;
        color = fract(creg * dc_scale);
    }
    #{ z: vec3(out.re, out.im, v.z), color: color }
}
