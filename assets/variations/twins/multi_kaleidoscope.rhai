/// Multi-emit kaleidoscope: all N sector copies plotted per iteration —
/// dihedral mirrors, log-spiral copy scaling, twist shear, movable
/// center; mono-equivalent brightness at any order.
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Multi Kaleidoscope, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    order: #{
        value: 6, min: 2, max: 16,
        caption: "Order",
        hint: "How many copies there are. The brightness stays the same.",
    },
    angle: #{
        value: 0.0, min: -360.0, max: 360.0, type: "angle",
        caption: "Angle",
        hint: "Turns the whole pattern.",
    },
    twist: #{
        value: 0.0, min: -360.0, max: 360.0, type: "angle",
        caption: "Twist",
        hint: "Turns each copy a little more than the last, for a swirl.",
    },
    spiral: #{
        value: 1.0, min: 0.5, max: 1.5,
        caption: "Spiral",
        hint: "Shrinks or grows each copy, for a spiral. 1 keeps them all the same size.",
    },
    mirror: #{
        value: false,
        caption: "Mirror",
        hint: "Mirrors every other copy, like a real kaleidoscope.",
    },
    cx: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Center X",
        hint: "Moves the center of the kaleidoscope sideways.",
    },
    cy: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Center Y",
        hint: "Moves the center of the kaleidoscope up or down.",
    },
    brightness: #{
        value: 1.0, min: 0.1, max: 4.0,
        caption: "Brightness",
        hint: "How bright the picture is. 1 leaves it as it was.",
    },
};

const INFO = #{ title: "Multi Kaleidoscope", name: "rhai_multi_kaleidoscope", category: "advanced_2d", z: "preserve_z", emits: 16 };

fn variation(z, p) {
    let order = clamp(u32(to_float(p.order)), u32(2), u32(16));
    let angle = p.angle * 0.01745329252;
    let twist = p.twist * 0.01745329252;
    let spiral = p.spiral;
    let mirror = to_float(p.mirror) > 0.5;
    let c = complex(p.cx, p.cy);
    let brightness = p.brightness;
    suppress_main();
    let v0 = z - c;
    let w = brightness / to_float(order);
    let step = 6.28318530718 / to_float(order);
    let scale = 1.0;
    for k_n in 0..to_int(order) {
        let k = u32(k_n);
        let v = v0;
        if (mirror && (k & u32(1)) == u32(1)) {
            v = complex(v.re, -v.im);
        }
        let a = angle + to_float(k) * (step + twist);
        let ca = cos(a);
        let sa = sin(a);
        v = complex(ca * v.re - sa * v.im, sa * v.re + ca * v.im) * scale;
        emit(c + v, w);
        scale = scale * spiral;
    }
    z
}

fn variation3(q, p) {
    let order = clamp(u32(to_float(p.order)), u32(2), u32(16));
    let angle = p.angle * 0.01745329252;
    let twist = p.twist * 0.01745329252;
    let spiral = p.spiral;
    let mirror = to_float(p.mirror) > 0.5;
    let c = complex(p.cx, p.cy);
    let brightness = p.brightness;
    suppress_main();
    let v0 = complex(q.x, q.y) - c;
    let w = brightness / to_float(order);
    let step = 6.28318530718 / to_float(order);
    let scale = 1.0;
    for k_n in 0..to_int(order) {
        let k = u32(k_n);
        let v = v0;
        if (mirror && (k & u32(1)) == u32(1)) {
            v = complex(v.re, -v.im);
        }
        let a = angle + to_float(k) * (step + twist);
        let ca = cos(a);
        let sa = sin(a);
        v = complex(ca * v.re - sa * v.im, sa * v.re + ca * v.im) * scale;
        let t1 = c + v;
        emit(vec3(t1.re, t1.im, q.z), w);
        scale = scale * spiral;
    }
    q
}
