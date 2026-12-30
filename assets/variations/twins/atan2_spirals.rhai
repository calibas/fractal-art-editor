/// 14-parameter atan2-driven spiral generator — combines two `atan2` calls
/// (one over per-power radial terms, one over per-divisor xy positions) and
/// a sine wrap, with separate weights and offsets per component. X output
/// is mirrored across `±π` based on the sign of x.
///
/// # Authors
/// - Whittaker Courtney

// Atan2 Spirals, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    r_mult: #{
        value: 1.5, min: -10.0, max: 10.0, free: true,
        caption: "R Mult",
        hint: "How much the distance counts in the first turn.",
    },
    r_add: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "R Add",
        hint: "Shifts the first turn.",
    },
    xy2_mult: #{
        value: 1.125, min: -10.0, max: 10.0, free: true,
        caption: "XY² Mult",
        hint: "How much the bent distance counts in the first turn.",
    },
    xy2_add: #{
        value: 0.132, min: -10.0, max: 10.0, free: true,
        caption: "XY² Add",
        hint: "Moves where the first turn happens.",
    },
    x_mult: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "X Mult",
        hint: "How strongly the first turn moves X.",
    },
    x_add: #{
        value: 0.25, min: -10.0, max: 10.0, free: true,
        caption: "X Add",
        hint: "Moves the result along X.",
    },
    yx_div: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "YX Div",
        hint: "Stretches the second turn along X.",
    },
    yx_add: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "YX Add",
        hint: "Moves the center of the second turn along X.",
    },
    yy_div: #{
        value: 1.25, min: -10.0, max: 10.0, free: true,
        caption: "YY Div",
        hint: "Stretches the second turn along Y.",
    },
    yy_add: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "YY Add",
        hint: "Moves the center of the second turn along Y.",
    },
    sin_add: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "Sin Add",
        hint: "Shifts the waves around the second turn.",
    },
    y_mult: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Y Mult",
        hint: "How tall the result is.",
    },
    r_power: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "R Power",
        hint: "How the distance from the center is bent.",
    },
    x2y2_pow: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "X²Y² Pow",
        hint: "How the second distance is bent.",
    },
};

const INFO = #{ title: "Atan2 Spirals", name: "rhai_atan2_spirals", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let r_mult = p.r_mult;
    let r_add = p.r_add;
    let xy2_mult = p.xy2_mult;
    let xy2_add = p.xy2_add;
    let x_mult = p.x_mult;
    let x_add = p.x_add;
    let yx_div = p.yx_div;
    let yx_add = p.yx_add;
    let yy_div = p.yy_div;
    let yy_add = p.yy_add;
    let sin_add = p.sin_add;
    let y_mult = p.y_mult;
    let r_power = p.r_power;
    let x2y2_pow = p.x2y2_pow;
    let pi = 3.14159265358979;
    let r2 = max(1.0e-30, z.re * z.re + z.im * z.im);
    let xy2 = pow(r2, x2y2_pow);
    let r = pow(r2, r_power);
    let fx = x_mult * atan2(r * r_mult + r_add, xy2 * xy2_mult + xy2_add) + x_add;
    let safe_yy = (if abs(yy_div) < 1.0e-30 { 1.0e-30 } else { yy_div });
    let safe_yx = (if abs(yx_div) < 1.0e-30 { 1.0e-30 } else { yx_div });
    let fy = sin(atan2(z.im / safe_yy + yy_add, z.re / safe_yx + yx_add) + sin_add) * y_mult;
    let out_x = (if z.re >= 0.0 { -fx + pi } else { fx - pi });
    complex(out_x, fy)
}
