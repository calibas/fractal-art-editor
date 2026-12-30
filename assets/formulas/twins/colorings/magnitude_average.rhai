// Magnitude Average, the built-in colouring's twin: the mean of |z|
// over the orbit, less an offset -- the Ducks colouring.

const PARAMS = #{
    scale: #{
        value: 1.0, min: 0.01, max: 100.0,
        caption: "Scale",
        hint: "How fast the palette moves with the average size of the orbit.",
    },
    offset: #{
        value: 0.0, min: -10.0, max: 10.0,
        caption: "Offset",
        hint: "Subtracted before scaling. When a picture uses only a narrow part of the palette, raise this to its darkest value, then raise Scale.",
    },
    deband: #{
        value: 0, choices: ["Off", "On"],
        caption: "Deband",
        hint: "Smooths the steps between iteration bands. A larger escape radius makes it smoother still.",
    },
};

const INFO = #{ title: "Magnitude Average", description: "The mean of `|z|` over the orbit, less an offset: the Ducks coloring.", pick: #{ deband: 1 } };

// The mean of the terms, or with Deband the template's debanded mean:
// the mean without the last term and with it, blended by how far through
// its last step the orbit escaped.
fn debanded(total, count, last, on, f) {
    let mean = total / max(count, 1.0);
    if on && !(count < 1.5) {
        let prev = (total - last) / (count - 1.0);
        prev + (mean - prev) * f
    } else {
        mean
    }
}

// The sum of the terms, how many, and the last of them.
fn start(z, p) {
    #{ total: 0.0, count: 0.0, last: 0.0 }
}

fn step(s, z, p) {
    let t = z.abs();
    s.total = s.total + t;
    s.count = s.count + 1.0;
    s.last = t;
    s
}

fn finish(s, z, p, ctx) {
    (debanded(s.total, s.count, s.last, p.deband == 1, ctx.escape_fraction) - p.offset) * p.scale
}
