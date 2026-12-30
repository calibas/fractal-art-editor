/// N-power spherical with random branch — combines a spherical inversion
/// `1/r^dist` with a random angular shift `n · 2π / ⌊|power|⌋` where `n =
/// ⌊power · rand⌋`. Equivalent to spherical-inverting the input and then
/// rotating by one of `⌊|power|⌋` random angles.
/// 
/// # Authors
/// - eralex61

// Spherical N, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    power: #{
        value: 1.0, min: -50.0, max: 50.0, free: true,
        caption: "Power",
        hint: "How many spokes there are.",
    },
    dist: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Distance",
        hint: "How the distance from the center is turned inside out. 1 is a plain inversion.",
    },
};

const INFO = #{ title: "Spherical N", name: "rhai_sphericaln", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let power = p.power;
    let dist = p.dist;
    let two_pi = 6.28318530717959;
    let safe_power_floor = max(1.0, to_float(floor(abs(power))));
    let r0 = sqrt(z.re * z.re + z.im * z.im);
    let R = pow(max(1.0e-30, r0), dist);
    let n = to_float(floor(power * rand()));
    let alpha = atan2(z.im, z.re) + n * two_pi / safe_power_floor;
    complex(cos(alpha) / max(1.0e-30, R), sin(alpha) / max(1.0e-30, R))
}
