// The built-in Phoenix, z^2 + c + p z_prev, as a formula of your own
// (the Escape panel's Edit as Formula). The previous z is part of the
// state, carried from pass to pass, which deep zoom follows too.

const PARAMS = #{
    p_re: #{ value: -0.5, min: -2.0, max: 2.0, caption: "p (re)", hint: "Reshapes the set: the real part of p, how much the previous step counts. The classic Phoenix has -0.5, with c at 0.5667." },
    p_im: #{ value: 0.0, min: -2.0, max: 2.0, caption: "p (im)", hint: "Reshapes the set: the imaginary part of p, how much the previous step counts." },
    bailout: #{ value: 4.0, min: 1.0, caption: "Bailout", hint: "How far a point may go before it has escaped. Raise it for smoother colors." },
};

const INFO = #{ title: "Phoenix", description: "`z -> z^2 + c + p z'`, z' the previous z: the step remembers where the orbit was, weighted by the complex parameter p.", center: complex(0.0, 0.0), maxiter: 256 };

fn start(pixel, p, ctx) {
    if ctx.julia {
        #{ z: pixel, c: ctx.c, prev: complex(0.0, 0.0) }
    } else {
        #{ z: complex(0.0, 0.0), c: pixel, prev: complex(0.0, 0.0) }
    }
}

fn step(s, p) {
    let k = complex(p.p_re, p.p_im);
    #{ z: s.z * s.z + s.c + k * s.prev, prev: s.z }
}

fn escaped(s, p) {
    s.z.norm_sqr() > p.bailout
}

fn degree(p) {
    2.0
}
