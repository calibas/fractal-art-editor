/// Parameterized Sin — independent scaling on each sin/cos/sinh/cosh term.
/// At defaults (1.0), reduces to Sin.
///
/// # Authors
/// - cothe
/// - Brad Stefanov

// Sin2 BS, the built-in variation's twin, translated from its WGSL.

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

const INFO = #{ title: "Sin2 BS", name: "rhai_sin2_bs", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let x1 = p.x1;
    let x2 = p.x2;
    let y1 = p.y1;
    let y2 = p.y2;
    let s = sin(z.re * x1);
    let c = cos(z.re * x2);
    let sh = sinh(z.im * y1);
    let ch = cosh(z.im * y2);
    complex(s * ch, c * sh)
}
