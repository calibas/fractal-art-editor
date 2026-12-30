/// 3D standing-wave cymatics attractor (the chladni idea in three
/// dimensions).
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Cymatics 3D, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    m: #{
        value: 3.0, min: 1.0, max: 20.0,
        caption: "Mode M",
        hint: "How many waves go along X. Whole numbers give clean shapes; in between, they flow from one into the next.",
    },
    n: #{
        value: 5.0, min: 1.0, max: 20.0,
        caption: "Mode N",
        hint: "How many waves go along Y. Use a number other than Mode M's.",
    },
    l: #{
        value: 2.0, min: 1.0, max: 20.0,
        caption: "Mode L",
        hint: "How many waves go along Z. Use a number other than the other two.",
    },
    a: #{
        value: 1.0, min: -2.0, max: 2.0,
        caption: "Mix A",
        hint: "How strong the first wave is.",
    },
    b: #{
        value: 0.7, min: -2.0, max: 2.0,
        caption: "Mix B",
        hint: "How strong the second wave is. It bends the surfaces; with both extra waves at 0 you get a plain grid.",
    },
    c: #{
        value: 0.5, min: -2.0, max: 2.0,
        caption: "Mix C",
        hint: "How strong the third wave is. For Nodal Surface.",
    },
    size: #{
        value: 1.0, min: 0.1, max: 4.0,
        caption: "Size",
        hint: "The size of the pattern.",
    },
    mode: #{
        value: 0, choices: ["Nodal Surface", "Heightfield"],
        caption: "Mode",
        hint: "What is drawn.\nNodal Surface: The still surfaces inside a vibrating block. Good with solid rendering.\nHeightfield: A standing wave, like the surface of water.",
    },
    walls: #{
        value: 0, choices: ["Antinode (Free)", "Node (Fixed)"],
        caption: "Walls",
        hint: "What the waves do at the walls.\nAntinode (Free): Curved surfaces only.\nNode (Fixed): Adds flat walls through the pattern.",
    },
    height: #{
        value: 0.5, min: -2.0, max: 2.0,
        caption: "Height",
        hint: "How high the waves are. For Heightfield.",
    },
    slice_z: #{
        value: 0.25, min: -2.0, max: 2.0,
        caption: "Slice Z",
        hint: "Where the slice cuts through the pattern. With fixed walls, avoid multiples of Size.",
    },
    slice_thickness: #{
        value: 0.0, min: 0.0, max: 2.0,
        caption: "Slice Thickness",
        hint: "How thick the slice is. In 2D, 0 is a thin cut and more looks through it like an X-ray. In 3D, 0 shows everything.",
    },
    steps: #{
        value: 3, min: 1, max: 6,
        caption: "Steps",
        hint: "How crisp the surfaces are. 1 is soft, 3 or more is sharp. For Nodal Surface.",
    },
    strength: #{
        value: 0.9, min: 0.0, max: 1.0,
        caption: "Strength",
        hint: "How firmly points snap to the surface. 0 leaves them alone, 1 is exact.",
    },
    jitter: #{
        value: 0.0, min: 0.0, max: 0.2,
        caption: "Jitter",
        hint: "Scatters the points for grainier, thicker surfaces. 0 keeps them razor thin.",
    },
    dc_mode: #{
        value: 0, choices: ["Off", "Distance", "Amplitude", "Depth"],
        caption: "Color Mode",
        hint: "What colors the pattern. Needs the transform's Direct Color above 0.\nDistance: How near a point is to a surface.\nAmplitude: The wave's height, with opposite waves in opposite colors.\nDepth: The position along Z.",
    },
    dc_scale: #{
        value: 1.0, min: 0.1, max: 4.0,
        caption: "Color Scale",
        hint: "How strong the contrast of the colors is.",
    },
};

const INFO = #{ title: "Cymatics 3D", name: "rhai_cymatics3d", category: "advanced_2d" };

fn cymatics3d_field(q, m, n, l, a, b, c, size, cos_basis) {
    let pi = 3.14159265359;
    let s = q / size * pi;
    let mx_s = sin(m * s.x);
    let mx_c = cos(m * s.x);
    let nx_s = sin(n * s.x);
    let nx_c = cos(n * s.x);
    let lx_s = sin(l * s.x);
    let lx_c = cos(l * s.x);
    let my_s = sin(m * s.y);
    let my_c = cos(m * s.y);
    let ny_s = sin(n * s.y);
    let ny_c = cos(n * s.y);
    let ly_s = sin(l * s.y);
    let ly_c = cos(l * s.y);
    let mz_s = sin(m * s.z);
    let mz_c = cos(m * s.z);
    let nz_s = sin(n * s.z);
    let nz_c = cos(n * s.z);
    let lz_s = sin(l * s.z);
    let lz_c = cos(l * s.z);
    let smx = (if cos_basis { mx_c } else { mx_s });
    let dmx = (if cos_basis { -mx_s } else { mx_c });
    let snx = (if cos_basis { nx_c } else { nx_s });
    let dnx = (if cos_basis { -nx_s } else { nx_c });
    let slx = (if cos_basis { lx_c } else { lx_s });
    let dlx = (if cos_basis { -lx_s } else { lx_c });
    let smy = (if cos_basis { my_c } else { my_s });
    let dmy = (if cos_basis { -my_s } else { my_c });
    let sny = (if cos_basis { ny_c } else { ny_s });
    let dny = (if cos_basis { -ny_s } else { ny_c });
    let sly = (if cos_basis { ly_c } else { ly_s });
    let dly = (if cos_basis { -ly_s } else { ly_c });
    let smz = (if cos_basis { mz_c } else { mz_s });
    let dmz = (if cos_basis { -mz_s } else { mz_c });
    let snz = (if cos_basis { nz_c } else { nz_s });
    let dnz = (if cos_basis { -nz_s } else { nz_c });
    let slz = (if cos_basis { lz_c } else { lz_s });
    let dlz = (if cos_basis { -lz_s } else { lz_c });
    let k = pi / size;
    let f = a * smx * sny * slz + b * snx * sly * smz + c * slx * smy * snz;
    vec4(f, k * (a * m * dmx * sny * slz + b * n * dnx * sly * smz + c * l * dlx * smy * snz), k * (a * n * smx * dny * slz + b * l * snx * dly * smz + c * m * slx * dmy * snz), k * (a * l * smx * sny * dlz + b * m * snx * sly * dmz + c * n * slx * smy * dnz))
}

fn variation(z, p, ctx) {
    let color = ctx.color;
    let m = p.m;
    let n = p.n;
    let l = p.l;
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let size = max(1.0e-6, p.size);
    let mode = u32(to_float(p.mode));
    let cos_basis = to_float(p.walls) < 0.5;
    let slice_z = p.slice_z;
    let slice_thickness = p.slice_thickness;
    let steps = to_int(to_float(p.steps));
    let strength = p.strength;
    let jitter = p.jitter;
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    if (mode == u32(1)) {
        return #{ z: z, color: color };
    }
    let cell = size / max(1.0e-3, min(min(m, n), l));
    let max_step = 0.5 * cell;
    let z_eval = slice_z + (rand() - 0.5) * slice_thickness;
    let q = z;
    for i in 0..steps {
        let fd = cymatics3d_field(vec3(q.re, q.im, z_eval), m, n, l, a, b, c, size, cos_basis);
        let g = complex(fd.y, fd.z);
        let step = fd.x * g / (g.norm_sqr() + 1.0e-6);
        let sl = step.abs();
        if (sl > max_step) {
            step = step * (max_step / sl);
        }
        q = q - step;
    }
    if (dc_mode == u32(1)) {
        let fd = cymatics3d_field(vec3(z.re, z.im, z_eval), m, n, l, a, b, c, size, cos_basis);
        let dist = abs(fd.x) / (complex(fd.y, fd.z).abs() + 1.0e-6);
        color = exp(-6.0 * dc_scale * dist / cell);
    } else if (dc_mode == u32(2)) {
        let fd = cymatics3d_field(vec3(z.re, z.im, z_eval), m, n, l, a, b, c, size, cos_basis);
        let f_norm = abs(a) + abs(b) + abs(c) + 1.0e-6;
        color = 0.5 + 0.5 * tanh(2.0 * dc_scale * fd.x / f_norm);
    } else if (dc_mode == u32(3)) {
        color = 0.5 + 0.5 * tanh(2.0 * dc_scale * z_eval / size);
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
    let l = p.l;
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let size = max(1.0e-6, p.size);
    let mode = u32(to_float(p.mode));
    let cos_basis = to_float(p.walls) < 0.5;
    let height = p.height;
    let slice_z = p.slice_z;
    let slice_thickness = p.slice_thickness;
    let steps = to_int(to_float(p.steps));
    let strength = p.strength;
    let jitter = p.jitter;
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let pi = 3.14159265359;
    let cell = size / max(1.0e-3, min(min(m, n), l));
    let out = vec3(0.0, 0.0, 0.0);
    if (mode == u32(1)) {
        let s = complex(v.x, v.y) / size * pi;
        let mx_s = sin(m * s.re);
        let mx_c = cos(m * s.re);
        let nx_s = sin(n * s.re);
        let nx_c = cos(n * s.re);
        let my_s = sin(m * s.im);
        let my_c = cos(m * s.im);
        let ny_s = sin(n * s.im);
        let ny_c = cos(n * s.im);
        let smx = (if cos_basis { mx_c } else { mx_s });
        let dmx = (if cos_basis { -mx_s } else { mx_c });
        let snx = (if cos_basis { nx_c } else { nx_s });
        let dnx = (if cos_basis { -nx_s } else { nx_c });
        let smy = (if cos_basis { my_c } else { my_s });
        let dmy = (if cos_basis { -my_s } else { my_c });
        let sny = (if cos_basis { ny_c } else { ny_s });
        let dny = (if cos_basis { -ny_s } else { ny_c });
        let f2d = a * smx * sny + b * snx * smy;
        let t1 = complex(v.x, v.y);
        out = vec3(t1.re, t1.im, mix(v.z, height * f2d, strength));
        if (dc_mode == u32(1)) {
            let k = pi / size;
            let g = complex(k * (a * m * dmx * sny + b * n * dnx * smy), k * (a * n * smx * dny + b * m * snx * dmy));
            let dist = abs(f2d) / (g.abs() + 1.0e-6);
            color = exp(-6.0 * dc_scale * dist / cell);
        } else if (dc_mode == u32(2)) {
            let f_norm = abs(a) + abs(b) + 1.0e-6;
            color = 0.5 + 0.5 * tanh(2.0 * dc_scale * f2d / f_norm);
        }
    } else {
        let half_t = 0.5 * slice_thickness;
        let max_step = 0.5 * cell;
        let q = v;
        for i in 0..steps {
            let fd = cymatics3d_field(q, m, n, l, a, b, c, size, cos_basis);
            let g = vec3(fd.y, fd.z, fd.w);
            let step = fd.x * g / (dot(g, g) + 1.0e-6);
            let sl = length(step);
            if (sl > max_step) {
                step = step * (max_step / sl);
            }
            q = q - step;
            if (half_t > 0.0) {
                q.z = clamp(q.z, slice_z - half_t, slice_z + half_t);
            }
        }
        if (dc_mode == u32(1)) {
            let fd = cymatics3d_field(v, m, n, l, a, b, c, size, cos_basis);
            let dist = abs(fd.x) / (length(vec3(fd.y, fd.z, fd.w)) + 1.0e-6);
            color = exp(-6.0 * dc_scale * dist / cell);
        } else if (dc_mode == u32(2)) {
            let fd = cymatics3d_field(v, m, n, l, a, b, c, size, cos_basis);
            let f_norm = abs(a) + abs(b) + abs(c) + 1.0e-6;
            color = 0.5 + 0.5 * tanh(2.0 * dc_scale * fd.x / f_norm);
        }
        out = mix(v, q, strength);
    }
    if (dc_mode == u32(3)) {
        color = 0.5 + 0.5 * tanh(2.0 * dc_scale * out.z / size);
    }
    if (jitter > 0.0) {
        out = out + vec3(rand() - 0.5, rand() - 0.5, rand() - 0.5) * (2.0 * jitter);
    }
    #{ z: out, color: color }
}
