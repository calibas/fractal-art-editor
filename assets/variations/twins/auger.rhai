/// Drills a corkscrew distortion into the plane - sine waves on both axes
/// coupled together. Produces twisting, augur-like patterns.
///
/// # Authors
/// - Xyrus02

// Auger, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    freq: #{
        value: 1.0, min: 0.0, max: 10.0, free: true,
        caption: "Frequency",
        hint: "How many ripples there are.",
    },
    weight: #{
        value: 0.5, min: -2.0, max: 2.0, free: true,
        caption: "Weight",
        hint: "How strong the ripples are. 0 is none.",
    },
    scale: #{
        value: 0.5, min: -2.0, max: 2.0, free: true,
        caption: "Scale",
        hint: "How much the waves along X and Y mix, which changes the texture along the diagonals.",
    },
    sym: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Symmetry",
        hint: "How much of the original picture comes back. 0 is the full effect, 1 none.",
    },
};

const INFO = #{ title: "Auger", name: "rhai_auger", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let freq = p.freq;
    let weight = p.weight;
    let scale = p.scale;
    let sym = p.sym;
    let s = sin(freq * z.re);
    let t = sin(freq * z.im);
    let dx = z.re + weight * (0.5 * scale * t + abs(z.re) * t);
    let dy = z.im + weight * (0.5 * scale * s + abs(z.im) * s);
    complex(z.re + sym * (dx - z.re), dy)
}
