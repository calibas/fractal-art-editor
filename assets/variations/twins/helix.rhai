/// 3D helix — winds the (x, y) coordinates around the Z axis with the given
/// frequency and width. In 2D mode (z = 0) collapses to a simple horizontal
/// shift by `width`.
///
/// # Authors
/// - Zy0rg

// Helix, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    frequency: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Frequency",
        hint: "How many turns the helix makes for its height.",
    },
    width: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "Width",
        hint: "How wide the helix is.",
    },
};

const INFO = #{ title: "Helix", name: "rhai_helix", category: "full_3d", phase: "any" };

fn variation(z, p) {
    let width = p.width;
    complex(z.re + width, z.im)
}

fn variation3(v, p) {
    let two_pi = 6.28318530717959;
    let frequency = p.frequency;
    let width = p.width;
    let phase = v.z * two_pi * frequency;
    vec3(v.x + cos(phase) * width, v.y + sin(phase) * width, v.z)
}
