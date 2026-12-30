/// Rotated absolute-value cross (45° fold) stencil mask.
///
/// # Authors
/// - Jesus Sosa

// Cut X, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    mode: #{
        value: 1, choices: ["Affine Input", "Random Point"],
        caption: "Mode",
        hint: "What the pattern is cut from.\nAffine Input: The incoming points.\nRandom Point: Points spread evenly, to show the pattern itself.",
    },
    zoom: #{
        value: 1.0, min: -50.0, max: 50.0, free: true,
        caption: "Zoom",
        hint: "How small the pattern is. Larger repeats it more.",
    },
    invert: #{
        value: false,
        caption: "Invert",
        hint: "Keeps what would be hidden and hides the rest.",
    },
    size: #{
        value: 0.1, min: -10.0, max: 10.0, free: true,
        caption: "Size",
        hint: "How thick the crosses' arms are.",
    },
};

const INFO = #{ title: "Cut X", name: "rhai_cut_x", category: "plugin", phase: "any", replace: true };

fn variation(z, p, ctx) {
    let hide_v = ctx.hide;
    let mode = to_int(to_float(p.mode));
    let zoom = p.zoom;
    let invert = to_int(to_float(p.invert));
    let size = p.size;
    let PI = 3.14159265359;
    let x = 0.0;
    let y = 0.0;
    if (mode == 0) {
        x = z.re;
        y = z.im;
    } else {
        x = rand() - 0.5;
        y = rand() - 0.5;
    }
    let t1 = complex(x, y) * zoom;
    let st = complex(abs(t1.re), abs(t1.im));
    let ca = cos(PI() / 4.0);
    let sa = sin(PI() / 4.0);
    st = complex(ca * st.re - sa * st.im, sa * st.re + ca * st.im);
    st = complex(abs(st.re), abs(st.im));
    let t2 = st.im - size;
    let t3 = clamp((t2 - 0.0) / (0.009 - 0.0), 0.0, 1.0);
    let line = (t3 * t3 * (3.0 - 2.0 * t3));
    let color = mix(0.0, 1.0, line);
    let hidden = false;
    if (invert == 0) {
        if (color < 0.1) {
            x = 0.0;
            y = 0.0;
            hidden = true;
        }
    } else if (color >= 0.1) {
        x = 0.0;
        y = 0.0;
        hidden = true;
    }
    hide_v = hidden;
    #{ z: complex(x, y), hide: hide_v }
}
