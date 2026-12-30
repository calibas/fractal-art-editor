/// Radially-falloff variant of `waves2` — applies the `waves2` per-axis
/// sine offsets (`sin(y·freqx)·scalex` on X, `sin(x·freqy)·scaley` on Y)
/// with a smooth radial falloff: full effect below the `null` radius, zero
/// above the `distance` radius, linearly interpolated in between.
///
/// # Authors
/// - Tatyana Zabanova
/// - Brad Stefanov

// Waves2 Radial, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    w2r_scalex: #{
        value: 0.1, min: -10.0, max: 10.0, free: true,
        caption: "Scale X",
        hint: "How high the waves are along X.",
    },
    w2r_scaley: #{
        value: 0.1, min: -10.0, max: 10.0, free: true,
        caption: "Scale Y",
        hint: "How high the waves are along Y.",
    },
    w2r_freqx: #{
        value: 7.0, min: -50.0, max: 50.0, free: true,
        caption: "Freq X",
        hint: "How closely the waves are packed along X.",
    },
    w2r_freqy: #{
        value: 13.0, min: -50.0, max: 50.0, free: true,
        caption: "Freq Y",
        hint: "How closely the waves are packed along Y.",
    },
    w2r_null: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Null",
        hint: "The full effect inside this distance from the center.",
    },
    w2r_distance: #{
        value: 10.0, min: -100.0, max: 100.0, free: true,
        caption: "Distance",
        hint: "No effect beyond this distance.",
    },
};

const INFO = #{ title: "Waves2 Radial", name: "rhai_waves2_radial", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let scalex = p.w2r_scalex;
    let scaley = p.w2r_scaley;
    let freqx = p.w2r_freqx;
    let freqy = p.w2r_freqy;
    let null_p = p.w2r_null;
    let distance = p.w2r_distance;
    let dist = sqrt(z.re * z.re + z.im * z.im);
    let denom = distance - null_p;
    let safe_denom = (if abs(denom) < 1.0e-30 { 1.0e-30 } else { denom });
    let factor = (if dist < distance { (dist - null_p) / safe_denom } else { 1.0 });
    factor = (if dist < null_p { 0.0 } else { factor });
    complex(z.re + factor * sin(z.im * freqx) * scalex, z.im + factor * sin(z.re * freqy) * scaley)
}
