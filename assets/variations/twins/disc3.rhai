/// Disc-style warp with 8 tunable knobs — computes a per-axis-weighted
/// radial argument `rPI = π · sqrt(x²·d·e + y²·f·g)`, then emits
/// `(sin(rPI)·a, cos(rPI)·b)` scaled by `atan2(y,x)/π · c · h`. The 8
/// parameters give independent control over the X/Y radial weights, the
/// sin/cos amplitudes, and the overall output scale.
///
/// # Authors
/// - Brad Stefanov

// Disc 3, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "How strong the waves are along X.",
    },
    b: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "How strong the waves are along Y.",
    },
    c: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "C",
        hint: "How strongly points turn.",
    },
    d: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "D",
        hint: "How much X counts in the shape, together with E.",
    },
    e: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "E",
        hint: "How much X counts in the shape, together with D.",
    },
    f: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "F",
        hint: "How much Y counts in the shape, together with G.",
    },
    g: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "G",
        hint: "How much Y counts in the shape, together with F.",
    },
    h: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "H",
        hint: "The size of the picture.",
    },
};

const INFO = #{ title: "Disc 3", name: "rhai_disc3", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d = p.d;
    let e = p.e;
    let f = p.f;
    let g = p.g;
    let h = p.h;
    let pi = 3.14159265358979;
    let inv_pi = 0.3183098861837907;
    let r_pi = pi * sqrt(max(0.0, z.re * d * z.re * e + z.im * f * z.im * g));
    let sinr = sin(r_pi) * a;
    let cosr = cos(r_pi) * b;
    let r = atan2(z.im, z.re) * inv_pi * c;
    complex(sinr * h * r, cosr * h * r)
}
