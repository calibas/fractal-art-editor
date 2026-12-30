/// Johnny Svensson attractor — iterates `(d·sin(a·x) − sin(b·y), c·cos(a·x)
/// + cos(b·y))`. 4-parameter strange attractor from Paul Bourke's
/// collection.
///
/// # Authors
/// - Jesus Sosa

// Svensson (JS), the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: 1.4, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "How many folds there are along X. Small changes can make a new picture.",
    },
    b: #{
        value: 1.56, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "How many folds there are along Y. Small changes can make a new picture.",
    },
    c: #{
        value: 1.4, min: -10.0, max: 10.0, free: true,
        caption: "C",
        hint: "Reshapes the attractor along Y. Small changes can make a new picture.",
    },
    d: #{
        value: -6.56, min: -10.0, max: 10.0, free: true,
        caption: "D",
        hint: "Reshapes the attractor along X. Small changes can make a new picture.",
    },
};

const INFO = #{ title: "Svensson (JS)", name: "rhai_svensson_js", category: "advanced_2d", phase: "any", replace: true };

fn variation(z, p) {
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d = p.d;
    let x = d * sin(a * z.re) - sin(b * z.im);
    let y = c * cos(a * z.re) + cos(b * z.im);
    complex(x, y)
}
