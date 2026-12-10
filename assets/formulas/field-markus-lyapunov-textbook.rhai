// Markus–Lyapunov by the textbook (Mario Markus's field): the logistic map
// x <- r x (1 - x) with r switching between A (the point's x) and B (its
// y) along a periodic letter sequence, and the field the Lyapunov
// exponent, the mean of log |r_n (1 - 2 x_n)| after a transient -- below
// zero stable, above it chaos.
//
// An alternative to the built-in Markus–Lyapunov, which (as its Rhai twin
// does) adds log |r_n (1 - 2 x_(n+1))|, pairing each term's r with the
// NEXT x. For a sequence that switches r the two differ in finite time;
// this one pairs r_n with x_n. It carries no derivative by hand: the
// tangent in x is the compiler's (`tangent: ["x"]`), and `ctx.growth` is
// each term's log |dx_(n+1) / dx_n|. Starting at x = 0.5, the map's
// critical point, the first term's tangent is zero; it counts the floor,
// log 1e-20, and starts again, inside the warmup.
//
// A field keeps the view it is picked in: pick the built-in
// Markus–Lyapunov first (its preset shows A and B from 2 to 4), then this.

const PARAMS = #{
    seq_bits: #{
        value: 2.0, min: 0.0, max: 1023.0,
        caption: "Sequence Bits",
        hint: "The A/B forcing sequence as a bit pattern (bit n of the integer: 0 = A, 1 = B), read LSB-first over the sequence length. 2 with length 2 = the classic \"AB\".",
    },
    seq_len: #{
        value: 2.0, min: 1.0, max: 10.0,
        caption: "Sequence Length",
        hint: "How many bits of the pattern form the repeating sequence.",
    },
    warmup: #{
        value: 50.0, min: 0.0, max: 500.0,
        caption: "Warmup",
        hint: "Transient iterations discarded before the exponent accumulates (lets the orbit settle onto its attractor).",
    },
};

const INFO = #{
    title: "Markus–Lyapunov (Textbook)",
    name: "markus_lyapunov_textbook",
    description: "The Lyapunov exponent of the logistic map with r switching between A (the point's x) and B (its y) along a letter sequence, each term's r paired with its own x as the textbook does: below zero stable, above it chaotic.",
    coloring: "field_diverging",
    tangent: ["x"],
};

fn start(pos, p) {
    #{ pos: pos, x: 0.5, n: 0, value: 0.0 }
}

fn term(s, p, ctx) {
    // Which letter this term's r is: bit (n mod length) of the pattern.
    let len = max(u32(p.seq_len), u32(1));
    let bits = u32(p.seq_bits);
    let use_b = ((bits >> (u32(s.n) % len)) & u32(1)) != u32(0);
    let r = if use_b { s.pos.im } else { s.pos.re };
    s.x = clamp(r * s.x * (1.0 - s.x), 0.0, 1.0);
    let warmup = u32(p.warmup);
    let terms = u32(ctx.maxiter);
    s.value = 0.0;
    if u32(s.n) >= warmup && terms > warmup {
        // This term's growth, read after x moved: log |r_n (1 - 2 x_n)|.
        s.value = ctx.growth / to_float(terms - warmup);
    }
    s.n += 1;
    s
}
