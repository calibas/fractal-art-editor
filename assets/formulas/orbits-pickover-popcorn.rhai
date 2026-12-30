// Pickover Popcorn's orbits as an escape-time picture: each pixel starts
// an orbit of the map
//   x' = x - h sin(y + tan(C y)),
//   y' = y - h sin(x + tan(C x))
// (Iterated Dynamics' `popcorn_fractal (the generalized step, with sin
// and tan)`; the flame variation `variation-pickover-popcorn.rhai` draws
// the orbits themselves). Its orbits never leave, so this is not the
// usual escape-time picture: the colouring reads where each pixel's orbit
// goes -- Orbit Trap (a point trap at Scale 5 rings the islands), the
// averages -- and the Radius only stops one that runs off. The colouring
// reads the orbit divided by Size, so its settings carry from map to map.

const PARAMS = #{
    h: #{ value: 0.05, caption: "Step", hint: "How far each step goes." },
    c: #{ value: 3.0, caption: "Constant", hint: "How closely the folds are packed." },
    size: #{ value: 4.5, min: 0.0, caption: "Size", hint: "The size the coloring counts as 1. Raise it when the colors are all at one end." },
    radius: #{ value: 1000.0, min: 0.0, caption: "Radius", hint: "How far a point may go before it is dropped." },
};

const INFO = #{
    title: "Pickover Popcorn (Orbits)",
    description: "Pickover Popcorn's orbits as an escape-time picture, for orbit trapping: they never escape, so it is seen through an orbit coloring -- Orbit Trap, which picking it sets, or the orbit averages. An escape-time coloring draws it black.",
    center: complex(0.0, 0.0), magn: 0.8888888888888888, maxiter: 200,
    coloring: "orbit_trap", coloring_params: #{ scale: 5.0 },
};

// `m` is the orbit in the map's units; `z`, what the colouring reads,
// is it over Size.
fn start(pixel, p, ctx) {
    #{ z: pixel / p.size, m: pixel }
}

fn step(s, p) {
    let x = s.m.re;
    let y = s.m.im;
    s.m = complex(x - p.h * sin(y + tan(p.c * y)), y - p.h * sin(x + tan(p.c * x)));
    s.z = s.m / p.size;
    s
}

fn escaped(s, p) {
    s.m.norm_sqr() >= p.radius * p.radius
}
