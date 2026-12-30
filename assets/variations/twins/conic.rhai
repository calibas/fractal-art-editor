/// Conic-section sampler — emits `r · (x, y)` where `r = w · (rand − holes)
/// · eccentricity / (1 + ecc · x/s) / s` and `s = sqrt(x²+y²)`. The `1/(1 +
/// ecc·cos θ)` term is the standard polar equation of a conic section.
///
/// # Authors
/// - cyberxaos

// Conic, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    eccentricity: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Eccentricity",
        hint: "The shape of the curve: 0 is a circle, 1 a parabola, above 1 a hyperbola.",
    },
    holes: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Holes",
        hint: "How many gaps the pattern has. Larger is sparser.",
    },
};

const INFO = #{ title: "Conic", name: "rhai_conic", category: "advanced_2d", phase: "any" };

fn variation(z, p, ctx) {
    let ecc = p.eccentricity;
    let holes = p.holes;
    let w = ctx.weight;
    let inv_w = 1.0 / (if abs(w) < 1.0e-30 { 1.0e-30 } else { w });
    let s = sqrt(z.re * z.re + z.im * z.im) + 1.0e-30;
    let ct = z.re / s;
    let denom_a = 1.0 + ecc * ct;
    let safe_denom = (if abs(denom_a) < 1.0e-30 { 1.0e-30 } else { denom_a });
    let r = w * (rand() - holes) * ecc / safe_denom / s;
    complex(r * z.re * inv_w, r * z.im * inv_w)
}
