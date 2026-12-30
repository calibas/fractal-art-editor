/// Pushes positive-X points and negative-X points apart by `x`, and same
/// for Y. Creates a gap down the middle along each axis.
///
/// # Authors
/// - Apophysis Plugin Pack

// Splits, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    x: #{
        value: 0.4, min: -2.0, max: 2.0, free: true,
        caption: "X",
        hint: "Pushes the left and right halves apart.",
    },
    y: #{
        value: 0.4, min: -2.0, max: 2.0, free: true,
        caption: "Y",
        hint: "Pushes the upper and lower halves apart.",
    },
    lshear: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Left Shear",
        hint: "Slides the left half up or down.",
    },
    rshear: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Right Shear",
        hint: "Slides the right half up or down, the other way.",
    },
    ushear: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Up Shear",
        hint: "Slides the upper half sideways.",
    },
    dshear: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Down Shear",
        hint: "Slides the lower half sideways, the other way.",
    },
};

const INFO = #{ title: "Splits", name: "rhai_splits", category: "advanced_2d", phase: "any", inverse_branches: 4 };

fn variation(z, p) {
    let splits_x = p.x;
    let splits_y = p.y;
    let lshear = p.lshear;
    let rshear = p.rshear;
    let ushear = p.ushear;
    let dshear = p.dshear;
    let px = (if z.re >= 0.0 { z.re + splits_x } else { z.re - splits_x }) + (if z.im >= 0.0 { ushear } else { -dshear });
    let py = (if z.im >= 0.0 { z.im + splits_y } else { z.im - splits_y }) + (if z.re >= 0.0 { rshear } else { -lshear });
    complex(px, py)
}

fn inverse(z, p, branch) {
    let east = (branch & 1) == 1;
    let north = (branch & 2) == 2;
    let dx = (if east { p.x } else { -p.x }) + (if north { p.ushear } else { -p.dshear });
    let dy = (if north { p.y } else { -p.y }) + (if east { p.rshear } else { -p.lshear });
    let u = complex(z.re - dx, z.im - dy);
    if (u.re >= 0.0) == east && (u.im >= 0.0) == north {
        u
    } else {
        no_preimage()
    }
}
