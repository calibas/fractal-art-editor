/// Newer version of `bwraps` (v7) — same Bubble Wrap algorithm as the
/// original (each grid cell hosts a bubble; inside the bubble the input
/// twists toward the cell center, outside it passes through), but with an
/// updated `g2 = gain² + ε` formula instead of the old `g2 = gain² / radius
/// + ε`. The difference shows up at small `gain` values where the bubbles
/// fill the cells differently.
///
/// # Authors
/// - slobo777

// BWraps 7, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    cellsize: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cell Size",
        hint: "How large the cells are.",
    },
    space: #{
        value: 0.0, min: -1.0, max: 1.0, free: true,
        caption: "Space",
        hint: "How much space is left between the bubbles.",
    },
    gain: #{
        value: 2.0, min: -5.0, max: 5.0, free: true,
        caption: "Gain",
        hint: "The size of the bubbles and how strongly they twist.",
    },
    inner_twist: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "Inner Twist",
        hint: "How far each bubble is twisted in its middle.",
    },
    outer_twist: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "Outer Twist",
        hint: "How far each bubble is twisted at its edge.",
    },
};

const INFO = #{ title: "BWraps 7", name: "rhai_bwraps7", category: "advanced_2d", phase: "any" };

fn prepare(p) {
    let cellsize = p.cellsize;
    let space = p.space;
    let gain = p.gain;
    let out = array(3, 0.0);
    if (abs(cellsize) < 1.0e-30) {
        out[0] = 0.0;
        out[1] = 0.0;
        out[2] = 0.0;
    } else {
        let radius = 0.5 * (cellsize / (1.0 + space * space));
        let g2 = gain * gain + 1.0e-6;
        let max_bubble = g2 * radius;
        if (max_bubble > 2.0) {
            max_bubble = 1.0;
        } else {
            max_bubble = max_bubble * (1.0 / ((max_bubble * max_bubble) * 0.25 + 1.0));
        }
        out[0] = g2;
        out[1] = radius * radius;
        out[2] = radius / max(1.0e-30, max_bubble);
    }
    #{ g2: out[0], r2: out[1], rfactor: out[2] }
}

fn variation(z, p) {
    let cellsize = p.cellsize;
    let inner_twist = p.inner_twist;
    let outer_twist = p.outer_twist;
    let g2 = p.g2;
    let r2 = p.r2;
    let rfactor = p.rfactor;
    if (abs(cellsize) < 1.0e-30) {
        return z;
    }
    let cx = (to_float(floor(z.re / cellsize)) + 0.5) * cellsize;
    let cy = (to_float(floor(z.im / cellsize)) + 0.5) * cellsize;
    let lx = z.re - cx;
    let ly = z.im - cy;
    if ((lx * lx + ly * ly) > r2) {
        return z;
    }
    lx = lx * g2;
    ly = ly * g2;
    let rb = rfactor / ((lx * lx + ly * ly) * 0.25 + 1.0);
    lx = lx * rb;
    ly = ly * rb;
    let rr = (lx * lx + ly * ly) / r2;
    let theta = inner_twist * (1.0 - rr) + outer_twist * rr;
    let st = sin(theta);
    let ct = cos(theta);
    complex(cx + ct * lx + st * ly, cy - st * lx + ct * ly)
}
