/// Log-polar transform — maps the input to `(ρ·cos(θ), ρ·sin(θ))` where `ρ`
/// is the input radius (optionally log-transformed) divided by `power` and
/// then optionally exponentiated. `θ` is the input angle plus `rotate`.
/// `split` adds an asymmetric ρ offset based on the sign of x. With
/// `use_log` enabled this becomes a true log-polar transform; disabled,
/// it's a simple radius rescaling.

// P Transform, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    rotate: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "Rotate",
        hint: "Turns the picture.",
    },
    power: #{
        value: 1, min: -50, max: 50,
        caption: "Power",
        hint: "Shrinks the picture; larger is smaller. For Use Log off.",
    },
    move: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Move",
        hint: "Pushes the pattern outward or inward.",
    },
    split: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Split",
        hint: "Pushes the left and right halves apart.",
    },
    use_log: #{
        value: true,
        caption: "Use Log",
        hint: "Bends the distance from the center through a logarithm, for spirals. Off, it is stretched evenly.",
    },
};

const INFO = #{ title: "P Transform", name: "rhai_ptransform", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let rotate = p.rotate;
    let power = to_float(p.power);
    let move_p = p.move;
    let split = p.split;
    let use_log = to_float(p.use_log);
    let r0 = sqrt(z.re * z.re + z.im * z.im) + 1.0e-6;
    let safe_power = (if power == 0.0 { 1.0e-30 } else { power });
    let rho = (if use_log != 0.0 { ln(r0) } else { r0 }) / safe_power + move_p;
    let theta = atan2(z.re, z.im) + rotate;
    if (z.re >= 0.0) {
        rho = rho + split;
    } else {
        rho = rho - split;
    }
    if (use_log != 0.0) {
        rho = exp(rho);
    }
    complex(rho * cos(theta), rho * sin(theta))
}
