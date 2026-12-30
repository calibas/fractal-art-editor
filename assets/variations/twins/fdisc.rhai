/// Fractal disc — combines an inverse-radius cosine wave `cos(2π / (r +
/// ashift) + xshift)`, an angular term `(atan2(y,x)/π + rshift) / 2`, and
/// four blending weights. Each `term_i` controls a different contribution
/// to the output (pure-prx, x-scaled-prx, x-scaled-pr, pass-through),
/// producing rich layered disc patterns.
///
/// # Authors
/// - CozyG

// F-Disc, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    ashift: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "A shift",
        hint: "Opens or closes the middle.",
    },
    rshift: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "R shift",
        hint: "Turns the pattern.",
    },
    xshift: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "X shift",
        hint: "Shifts the waves along X.",
    },
    yshift: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "Y shift",
        hint: "Shifts the waves along Y.",
    },
    term1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Term 1",
        hint: "How much the plain waves count.",
    },
    term2: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Term 2",
        hint: "How much the waves count when they also grow with X and Y.",
    },
    term3: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Term 3",
        hint: "How much the distance from the center counts.",
    },
    term4: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Term 4",
        hint: "How much of the original picture comes through.",
    },
};

const INFO = #{ title: "F-Disc", name: "rhai_fdisc", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let ashift = p.ashift;
    let rshift = p.rshift;
    let xshift = p.xshift;
    let yshift = p.yshift;
    let term1 = p.term1;
    let term2 = p.term2;
    let term3 = p.term3;
    let term4 = p.term4;
    let two_pi = 6.28318530717959;
    let inv_pi = 0.31830988618379;
    let s = sqrt(z.re * z.re + z.im * z.im) + 1.0e-30;
    let afactor = two_pi / (s + ashift);
    let r = (atan2(z.im, z.re) * inv_pi + rshift) * 0.5;
    let xfactor = cos(afactor + xshift);
    let yfactor = sin(afactor + yshift);
    let pr = r;
    let prx = pr * xfactor;
    let pry = pr * yfactor;
    let fx = term1 * prx + term2 * z.re * prx + term3 * z.re * pr + term4 * z.re;
    let fy = term1 * pry + term2 * z.im * pry + term3 * z.im * pr + term4 * z.im;
    complex(fx, fy)
}
