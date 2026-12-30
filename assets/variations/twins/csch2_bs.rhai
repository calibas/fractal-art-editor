/// Parameterized Csch. At defaults (1.0), reduces to Csch.
///
/// # Authors
/// - cothe
/// - Brad Stefanov

// Csch2 BS, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    x1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "X1",
        hint: "Stretches the first wave along X.",
    },
    x2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "X2",
        hint: "Stretches the second wave along X.",
    },
    y1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Y1",
        hint: "Stretches the first bend along Y.",
    },
    y2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Y2",
        hint: "Stretches the second bend along Y.",
    },
};

const INFO = #{ title: "Csch2 BS", name: "rhai_csch2_bs", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let x1 = p.x1;
    let x2 = p.x2;
    let y1 = p.y1;
    let y2 = p.y2;
    let s = sin(z.im * y1);
    let c = cos(z.im * y2);
    let sh = sinh(z.re * x1);
    let ch = cosh(z.re * x2);
    let d = cosh(2.0 * z.re) - cos(2.0 * z.im);
    let inv = 2.0 / (if d == 0.0 { 1.0e-20 } else { d });
    complex(inv * sh * c, -inv * ch * s)
}
