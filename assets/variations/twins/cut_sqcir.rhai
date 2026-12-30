/// Square-to-circle morph tiling stencil mask.
///
/// # Authors
/// - Jesus Sosa

// Cut SqCir, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    mode: #{
        value: 1, choices: ["Affine Input", "Random Point"],
        caption: "Mode",
        hint: "What the pattern is cut from.\nAffine Input: The incoming points.\nRandom Point: Points spread evenly, to show the pattern itself.",
    },
    zoom: #{
        value: 2.0, min: 0.1, max: 50.0,
        caption: "Zoom",
        hint: "How small the pattern is. Larger repeats it more.",
    },
    invert: #{
        value: false,
        caption: "Invert",
        hint: "Keeps what would be hidden and hides the rest.",
    },
    power: #{
        value: 2.0, min: 0.0, max: 2.0,
        caption: "Power",
        hint: "The shape of the cells: 2 is a circle, larger is squarer, smaller is pinched into a star.",
    },
};

const INFO = #{ title: "Cut SqCir", name: "rhai_cut_sqcir", category: "plugin", phase: "any", replace: true };

fn variation(z, p, ctx) {
    let hide_v = ctx.hide;
    let mode = to_int(to_float(p.mode));
    let zoom = p.zoom;
    let invert = to_int(to_float(p.invert));
    let power = p.power;
    let x = 0.0;
    let y = 0.0;
    if (mode == 0) {
        x = z.re;
        y = z.im;
    } else {
        x = rand() - 0.5;
        y = rand() - 0.5;
    }
    let uvx = x * zoom;
    let uvy = y * zoom;
    let lhs = pow(abs(uvx - uvy), power) + pow(abs(uvy + uvx), power);
    let color = (if lhs <= 1.0 { 1 } else { 0 });
    let hidden = false;
    if (invert == 0) {
        if (color == 0) {
            x = 0.0;
            y = 0.0;
            hidden = true;
        }
    } else if (color == 1) {
        x = 0.0;
        y = 0.0;
        hidden = true;
    }
    hide_v = hidden;
    #{ z: complex(x, y), hide: hide_v }
}
