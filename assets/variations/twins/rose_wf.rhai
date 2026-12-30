/// Rose curve — emits a point on the classic rose `r = amp · cos(waves ·
/// a)`. Produces `waves` petals (or `2·waves` if `waves` is even). With
/// `filled = 1`, randomizes the radius to fill the interior.

// Rose WF, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    amp: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "Amplitude",
        hint: "How large the petals are.",
    },
    waves: #{
        value: 4, min: -50, max: 50,
        caption: "Waves",
        hint: "How many petals there are. Even numbers give twice as many.",
    },
    filled: #{
        value: false,
        caption: "Filled",
        hint: "1 fills the shape; 0 draws its outline.",
    },
};

const INFO = #{ title: "Rose WF", name: "rhai_rose_wf", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let amp = p.amp;
    let waves = to_float(p.waves);
    let filled = to_int(to_float(p.filled));
    let a = atan2(z.re, z.im);
    let r = amp * cos(waves * a);
    if (filled == 1) {
        r = r * rand();
    }
    complex(sin(a) * r, cos(a) * r)
}
