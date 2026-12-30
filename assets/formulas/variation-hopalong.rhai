// Hopalong, one of the Martin attractors (Iterated Dynamics' name for
// the family): each pass hops the point to
//   x' = y - sign(x) sqrt(|b x - c|),   y' = a - x,
// where sign(0) is 0. Ported from Iterated Dynamics (the GPL Fractint
// successor; libid/fractals/lorenz.cpp `hopalong2d_orbit`, its defaults
// and view from fractalp.cpp).
//
// Use it alone, at weight 1, on one transform whose triangle is the
// identity: the chaos game iterates it, every thread's orbit from where
// the flame's starts, in [-1, 1]. Fractint draws one orbit from the
// origin, for many more points; here the picture is thousands of
// shorter orbits, so it differs at the same parameters. The orbits stay
// within about 4 units of the origin (Fractint's view, -2 to 3 by -1.6
// to 2.6, is of its one orbit). Speed colouring shades it by how far
// each hop goes.
//
// It colours as a direct-colour variation: each point's palette index
// follows its step or its orbit's iteration (the Color choice), and the
// transform's Direct Color sets how much of that shows (0 gives back
// the transform's colour).
//
// A flame using it starts its orbits afresh every dispatch
// (`resets_orbits` in INFO), each its Orbit Length long: how far an
// orbit goes, saved with the flame in place of Iterations per Thread.
// Max Iterations is how many are drawn.

const PARAMS = #{
    a: #{ value: 0.4, caption: "a", hint: "Reshapes the attractor. Small changes can make a new picture." },
    b: #{ value: 1.0, caption: "b", hint: "Reshapes the attractor. Small changes can make a new picture." },
    c: #{ value: 0.0, caption: "c", hint: "Shifts the pattern's folds. Small changes can make a new picture." },
    orbit_length: #{ value: 1024, min: 16, max: 10000, caption: "Orbit Length", hint: "How many steps each orbit runs before a new one starts. Longer travels farther. Used instead of Iterations per Thread." },
    color: #{ value: 1, caption: "Color", choices: ["Direction", "Step length", "Distance", "Angle", "Iteration"], hint: "What the color shows: where the point is going, how far, where it is, or how long it has run." },
    color_cycles: #{ value: 1.0, min: 0.0, max: 10.0, caption: "Color Cycles", hint: "How many times the palette repeats over what Color shows." },
    color_size: #{ value: 4.0, min: 0.0, caption: "Color Size", hint: "How far one run of the palette reaches, for Step length and Distance. The whole picture is about 4 across." },
    color_offset: #{ value: 0.0, min: 0.0, max: 1.0, caption: "Color Offset", hint: "Moves the colors along the palette." },
};

const INFO = #{ title: "Hopalong", name: "hopalong", resets_orbits: true };

// Each thread's count of its orbit's iterations, for the Iteration colour.
fn init(p) {
    #{ n: 0.0 }
}

// Fractint's sign: 0 at 0.
fn hopalong_sign(x) {
    if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }
}

// The palette index for the step from z to w, as the Color choice says.
fn hopalong_color(z, w, mode, cycles, size, offset, t) {
    let d = w - z;
    let q = if mode == 0 {
        atan2(d.im, d.re) / (2.0 * PI()) + 0.5
    } else if mode == 1 {
        d.abs() / size
    } else if mode == 2 {
        w.abs() / size
    } else if mode == 3 {
        atan2(w.im, w.re) / (2.0 * PI()) + 0.5
    } else {
        t
    };
    let k = offset + cycles * q;
    k - floor(k)
}

fn variation(z, p) {
    this.n = this.n + 1.0;
    let x = z.re;
    let y = z.im;
    let w = complex(y - hopalong_sign(x) * sqrt((p.b * x - p.c).abs()), p.a - x);
    #{ z: w, color: hopalong_color(z, w, p.color, p.color_cycles, p.color_size, p.color_offset, this.n / p.orbit_length.to_float()) }
}
