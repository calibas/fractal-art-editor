/// Multi-emit stochastic blur: count jittered copies per iteration
/// (Gaussian / Disc / Ring / Streak kernels, elliptical aspect,
/// orientable), mono-equivalent brightness, count× faster convergence
/// than a one-sample blur.
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Spray Blur, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    count: #{
        value: 8, min: 1, max: 16,
        caption: "Count",
        hint: "How many copies each point leaves. More fills the blur in faster. Use it beside another variation, such as Linear at 1.",
    },
    radius: #{
        value: 0.15, min: 0.0, max: 2.0,
        caption: "Radius",
        hint: "The size of the blur.",
    },
    shape: #{
        value: 0, choices: ["Gaussian", "Disc", "Ring", "Streak"],
        caption: "Shape",
        hint: "The shape of the blur.\nGaussian: Soft.\nDisc: Flat, like an out-of-focus light.\nRing: A thin circle.\nStreak: A line along Angle, like motion.",
    },
    angle: #{
        value: 0.0, min: -360.0, max: 360.0, type: "angle",
        caption: "Angle",
        hint: "Turns the blur. For Streak, and for any shape squashed by Aspect.",
    },
    aspect: #{
        value: 1.0, min: 0.05, max: 4.0,
        caption: "Aspect",
        hint: "Squashes the blur along Angle. 1 is round; lower is flatter.",
    },
    brightness: #{
        value: 1.0, min: 0.1, max: 4.0,
        caption: "Brightness",
        hint: "How bright the blur is. 1 leaves the brightness as it was; very low values with a high Count can vanish.",
    },
};

const INFO = #{ title: "Spray Blur", name: "rhai_spray_blur", category: "advanced_2d", phase: "post", slow: ["count"], z: "preserve_z", emits: 16 };

fn spray_blur_offset(shape, radius) {
    if (shape == u32(0)) {
        let theta = rand() * 6.28318530718;
        let r = rand() + rand() + rand() + rand() - 2.0;
        return radius * r * complex(cos(theta), sin(theta));
    }
    if (shape == u32(1)) {
        let theta = rand() * 6.28318530718;
        let r = radius * sqrt(rand());
        return r * complex(cos(theta), sin(theta));
    }
    if (shape == u32(2)) {
        let theta = rand() * 6.28318530718;
        return radius * complex(cos(theta), sin(theta));
    }
    complex(radius * (rand() * 2.0 - 1.0), 0.0)
}

fn variation(z, p) {
    let count = clamp(u32(to_float(p.count)), u32(1), u32(16));
    let radius = p.radius;
    let shape = u32(to_float(p.shape));
    let angle = p.angle * 0.01745329252;
    let aspect = p.aspect;
    let brightness = p.brightness;
    suppress_main();
    let w = brightness / to_float(count);
    let ca = cos(angle);
    let sa = sin(angle);
    for k_n in 0..to_int(count) {
        let k = u32(k_n);
        let o = spray_blur_offset(shape, radius);
        o = complex(o.re, o.im * aspect);
        o = complex(ca * o.re - sa * o.im, sa * o.re + ca * o.im);
        emit_offset(o, w);
    }
    z
}

fn variation3(v, p) {
    let count = clamp(u32(to_float(p.count)), u32(1), u32(16));
    let radius = p.radius;
    let shape = u32(to_float(p.shape));
    let angle = p.angle * 0.01745329252;
    let aspect = p.aspect;
    let brightness = p.brightness;
    suppress_main();
    let w = brightness / to_float(count);
    let ca = cos(angle);
    let sa = sin(angle);
    for k_n in 0..to_int(count) {
        let k = u32(k_n);
        let o = spray_blur_offset(shape, radius);
        o = complex(o.re, o.im * aspect);
        o = complex(ca * o.re - sa * o.im, sa * o.re + ca * o.im);
        emit_offset(vec3(o.re, o.im, 0.0), w);
    }
    v
}
