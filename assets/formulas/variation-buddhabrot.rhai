// The Buddhabrot (Melinda Green, 1993), as a flame variation: the density
// of the orbits of z <- z^2 + c, plotted on the plane they move in. Each
// thread keeps one orbit in its state. When it has drawn all of it, it
// draws a fresh c from the launch square and runs its orbit to classify
// it -- escaped or bounded, and how long it ran -- and if the Filter keeps
// it, gives back its points one a call: the orbit run twice, once to know
// whether to draw it and once to draw it. An escaped orbit draws the
// points before it left (|z|^2 within the Bailout), as the classic picture
// does.
//
// The classifying run is spread over calls, at most Steps per Call steps
// in each, its point hidden meanwhile: run whole in one call, an orbit
// that stays to Max Iterations (most of the set's interior) made that call
// thousands of steps long, and the GPU gave up on the frame. The GPU runs
// threads in lockstep groups, so a drawing thread waits for its group's
// classifying ones: 8 steps drew the most points a millisecond (measured
// against 2 to 256, 2026-12-10).
//
// Use it alone, at weight 1, on one transform whose triangle is the
// identity; the flame's camera is the view of the density, the launch
// square the region of c. The classic picture: Escaped, a camera centred
// on (-0.5, 0) about three units wide. Anti-Buddhabrot: Bounded. A
// Nebulabrot is three of these with different Max Iterations, one a
// colour channel.
//
// It colours as a direct-colour variation (the transform's Direct Color
// sets how much shows): the palette index follows the point's place
// along its orbit, or the orbit's escape time.

const PARAMS = #{
    filter: #{ value: 0, choices: ["Escaped (Buddhabrot)", "Bounded (anti-Buddhabrot)", "Every orbit"], caption: "Filter", hint: "Which orbits are drawn: those that escape (the Buddhabrot), those that stay to Max Iterations (the anti-Buddhabrot), or all of them" },
    max_iter: #{ value: 1000, min: 10, max: 100000, caption: "Max Iterations", hint: "How long an orbit is followed before it counts as bounded; a bounded orbit draws this many points" },
    min_iter: #{ value: 20, min: 0, max: 100000, caption: "Min Iterations", hint: "Escaped orbits shorter than this are not drawn. The many short orbits fill the launch square and the disc |z| < 2 evenly, a haze over the picture; leaving them out keeps the long orbits near the set's boundary that draw it. 0 draws every escaped orbit" },
    bailout: #{ value: 4.0, min: 4.0, max: 1000.0, caption: "Bailout", hint: "An orbit has escaped once |z|^2 passes this" },
    power: #{ value: 2.0, min: 2.0, max: 8.0, caption: "Power", hint: "The n of z^n + c: 2 is the Buddhabrot, more the Multibrots'" },
    center: #{ value: complex(-0.5, 0.0), caption: "Launch Center", hint: "The middle of the square c is drawn from" },
    size: #{ value: 3.0, min: 0.01, max: 8.0, caption: "Launch Size", hint: "The side of the square c is drawn from: it should hold the set (3 at the defaults)" },
    budget: #{ value: 8, min: 1, max: 4096, caption: "Steps per Call", hint: "The most steps one call spends classifying a fresh c before it hides its point and goes on next call. Higher finds orbits in fewer calls but makes each call longer; too high and the GPU gives up on the frame" },
    color: #{ value: 0, choices: ["Along the orbit", "Escape time"], caption: "Color", hint: "The palette index: the point's place along its orbit, or its orbit's length over Max Iterations" },
};

const INFO = #{ title: "Buddhabrot", name: "buddhabrot" };

// The orbit being drawn (its c, its last point, how far along it is and
// how long it is), and while there is none the run classifying the next
// c (its point and its step count; -1: no c drawn yet). `drawing`: 1 while
// an orbit is drawn, 0 while one is sought.
fn init(p) {
    #{ cre: 0.0, cim: 0.0, zre: 0.0, zim: 0.0, n: 0.0, len: 0.0, wre: 0.0, wim: 0.0, k: -1.0, drawing: 0.0 }
}

// One step of the map.
fn buddhabrot_step(z, c, power) {
    if power == 2.0 { z * z + c } else { pow(z, power) + c }
}

fn variation(z, p) {
    let hidden = true;
    let out = z;
    let t = 0.0;
    // No orbit to draw: classify the next c, at most `budget` steps now.
    let steps = 0;
    while this.drawing < 0.5 && steps < p.budget {
        if this.k < 0.0 {
            let c = p.center + complex(rand() - 0.5, rand() - 0.5) * p.size;
            this.cre = c.re;
            this.cim = c.im;
            this.wre = 0.0;
            this.wim = 0.0;
            this.k = 0.0;
            // The main cardioid and the period-2 bulb, about nine tenths of
            // the set, never escape: known at once rather than after Max
            // Iterations steps (a z^2 + c fact; other powers run them).
            if p.power == 2.0 {
                let x = c.re - 0.25;
                let q = x * x + c.im * c.im;
                let inside = q * (q + x) <= 0.25 * c.im * c.im || (c.re + 1.0) * (c.re + 1.0) + c.im * c.im <= 0.0625;
                if inside {
                    this.k = p.max_iter.to_float() - 1.0;
                }
            }
        }
        let w = buddhabrot_step(complex(this.wre, this.wim), complex(this.cre, this.cim), p.power);
        this.wre = w.re;
        this.wim = w.im;
        this.k = this.k + 1.0;
        steps += 1;
        let escaped = w.norm_sqr() > p.bailout;
        if escaped || this.k >= p.max_iter.to_float() {
            // An escaped orbit draws its points up to the one that left:
            // that one lies past the bailout, and drawn it rings the
            // picture with every orbit's last step.
            let drawn = if escaped { this.k - 1.0 } else { this.k };
            let keep = if p.filter == 0 { escaped && this.k >= p.min_iter.to_float() } else if p.filter == 1 { !escaped } else { true };
            if keep && drawn > 0.0 {
                this.drawing = 1.0;
                this.zre = 0.0;
                this.zim = 0.0;
                this.n = 0.0;
                this.len = drawn;
            } else {
                this.k = -1.0;
            }
        }
    }
    // An orbit to draw: its next point.
    if this.drawing > 0.5 {
        let w = buddhabrot_step(complex(this.zre, this.zim), complex(this.cre, this.cim), p.power);
        this.zre = w.re;
        this.zim = w.im;
        this.n = this.n + 1.0;
        t = if p.color == 0 { this.n / this.len.max(1.0) } else { this.len / p.max_iter.to_float() };
        out = w;
        hidden = false;
        if this.n >= this.len {
            this.drawing = 0.0;
            this.k = -1.0;
        }
    }
    #{ z: out, color: t, hide: hidden }
}
