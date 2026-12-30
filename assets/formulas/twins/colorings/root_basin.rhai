// Root Basin, the built-in colouring's twin: for a convergent formula
// over z^p - 1, which root the orbit landed on (the final angle,
// bucketed) shaded by convergence speed; the General key folds in log|z|
// for roots that share an angle.

const PARAMS = #{
    roots: #{
        value: 3.0, min: 2.0, max: 12.0,
        caption: "Root count",
        hint: "How many regions there are. Match the formula's power.",
    },
    speed: #{
        value: 0.01, min: 0.0, max: 0.2,
        caption: "Speed shading",
        hint: "How much each basin is shaded by how quickly its points settle. 0 is flat.",
    },
    key: #{
        value: 0, choices: ["Angle buckets", "General"],
        caption: "Basin key",
        hint: "How the pixels' roots are told apart.\nAngle buckets: By direction. Right when the roots sit evenly on a circle, as for z^p - 1.\nGeneral: By direction and size. Use it for every other function.",
    },
    key_scale: #{
        value: 0.25, min: -2.0, max: 2.0,
        caption: "Key scale",
        hint: "Adjust until neighboring regions have different colors. For the General key.",
    },
};

const INFO = #{ title: "Root Basin", description: "For a formula that converges on the roots of `z^p - 1`: which root the orbit landed on, shaded by how fast it got there." };

// The shading by convergence time is added in one expression, as the
// built-in's `t + n * speed`, which the GPU may fuse: written apart it
// rounds once more, and a position on a whole number wraps.
fn finish(s, z, p, ctx) {
    let r2 = z.re * z.re + z.im * z.im;
    // The origin has no angle.
    if r2 > 1e-30 {
        let ang = fract(z.arg() / 6.28318530718 + 1.0);
        if p.key == 0 {
            // A converged orbit on a root of z^p - 1: the bucket is the
            // basin.
            let roots = min(max(p.roots, 2.0), 12.0);
            floor(ang * roots + 0.5) / roots + to_float(ctx.numiter) * p.speed
        } else if ctx.converged {
            let lr = 0.5 * ln(max(r2, 1e-30));
            fract(ang + lr * p.key_scale) + to_float(ctx.numiter) * p.speed
        } else {
            // No root reached: one flat colour of its own.
            0.0
        }
    } else {
        0.0 + to_float(ctx.numiter) * p.speed
    }
}
