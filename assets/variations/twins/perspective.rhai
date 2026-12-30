/// 2D perspective projection — applies a perspective foreshortening with `t
/// = 1 / (dist − y · sin(angle·π/2))`, then emits `(dist · x · t, dist ·
/// cos(angle·π/2) · y · t)`. The `angle` parameter tilts the projection
/// plane; `dist` sets the viewing distance.
///
/// # Authors
/// - Scott Draves

// Perspective, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    angle: #{
        value: 0.62, min: -10.0, max: 10.0, free: true,
        caption: "Angle",
        hint: "How far the picture is tilted away from you, in quarter turns. 0 is flat.",
    },
    dist: #{
        value: 2.2, min: -10.0, max: 10.0, free: true,
        caption: "Dist",
        hint: "How far away the picture is seen from. Farther gives a milder perspective.",
    },
};

const INFO = #{ title: "Perspective", name: "rhai_perspective", category: "advanced_2d", phase: "any" };

fn prepare(p) {
    let pi_2 = 1.5707963267948966;
    let ang = p.angle * pi_2;
    #{ vsin: sin(ang), vfcos: p.dist * cos(ang) }
}

fn variation(z, p) {
    let dist = p.dist;
    let vsin = p.vsin;
    let vfcos = p.vfcos;
    let d = dist - z.im * vsin;
    let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
    let t = 1.0 / safe_d;
    complex(dist * z.re * t, vfcos * z.im * t)
}
