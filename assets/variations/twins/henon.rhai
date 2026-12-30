/// Classic Hénon strange attractor — iteration of `(c − a·x² + y, b·x)`.
/// Maps trajectories onto the famous Hénon curve.
///
/// # Authors
/// - TyrantWave

// Henon, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "How strongly points are folded over.",
    },
    b: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "How much X moves points up or down.",
    },
    c: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "C",
        hint: "Moves the picture along X.",
    },
};

const INFO = #{ title: "Henon", name: "rhai_henon", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let a = p.a;
    let b = p.b;
    let c = p.c;
    complex(c - a * z.re * z.re + z.im, b * z.re)
}
