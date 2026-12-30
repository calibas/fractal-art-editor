/// Möbius transformation in the complex plane — `(Az + B) / (Cz + D)`. The
/// eight real/imaginary coefficients (A, B, C, D) control the conformal
/// warping; classic hyperbolic-geometry effect.
/// 
/// # Authors
/// - eralex61

// Mobius, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    re_a: #{
        value: 0.1, min: -1.0, max: 1.0, free: true,
        caption: "Re A",
        hint: "Reshapes the picture: the real part of A in (A·z + B) / (C·z + D).",
    },
    im_a: #{
        value: 0.2, min: -1.0, max: 1.0, free: true,
        caption: "Im A",
        hint: "Reshapes the picture: the imaginary part of A in (A·z + B) / (C·z + D).",
    },
    re_b: #{
        value: 0.2, min: -1.0, max: 1.0, free: true,
        caption: "Re B",
        hint: "Moves the picture along X: the real part of B in (A·z + B) / (C·z + D).",
    },
    im_b: #{
        value: -0.12, min: -1.0, max: 1.0, free: true,
        caption: "Im B",
        hint: "Moves the picture along Y: the imaginary part of B in (A·z + B) / (C·z + D).",
    },
    re_c: #{
        value: -0.15, min: -1.0, max: 1.0, free: true,
        caption: "Re C",
        hint: "Bends the picture along X: the real part of C in (A·z + B) / (C·z + D).",
    },
    im_c: #{
        value: -0.15, min: -1.0, max: 1.0, free: true,
        caption: "Im C",
        hint: "Bends the picture along Y: the imaginary part of C in (A·z + B) / (C·z + D).",
    },
    re_d: #{
        value: 0.21, min: -1.0, max: 1.0, free: true,
        caption: "Re D",
        hint: "Reshapes the picture: the real part of D in (A·z + B) / (C·z + D).",
    },
    im_d: #{
        value: 0.1, min: -1.0, max: 1.0, free: true,
        caption: "Im D",
        hint: "Reshapes the picture: the imaginary part of D in (A·z + B) / (C·z + D).",
    },
};

const INFO = #{ title: "Mobius", name: "rhai_mobius", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let re_a = p.re_a;
    let im_a = p.im_a;
    let re_b = p.re_b;
    let im_b = p.im_b;
    let re_c = p.re_c;
    let im_c = p.im_c;
    let re_d = p.re_d;
    let im_d = p.im_d;
    let re_u = re_a * z.re - im_a * z.im + re_b;
    let im_u = re_a * z.im + im_a * z.re + im_b;
    let re_v = re_c * z.re - im_c * z.im + re_d;
    let im_v = re_c * z.im + im_c * z.re + im_d;
    let v_denom = re_v * re_v + im_v * im_v + 1.0e-10;
    complex((re_u * re_v + im_u * im_v) / v_denom, (im_u * re_v - re_u * im_v) / v_denom)
}
