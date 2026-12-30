/// Inside a unit disc the points rotate and twist; outside the disc they're
/// pushed away from the center. Produces a layered, plate-like swirl.
///
/// # Authors
/// - Apophysis Plugin Pack

// LazySusan, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    spin: #{
        value: 0.0, min: -360.0, max: 360.0, type: "angle",
        caption: "Spin",
        hint: "How far points inside the circle turn.",
    },
    space: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Space",
        hint: "Pushes points outside the circle away from it.",
    },
    twist: #{
        value: 0.0, min: -5.0, max: 5.0, free: true,
        caption: "Twist",
        hint: "Turns the inside a little more, most strongly in the middle.",
    },
    x: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "X Offset",
        hint: "Moves the center of rotation sideways.",
    },
    y: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Y Offset",
        hint: "Moves the center of rotation up or down.",
    },
};

const INFO = #{ title: "LazySusan", name: "rhai_lazysusan", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let PI = 3.14159265359;
    let spin = p.spin * PI() / 180.0;
    let space = p.space;
    let twist = p.twist;
    let x_offset = p.x;
    let y_offset = p.y;
    let x = z.re - x_offset;
    let y = z.im + y_offset;
    let r = sqrt(x * x + y * y);
    if (r < 1.0) {
        let a = atan2(y, x) + spin + twist * (1.0 - r);
        complex(r * cos(a) + x_offset, r * sin(a) - y_offset)
    } else {
        let r_scale = 1.0 + space / (r + 1.0e-6);
        complex(r_scale * x + x_offset, r_scale * y - y_offset)
    }
}
