// The built-in Nova, the Newton step for z^p - 1 plus c, as a formula
// of your own (the Escape panel's Edit as Formula). On the parameter
// plane it starts at the critical point 1. An orbit ends as it escapes
// or as it settles.

const PARAMS = #{
    power: #{ value: 3.0, min: 2.0, max: 12.0, caption: "Power", hint: "How many roots there are." },
    relax_re: #{ value: 1.0, min: -3.0, max: 3.0, caption: "Relaxation (re)", hint: "How large each step is, real part. 1 is the plain method; move away from it for new shapes." },
    relax_im: #{ value: 0.0, min: -3.0, max: 3.0, caption: "Relaxation (im)", hint: "How large each step is, imaginary part. Move it from 0 to twist the picture." },
    bailout: #{ value: 10000.0, min: 1.0, caption: "Bailout", hint: "How far a point may go before it has escaped. Raise it for smoother colors." },
};

const INFO = #{ title: "Nova", description: "Newton's step for `z^p - 1`, plus c, with a complex relaxation. On the parameter plane the orbit starts at the critical point 1; an orbit ends as it escapes or settles.", center: complex(-0.3, 0.0), maxiter: 128 };

fn start(pixel, p, ctx) {
    if ctx.julia {
        #{ z: pixel, c: ctx.c, prev: pixel }
    } else {
        #{ z: complex(1.0, 0.0), c: pixel, prev: complex(1.0, 0.0) }
    }
}

// The built-in's division: a large value at a pole, which escapes.
fn cdiv(a, b) {
    if b.norm_sqr() < 1e-30 { complex(1e20, 0.0) } else { a / b }
}

fn step(s, p) {
    s.prev = s.z;
    let f = s.z ** p.power - 1.0;
    let fp = p.power * s.z ** (p.power - 1.0);
    s.z = s.z - complex(p.relax_re, p.relax_im) * cdiv(f, fp) + s.c;
    s
}

fn escaped(s, p) {
    (s.z - s.prev).norm_sqr() < 1e-12 || s.z.norm_sqr() > p.bailout
}
