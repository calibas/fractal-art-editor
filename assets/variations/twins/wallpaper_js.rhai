/// Random Mira/identity blend — with 50% probability applies a Mira-style
/// sqrt warp `(y − sign(trunc x) · sqrt|b·x − c|, a − x)`; otherwise passes
/// through. Produces wallpaper-like tiling patterns based on Paul Bourke's
/// wallpaper attractor.
///
/// # Authors
/// - Jesus Sosa

// Wallpaper (JS), the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: 1.156, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "Spreads the pattern out. Small changes can make a new picture.",
    },
    b: #{
        value: -0.28, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "Changes the size of the pattern's cells. Small changes can make a new picture.",
    },
    c: #{
        value: 21.288, min: -100.0, max: 100.0, free: true,
        caption: "C",
        hint: "Shifts the pattern's folds. Small changes can make a new picture.",
    },
};

const INFO = #{ title: "Wallpaper (JS)", name: "rhai_wallpaper_js", category: "advanced_2d", phase: "any" };

fn wallpaper_signum(v) {
    if (v < 0.0) {
        return -1.0;
    }
    if (v > 0.0) {
        return 1.0;
    }
    0.0
}

fn variation(z, p, ctx) {
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let w = ctx.weight;
    let inv_w = 1.0 / (if abs(w) < 1.0e-30 { 1.0e-30 } else { w });
    if (rand() < 0.5) {
        let trunc_x = to_float(trunc(z.re));
        let s = wallpaper_signum(trunc_x);
        let nx = z.im - s * sqrt(abs(b * z.re - c));
        let ny = a - z.re;
        return complex(nx * inv_w, ny * inv_w);
    }
    complex(z.re * inv_w, z.im * inv_w)
}
