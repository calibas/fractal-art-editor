// Threeply's orbits as an escape-time picture: each pixel starts an orbit
// of the map
//   x' = y - sign(x) |sin(x) cos(b) + c - x sin(a + b + c)|,
//   y' = a - x,
// where sign(0) is 0 (Iterated Dynamics' `three_ply2d_orbit`; the flame
// variation `variation-threeply.rhai` draws the orbits themselves). Its
// orbits never leave, so this is not the usual escape-time picture: the
// colouring reads where each pixel's orbit goes -- Orbit Trap (a point
// trap at Scale 5 rings the islands), the averages -- and the Radius only
// stops one that runs off. The colouring reads the orbit divided by Size,
// so its settings carry from map to map.

const PARAMS = #{
    a: #{ value: -55.0, caption: "a", hint: "Reshapes the attractor. Small changes can make a new picture." },
    b: #{ value: -1.0, caption: "b", hint: "Changes the pattern's folds along X. Small changes can make a new picture." },
    c: #{ value: -42.0, caption: "c", hint: "Shifts the pattern's folds. Small changes can make a new picture." },
    size: #{ value: 1400.0, min: 0.0, caption: "Size", hint: "The size the coloring counts as 1. Raise it when the colors are all at one end." },
    radius: #{ value: 100000.0, min: 0.0, caption: "Radius", hint: "How far a point may go before it is dropped." },
};

const INFO = #{
    title: "Threeply (Orbits)",
    description: "Threeply's orbits as an escape-time picture, for orbit trapping: they never escape, so it is seen through an orbit coloring -- Orbit Trap, which picking it sets, or the orbit averages. An escape-time coloring draws it black.",
    center: complex(-35.0, -17.5), magn: 0.0028776978417266188, maxiter: 200,
    coloring: "orbit_trap", coloring_params: #{ scale: 5.0 },
};

// Fractint's sign: 0 at 0.
fn threeply_sign(x) {
    if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }
}

// `m` is the orbit in the map's units; `z`, what the colouring reads,
// is it over Size.
fn start(pixel, p, ctx) {
    #{ z: pixel / p.size, m: pixel }
}

fn step(s, p) {
    let x = s.m.re;
    let k = (sin(x) * cos(p.b) + p.c - x * sin(p.a + p.b + p.c)).abs();
    s.m = complex(s.m.im - threeply_sign(x) * k, p.a - x);
    s.z = s.m / p.size;
    s
}

fn escaped(s, p) {
    s.m.norm_sqr() >= p.radius * p.radius
}
