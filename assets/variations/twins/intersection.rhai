/// Random row-or-column tile blur — flips a coin to decide whether to tile
/// along rows or columns. On a row pass, X is shifted by `xtilesize ·
/// round(±xwidth · log(rand))` to a random nearby tile, while Y gets
/// piecewise fmod-folded around `xmod1`. Columns work analogously. Produces
/// grid-like tile-shifted blur patterns.
///
/// # Authors
/// - Brad Stefanov

// Intersection, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    xwidth: #{
        value: 5.0, min: -50.0, max: 50.0, free: true,
        caption: "X Width",
        hint: "How far the rows spread along X.",
    },
    xtilesize: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "X Tile",
        hint: "The size of the tiles along X.",
    },
    xmod1: #{
        value: 0.3, min: -10.0, max: 10.0, free: true,
        caption: "X Mod 1",
        hint: "How often the rows fold, together with X Mod 2.",
    },
    xmod2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "X Mod 2",
        hint: "How often the rows fold, together with X Mod 1.",
    },
    xheight: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "X Height",
        hint: "How tall the rows are.",
    },
    yheight: #{
        value: 5.0, min: -50.0, max: 50.0, free: true,
        caption: "Y Height",
        hint: "How far the columns are moved up and down.",
    },
    ytilesize: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "Y Tile",
        hint: "How tall the columns' tiles are.",
    },
    ymod1: #{
        value: 0.3, min: -10.0, max: 10.0, free: true,
        caption: "Y Mod 1",
        hint: "How often the columns fold, together with Y Mod 2.",
    },
    ymod2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Y Mod 2",
        hint: "How often the columns fold, together with Y Mod 1.",
    },
    ywidth: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "Y Width",
        hint: "How wide the columns are.",
    },
};

const INFO = #{ title: "Intersection", name: "rhai_intersection", category: "advanced_2d", phase: "any" };

fn prepare(p) {
    #{ xr1: p.xmod2 * p.xmod1, yr1: p.ymod2 * p.ymod1 }
}

fn variation(z, p, ctx) {
    let xwidth = p.xwidth;
    let xtilesize = p.xtilesize;
    let xmod1 = p.xmod1;
    let xheight = p.xheight;
    let yheight = p.yheight;
    let ytilesize = p.ytilesize;
    let ymod1 = p.ymod1;
    let ywidth = p.ywidth;
    let xr1 = p.xr1;
    let yr1 = p.yr1;
    let w = ctx.weight;
    let inv_w = 1.0 / (if abs(w) < 1.0e-30 { 1.0e-30 } else { w });
    let safe_xr1 = (if abs(xr1) < 1.0e-30 { 1.0e-30 } else { xr1 });
    let safe_yr1 = (if abs(yr1) < 1.0e-30 { 1.0e-30 } else { yr1 });
    let fx = 0.0;
    let fy = 0.0;
    if (rand() < 0.5) {
        let x_sign_choice = (if rand() < 0.5 { xwidth } else { -xwidth });
        let log_rand = ln(max(1.0e-30, rand()));
        fx = xtilesize * (z.re + round_even(x_sign_choice * log_rand));
        if (z.im > xmod1) {
            let v = z.im + xmod1;
            fy = xheight * (-xmod1 + (v - to_float(floor(v / safe_xr1)) * safe_xr1));
        } else if (z.im < -xmod1) {
            let v = xmod1 - z.im;
            fy = xheight * (xmod1 - (v - to_float(floor(v / safe_xr1)) * safe_xr1));
        } else {
            fy = xheight * z.im;
        }
    } else {
        let y_sign_choice = (if rand() < 0.5 { yheight } else { -yheight });
        let log_rand = ln(max(1.0e-30, rand()));
        fy = ytilesize * (z.im + round_even(y_sign_choice * log_rand));
        if (z.re > ymod1) {
            let v = z.re + ymod1;
            fx = ywidth * (-ymod1 + (v - to_float(floor(v / safe_yr1)) * safe_yr1));
        } else if (z.re < -ymod1) {
            let v = ymod1 - z.re;
            fx = ywidth * (ymod1 - (v - to_float(floor(v / safe_yr1)) * safe_yr1));
        } else {
            fx = ywidth * z.re;
        }
    }
    complex(fx * inv_w, fy * inv_w)
}
