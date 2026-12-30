// Position Average, the built-in colouring's twin: the orbit's average
// position, as its angle or its distance from the origin.

const PARAMS = #{
    mode: #{
        value: 0, choices: ["Angle", "Distance"],
        caption: "Component",
        hint: "What is colored.\nAngle: The average direction, which shows the folds.\nDistance: How far the average is from the center.",
    },
    scale: #{
        value: 1.0, min: 0.01, max: 64.0,
        caption: "Scale",
        hint: "How fast the palette moves with the average angle. Raise it when the picture shows only one or two colors.",
    },
    deband: #{
        value: 0, choices: ["Off", "On"],
        caption: "Deband",
        hint: "Smooths the steps between iteration bands. A larger escape radius makes it smoother still.",
    },
};

const INFO = #{ title: "Position Average", description: "The orbit's average position, as its angle or its distance from the origin.", pick: #{ deband: 1 } };

// The running sum of the orbit's positions, and the last of them.
fn start(z, p) {
    #{ total: complex(0.0, 0.0), last: complex(0.0, 0.0) }
}

fn step(s, z, p) {
    s.total = s.total + z;
    s.last = z;
    s
}

fn finish(s, z, p, ctx) {
    let n = max(to_float(ctx.numiter), 1.0);
    let avg = complex(s.total.re / n, s.total.im / n);
    let avg = if p.deband == 1 && n > 1.5 {
        let prev = complex((s.total.re - s.last.re) / (n - 1.0), (s.total.im - s.last.im) / (n - 1.0));
        let f = ctx.escape_fraction;
        complex(prev.re + (avg.re - prev.re) * f, prev.im + (avg.im - prev.im) * f)
    } else {
        avg
    };
    if p.mode == 1 {
        avg.abs() * p.scale
    } else if avg.re * avg.re + avg.im * avg.im < 1e-30 {
        // An average of exactly zero has no angle.
        0.0
    } else {
        (avg.arg() * 0.159154943 + 0.5) * p.scale
    }
}
