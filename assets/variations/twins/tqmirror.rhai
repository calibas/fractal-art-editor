/// Quadrant-based fold-mirror — dispatches to one of four behaviors based
/// on the input's position relative to per-axis thresholds: swap-or-pass on
/// the outer boundary (controlled by `type`), additive shift in the third
/// quadrant, scaled diagonal-mirror in a central region, or identity
/// elsewhere. The variation weight is used both as a comparison threshold
/// and an additive offset, so output can change shape qualitatively as
/// weight changes sign.
///
/// # Authors
/// - chronologicaldot
/// - Brad Stefanov

// TQ Mirror, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "How large the mirrored region is.",
    },
    b: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "Moves the right edge of the middle region.",
    },
    c: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "C",
        hint: "Moves the top edge of the middle region.",
    },
    d: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "D",
        hint: "Moves the outer edge along X.",
    },
    e: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "E",
        hint: "Moves the outer edge along Y.",
    },
    f: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "F",
        hint: "Moves one quarter of the picture along X.",
    },
    g: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "G",
        hint: "Moves one quarter of the picture along Y.",
    },
    h: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "H",
        hint: "The size of the mirrored middle.",
    },
    type: #{
        value: false,
        caption: "Type",
        hint: "On keeps X and Y; Off swaps them.",
    },
};

const INFO = #{ title: "TQ Mirror", name: "rhai_tqmirror", category: "advanced_2d", phase: "any" };

fn variation(z, p, ctx) {
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d = p.d;
    let e = p.e;
    let f = p.f;
    let g = p.g;
    let h = p.h;
    let type_p = to_float(p.type);
    let w = ctx.weight;
    let inv_w = 1.0 / (if abs(w) < 1.0e-30 { 1.0e-30 } else { w });
    let fx = 0.0;
    let fy = 0.0;
    if (d + z.re < 0.0 || e + z.im < 0.0) {
        if (type_p != 0.0) {
            fx = z.re;
            fy = z.im;
        } else {
            fx = z.im;
            fy = z.re;
        }
    } else if (z.re < 0.0 && z.im < 0.0) {
        fx = z.re + w * f;
        fy = z.im + w * g;
    } else if (z.re < w && z.im < a && z.re + b > 0.0 && z.im + c > 0.0) {
        fx = -z.im * h;
        fy = -z.re * h;
    } else {
        fx = z.re;
        fy = z.im;
    }
    complex(fx * inv_w, fy * inv_w)
}
