/// Clifford strange attractor — iterates `(sin(a·y) + c·cos(a·x), sin(b·x)
/// + d·cos(b·y))`. Classic 4-parameter chaotic attractor with
/// characteristic Lissajous-like curves and folds. From Paul Bourke's
/// collection.
///
/// # Authors
/// - Jesus Sosa

// Clifford (JS), the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: -1.4, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "Reshapes the attractor along Y. Small changes can make a new picture.",
    },
    b: #{
        value: 1.6, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "Reshapes the attractor along X. Small changes can make a new picture.",
    },
    c: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "C",
        hint: "Reshapes the attractor along X. Small changes can make a new picture.",
    },
    d: #{
        value: 0.7, min: -10.0, max: 10.0, free: true,
        caption: "D",
        hint: "Reshapes the attractor along Y. Small changes can make a new picture.",
    },
};

const INFO = #{ title: "Clifford (JS)", name: "rhai_clifford_js", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d = p.d;
    let x = sin(a * z.im) + c * cos(a * z.re);
    let y = sin(b * z.re) + d * cos(b * z.im);
    complex(x, y)
}
