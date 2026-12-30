// The built-in Quaternion Julia (Solid) as a solid of your own (the
// Escape panel's Edit as Rhai): q <- q^n + c over the quaternions, the 3D
// slice pinning one of q's four parts, with Hart's half of the distance
// estimate. Each step is the built-in's arithmetic, in its order -- the
// power by the polar form -- so the two draw alike.
//
// The colourings read the start of the orbit, within Colour Depth, in
// terms every turn of the vector part keeps: the orbit trap the closest
// approach as (scalar part, vector part's length), the level log2 of the
// running derivative, and the address which branch of the n-th root the
// orbit is on, a base-n digit an iteration, then the angle in its sector.

const PARAMS = #{
    // The template's, declared to keep the built-in's defaults and words.
    levels: #{
        value: 32.0, min: 1.0, max: 256.0,
        caption: "Iterations",
        hint: "How finely the solid is resolved. Raise it for more detail and a sharper surface.",
    },
    beam: #{
        value: 1.0, min: 1.0, max: 8.0,
        caption: "Beam Width",
        hint: "Not used by this solid.",
    },
    steps: #{ value: 96.0, min: 4.0, max: 512.0, caption: "March Steps", hint: "How many steps a ray may take. Raise it when holes appear in surfaces seen edge-on." },
    w_slice: #{
        value: 0.0, min: -2.0, max: 2.0,
        caption: "Slice Value",
        hint: "Which slice of the four-dimensional solid is shown. Sweep it to move through the shape.",
    },
    cx: #{
        value: -1.0, min: -2.0, max: 2.0,
        caption: "Constant X",
        hint: "Reshapes the solid: the real part of c. −1, with Constant Y at 0.2, is a classic.",
    },
    cy: #{ value: 0.2, min: -2.0, max: 2.0, caption: "Constant Y", hint: "Reshapes the solid: the i part of c." },
    cz: #{ value: 0.0, min: -2.0, max: 2.0, caption: "Constant Z", hint: "Reshapes the solid: the j part of c." },
    cw: #{ value: 0.0, min: -2.0, max: 2.0, caption: "Constant W", hint: "Reshapes the solid: the k part of c." },
    power: #{ value: 2.0, min: 2.0, max: 8.0, caption: "Power", hint: "The power in the formula. 2 is the classic." },
    bailout: #{
        value: 2.0, min: 1.0, max: 8.0,
        caption: "Bailout",
        hint: "How far a point may go before it counts as outside. It also sets how much the camera takes in.",
    },
    slice_axis: #{
        value: 3,
        caption: "Slice Axis",
        hint: "Which of the four axes the 3D picture is sliced along. k shows the classic solid when c's j and k are 0.",
        choices: ["Scalar", "i", "j", "k"],
    },
    colour_depth: #{
        value: 3.0, min: 1.0, max: 12.0,
        caption: "Color Depth",
        hint: "How many of the first iterations set the color. Raise it when zoomed in; too high, and colors change with the camera.",
    },
};

const INFO = #{ title: "Quaternion Julia (Solid)", description: "A quaternion Julia set, `q -> q^n + c`, a 3D slice of four dimensions, ray-marched by its distance estimate.", coloring: "ifs_level", slow: ["levels", "beam", "steps"] };

// The ball the camera frames: the bailout's radius.
fn prepare(p) {
    #{ ball: max(p.bailout, 1.0e-3) }
}

// q^n by the polar form, as the built-in's `qj_pow`: |q|^n (cos na +
// n^ sin na), n^ the unit vector part (i where there is none).
fn qpow(q, n) {
    let mag = length(q);
    if mag < 1.0e-30 {
        quat(0.0, 0.0, 0.0, 0.0)
    } else {
        let rad = pow(mag, n);
        let ang = acos(clamp(q.w / mag, -1.0, 1.0)) * n;
        let vlen = length(q.v);
        let nhat = if vlen > 1.0e-12 { q.v / vlen } else { vec3(1.0, 0.0, 0.0) };
        let sv = rad * sin(ang);
        quat(rad * cos(ang), sv * nhat.x, sv * nhat.y, sv * nhat.z)
    }
}

fn start(pos, p) {
    // Lift to 4D: the slice axis takes the slice value and the other
    // three the point, in order.
    let sl = p.w_slice;
    let q = if p.slice_axis == 0 {
        quat(sl, pos.x, pos.y, pos.z)
    } else if p.slice_axis == 1 {
        quat(pos.x, sl, pos.y, pos.z)
    } else if p.slice_axis == 2 {
        quat(pos.x, pos.y, sl, pos.z)
    } else {
        quat(pos.x, pos.y, pos.z, sl)
    };
    #{ z: q, dr: 1.0, k: 0, out: false, trap: complex(0.0, 0.0), trap_r: 1.0e30, color: 0.5, address: 0.0, span: 1.0 }
}

fn step(s, p) {
    let n = clamp(round_even(p.power), 2.0, 8.0);
    let depth = to_int(clamp(round_even(p.colour_depth), 1.0, 12.0));
    // |dq| is multiplicative: n |q|^(n-1) each step.
    s.dr = n * pow(length(s.z), n - 1.0) * s.dr;
    s.z = qpow(s.z, n) + quat(p.cx, p.cy, p.cz, p.cw);
    let mag = length(s.z);
    s.k += 1;
    if s.k <= depth {
        let vt = trap_point(s.z.v);
        let mt = sqrt(s.z.w * s.z.w + dot(vt, vt));
        if mt < s.trap_r {
            s.trap_r = mt;
            s.trap = complex(s.z.w, length(vt));
        }
        let sector = atan2(length(s.z.v), s.z.w) * n * 0.31830988618;
        if s.k < depth {
            s.span = s.span / n;
            s.address += min(to_float(floor(sector)), n - 1.0) * s.span;
        } else {
            s.address += sector / n * s.span;
        }
    }
    if mag > max(p.bailout, 1.0) {
        s.out = true;
    }
    s
}

fn escaped(s, p) {
    length(s.z) > 1.0e4
}

// Hart's estimate, with his half for the march's sake; nothing where the
// orbit never passed the bailout.
fn distance(s, p) {
    if s.out {
        let mag = length(s.z);
        0.5 * mag * ln(mag) / max(s.dr, 1.0e-30)
    } else {
        0.0
    }
}
