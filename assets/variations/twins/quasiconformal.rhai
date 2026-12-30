/// Quasiconformal warp: an exact log-affine map or a spatially-varying
/// Beltrami field.
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Quasiconformal, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    power: #{
        value: 1.0, min: -4.0, max: 4.0, free: true,
        caption: "Power",
        hint: "How the picture opens out from the center. With Field, how many times the stretch turns going around once.",
    },
    spiral: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "Spiral",
        hint: "How strongly the picture spirals. With Field, how the stretch turns with distance.",
    },
    dilation: #{
        value: 0.35, min: 0.0, max: 0.98,
        caption: "Dilation",
        hint: "How far circles are squashed into ellipses. 0 keeps them round.",
    },
    stretch_angle: #{
        value: 0.0, min: -360.0, max: 360.0, type: "angle",
        caption: "Stretch Angle",
        hint: "Which way the ellipses point.",
    },
    cx: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Center X",
        hint: "Moves the center of the effect along X.",
    },
    cy: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Center Y",
        hint: "Moves the center of the effect along Y.",
    },
    mode: #{
        value: 0, choices: ["Exact", "Field"],
        caption: "Mode",
        hint: "How the stretch is laid out.\nExact: The same everywhere, for a clean spiral.\nField: Turning from place to place, for a swirl.",
    },
    dc_mode: #{
        value: 0, choices: ["Off", "Orientation", "Phase"],
        caption: "Color Mode",
        hint: "What colors the points. Needs the transform's Direct Color above 0.\nOrientation: Which way the stretch points.\nPhase: How far along the spiral they are.",
    },
    dc_scale: #{
        value: 1.0, min: 0.1, max: 8.0,
        caption: "Color Scale",
        hint: "How far apart the colors are.",
    },
};

const INFO = #{ title: "Quasiconformal", name: "rhai_quasiconformal", category: "advanced_2d" };

fn variation(z, p, ctx) {
    let color = ctx.color;
    let qc_in = z;
    let power = p.power;
    let spiral = p.spiral;
    let k = clamp(p.dilation, 0.0, 0.98);
    let psi = p.stretch_angle * 0.01745329252;
    let cx = p.cx;
    let cy = p.cy;
    let mode = u32(to_float(p.mode));
    let dc_mode = u32(to_float(p.dc_mode));
    let dc_scale = p.dc_scale;
    let zx = qc_in.re - cx;
    let zy = qc_in.im - cy;
    let big_l = 0.5 * ln(max(1.0e-20, zx * zx + zy * zy));
    let theta = atan2(zy, zx);
    let outx = 0.0;
    let outy = 0.0;
    let beta = 0.0;
    let phase_out = 0.0;
    if (mode == u32(0)) {
        let cps = cos(psi);
        let sps = sin(psi);
        let mr = k * (power * cps - spiral * sps);
        let mi = k * (power * sps + spiral * cps);
        let re_omega = (power + mr) * big_l + (mi - spiral) * theta;
        let im_omega = (spiral + mi) * big_l + (power - mr) * theta;
        let rr = exp(re_omega);
        outx = cx + rr * cos(im_omega);
        outy = cy + rr * sin(im_omega);
        beta = psi + 2.0 * theta;
        phase_out = im_omega;
    } else {
        let ph = power * theta + spiral * big_l + psi;
        let mur = k * cos(ph);
        let mui = k * sin(ph);
        outx = cx + zx + (mur * zx + mui * zy);
        outy = cy + zy + (mui * zx - mur * zy);
        beta = ph;
        phase_out = atan2(outy - cy, outx - cx);
    }
    if (dc_mode == u32(1)) {
        color = fract(beta * 0.15915494309 * dc_scale);
    } else if (dc_mode == u32(2)) {
        color = fract(phase_out * 0.15915494309 * dc_scale);
    }
    #{ z: complex(outx, outy), color: color }
}
