/// Peter de Jong attractor - four sine/cosine coefficients drive the
/// output. Famous for producing intricate chaotic attractor shapes.
///
/// # Authors
/// - Scott Draves

// PDJ, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: 0.0, min: -20.0, max: 20.0, free: true,
        caption: "A",
        hint: "Reshapes the attractor along X. Small changes can make a new picture.",
    },
    b: #{
        value: 0.0, min: -20.0, max: 20.0, free: true,
        caption: "B",
        hint: "Reshapes the attractor along X. Small changes can make a new picture.",
    },
    c: #{
        value: 0.0, min: -20.0, max: 20.0, free: true,
        caption: "C",
        hint: "Reshapes the attractor along Y. Small changes can make a new picture.",
    },
    d: #{
        value: 0.0, min: -20.0, max: 20.0, free: true,
        caption: "D",
        hint: "Reshapes the attractor along Y. Small changes can make a new picture.",
    },
};

const INFO = #{ title: "PDJ", name: "rhai_pdj", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d = p.d;
    complex(sin(a * z.im) - cos(b * z.re), sin(c * z.re) - cos(d * z.im))
}
