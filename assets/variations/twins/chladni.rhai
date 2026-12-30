/// Chladni-plate nodal-line attractor (sand-on-a-vibrating-plate
/// cymatics).
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Chladni, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    m: #{
        value: 3.0, min: 1.0, max: 20.0,
        caption: "Mode M",
        hint: "How many waves go one way. Whole numbers give the classic figures; in between, they flow from one into the next.",
    },
    n: #{
        value: 5.0, min: 1.0, max: 20.0,
        caption: "Mode N",
        hint: "How many waves go the other way. Use a number other than Mode M's.",
    },
    a: #{
        value: 1.0, min: -2.0, max: 2.0,
        caption: "Mix A",
        hint: "How strong the first wave is. With Mix B the same or opposite, you get the classic figures.",
    },
    b: #{
        value: 1.0, min: -2.0, max: 2.0,
        caption: "Mix B",
        hint: "How strong the second wave is. A negative value gives figures along the diagonals.",
    },
    size: #{
        value: 1.0, min: 0.1, max: 4.0,
        caption: "Size",
        hint: "The size of the pattern. The figure stays the same.",
    },
    steps: #{
        value: 3, min: 1, max: 6,
        caption: "Steps",
        hint: "How crisp the lines are. 1 is soft, 3 or more is sharp.",
    },
    strength: #{
        value: 0.9, min: 0.0, max: 1.0,
        caption: "Strength",
        hint: "How firmly points snap to the lines. 0 leaves them alone, 1 is exact; in between mixes well with other variations.",
    },
    jitter: #{
        value: 0.01, min: 0.0, max: 0.2,
        caption: "Jitter",
        hint: "Scatters the points like grains of sand. 0 keeps the lines razor thin.",
    },
    dc_mode: #{
        value: 0, choices: ["Off", "Distance", "Amplitude", "Mode Mix"],
        caption: "Color Mode",
        hint: "What colors the figure. Needs the transform's Direct Color above 0.\nDistance: How near a point is to a line. Good at low Strength.\nAmplitude: The cells between the lines, like a checkerboard.\nMode Mix: The balance of the two waves, changing along each line.",
    },
    dc_scale: #{
        value: 1.0, min: 0.1, max: 4.0,
        caption: "Color Scale",
        hint: "How strong the contrast of the colors is.",
    },
};

const INFO = #{ title: "Chladni", name: "rhai_chladni", category: "advanced_2d", z: "preserve_z" };

fn chladni_field(q, m, n, a, b, size) {
    let pi = 3.14159265359;
    let sx = q / size * pi;
    let smx = sin(m * sx.re);
    let cmx = cos(m * sx.re);
    let snx = sin(n * sx.re);
    let cnx = cos(n * sx.re);
    let smy = sin(m * sx.im);
    let cmy = cos(m * sx.im);
    let sny = sin(n * sx.im);
    let cny = cos(n * sx.im);
    let k = pi / size;
    vec3(a * smx * sny + b * snx * smy, k * (a * m * cmx * sny + b * n * cnx * smy), k * (a * n * smx * cny + b * m * snx * cmy))
}

fn variation(z, p, ctx) {
    let color = ctx.color;
    let m = p.m;
    let n = p.n;
    let a = p.a;
    let b = p.b;
    let size = max(1.0e-6, p.size);
    let steps = to_int(to_float(p.steps));
    let strength = p.strength;
    let jitter = p.jitter;
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let cell = size / max(1.0e-3, min(m, n));
    let max_step = 0.5 * cell;
    let q = z;
    for i in 0..steps {
        let fd = chladni_field(q, m, n, a, b, size);
        let g = complex(fd.y, fd.z);
        let step = fd.x * g / (g.norm_sqr() + 1.0e-6);
        let sl = step.abs();
        if (sl > max_step) {
            step = step * (max_step / sl);
        }
        q = q - step;
    }
    if (dc_mode != u32(0)) {
        let fd = chladni_field(z, m, n, a, b, size);
        if (dc_mode == u32(1)) {
            let dist = abs(fd.x) / (complex(fd.y, fd.z).abs() + 1.0e-6);
            color = exp(-6.0 * dc_scale * dist / cell);
        } else if (dc_mode == u32(2)) {
            let f_norm = abs(a) + abs(b) + 1.0e-6;
            color = 0.5 + 0.5 * tanh(2.0 * dc_scale * fd.x / f_norm);
        } else {
            let pi = 3.14159265359;
            let sx = z / size * pi;
            let t1 = a * sin(m * sx.re) * sin(n * sx.im);
            let t2 = b * sin(n * sx.re) * sin(m * sx.im);
            let f_norm = abs(a) + abs(b) + 1.0e-6;
            color = 0.5 + 0.5 * tanh(2.0 * dc_scale * (t1 - t2) / f_norm);
        }
    }
    let out = mix(z, q, strength);
    if (jitter > 0.0) {
        out = out + complex(rand() - 0.5, rand() - 0.5) * (2.0 * jitter);
    }
    #{ z: out, color: color }
}

fn variation3(v, p, ctx) {
    let color = ctx.color;
    let m = p.m;
    let n = p.n;
    let a = p.a;
    let b = p.b;
    let size = max(1.0e-6, p.size);
    let steps = to_int(to_float(p.steps));
    let strength = p.strength;
    let jitter = p.jitter;
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let cell = size / max(1.0e-3, min(m, n));
    let max_step = 0.5 * cell;
    let q = complex(v.x, v.y);
    for i in 0..steps {
        let fd = chladni_field(q, m, n, a, b, size);
        let g = complex(fd.y, fd.z);
        let step = fd.x * g / (g.norm_sqr() + 1.0e-6);
        let sl = step.abs();
        if (sl > max_step) {
            step = step * (max_step / sl);
        }
        q = q - step;
    }
    if (dc_mode != u32(0)) {
        let fd = chladni_field(complex(v.x, v.y), m, n, a, b, size);
        if (dc_mode == u32(1)) {
            let dist = abs(fd.x) / (complex(fd.y, fd.z).abs() + 1.0e-6);
            color = exp(-6.0 * dc_scale * dist / cell);
        } else if (dc_mode == u32(2)) {
            let f_norm = abs(a) + abs(b) + 1.0e-6;
            color = 0.5 + 0.5 * tanh(2.0 * dc_scale * fd.x / f_norm);
        } else {
            let pi = 3.14159265359;
            let sx = complex(v.x, v.y) / size * pi;
            let t1 = a * sin(m * sx.re) * sin(n * sx.im);
            let t2 = b * sin(n * sx.re) * sin(m * sx.im);
            let f_norm = abs(a) + abs(b) + 1.0e-6;
            color = 0.5 + 0.5 * tanh(2.0 * dc_scale * (t1 - t2) / f_norm);
        }
    }
    let out = mix(complex(v.x, v.y), q, strength);
    if (jitter > 0.0) {
        out = out + complex(rand() - 0.5, rand() - 0.5) * (2.0 * jitter);
    }
    #{ z: vec3(out.re, out.im, v.z), color: color }
}
