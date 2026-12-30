// Infinite Waves, the built-in colouring's twin (Kalles Fraktaler's
// multi-wave colouring, `KF_InfiniteWaves`): no palette, but sinusoids of
// the iteration value, each driving the hue, the saturation or the
// brightness, the waves on each part averaged. A wave of period P is
// sin(pi iter / P) / 2 + 1/2; a negative period the constant -P / 100.

const PARAMS = #{
    scale: #{
        value: 1.0, min: 0.0001, max: 100.0, exponential: true,
        caption: "Scale",
        hint: "How closely the waves are packed.",
    },
    offset: #{
        value: 0.0, min: -10000.0, max: 10000.0,
        caption: "Offset",
        hint: "Moves the colors along the palette.",
    },
    smooth: #{
        value: 1, choices: ["Stepped", "Smooth"],
        caption: "Waves",
        hint: "How the waves are drawn.\nStepped: In flat bands.\nSmooth: Blended.",
    },
    blend: #{
        value: 0, choices: ["Off", "Half"],
        caption: "Palette",
        hint: "Half mixes the palette into the waves.",
    },
    wave1: #{
        value: 100.0, min: -100.0, max: 100000.0,
        caption: "Wave 1",
        hint: "How many iterations half a wave takes. 0 turns the wave off; negative values add a fixed amount instead.",
    },
    wave1_channel: #{
        value: 0, choices: ["Hue", "Saturation", "Brightness"],
        caption: "Wave 1 drives",
        hint: "What the wave changes. Waves on the same part are averaged.",
    },
    wave2: #{
        value: 111.0, min: -100.0, max: 100000.0,
        caption: "Wave 2",
        hint: "How many iterations half a wave takes. 0 turns the wave off; negative values add a fixed amount instead.",
    },
    wave2_channel: #{
        value: 1, choices: ["Hue", "Saturation", "Brightness"],
        caption: "Wave 2 drives",
        hint: "What the wave changes. Waves on the same part are averaged.",
    },
    wave3: #{
        value: 123.0, min: -100.0, max: 100000.0,
        caption: "Wave 3",
        hint: "How many iterations half a wave takes. 0 turns the wave off; negative values add a fixed amount instead.",
    },
    wave3_channel: #{
        value: 2, choices: ["Hue", "Saturation", "Brightness"],
        caption: "Wave 3 drives",
        hint: "What the wave changes. Waves on the same part are averaged.",
    },
    wave4: #{
        value: 0.0, min: -100.0, max: 100000.0,
        caption: "Wave 4",
        hint: "How many iterations half a wave takes. 0 turns the wave off; negative values add a fixed amount instead.",
    },
    wave4_channel: #{
        value: 0, choices: ["Hue", "Saturation", "Brightness"],
        caption: "Wave 4 drives",
        hint: "What the wave changes. Waves on the same part are averaged.",
    },
    wave5: #{
        value: 0.0, min: -100.0, max: 100000.0,
        caption: "Wave 5",
        hint: "How many iterations half a wave takes. 0 turns the wave off; negative values add a fixed amount instead.",
    },
    wave5_channel: #{
        value: 0, choices: ["Hue", "Saturation", "Brightness"],
        caption: "Wave 5 drives",
        hint: "What the wave changes. Waves on the same part are averaged.",
    },
    wave6: #{
        value: 0.0, min: -100.0, max: 100000.0,
        caption: "Wave 6",
        hint: "How many iterations half a wave takes. 0 turns the wave off; negative values add a fixed amount instead.",
    },
    wave6_channel: #{
        value: 0, choices: ["Hue", "Saturation", "Brightness"],
        caption: "Wave 6 drives",
        hint: "What the wave changes. Waves on the same part are averaged.",
    },
};

const INFO = #{ title: "Infinite Waves", description: "No palette: sine waves of the iteration value drive the hue, the saturation and the brightness, as Kalles Fraktaler's multi-wave coloring does.", region: "outside" };

// A wave at the iteration value: sin(pi iter / period), its argument
// reduced to a turn first so a large count keeps its phase in f32.
fn wave(period, iter) {
    if period < 0.0 {
        -period / 100.0
    } else {
        sin(6.2831855 * fract(iter / (2.0 * period))) * 0.5 + 0.5
    }
}

// One part of hsv2rgb (lolengine), as Kalles Fraktaler has it: `k` the
// part's offset, mix written as WGSL's.
fn hsv_part(hue, sat, val, k) {
    let q = abs(fract(hue + k) * 6.0 - 3.0);
    val * (1.0 + (clamp(q - 1.0, 0.0, 1.0) - 1.0) * sat)
}

// Kalles Fraktaler's iteration value.
fn finish(s, z, p, ctx) {
    (to_float(ctx.numiter) + 1.0 - ctx.escape_fraction) * p.scale + p.offset
}

fn color(s, z, p, ctx) {
    let iter = if p.smooth == 1 { ctx.value } else { to_float(floor(ctx.value)) };
    // Each wave on its part, in order; a period of 0 is no wave.
    let hue_sum = 0.0;
    let hue_n = 0.0;
    let sat_sum = 0.0;
    let sat_n = 0.0;
    let val_sum = 0.0;
    let val_n = 0.0;
    if p.wave1 != 0.0 {
        let g = wave(p.wave1, iter);
        if p.wave1_channel == 0 {
            hue_sum = hue_sum + g;
            hue_n = hue_n + 1.0;
        } else if p.wave1_channel == 1 {
            sat_sum = sat_sum + g;
            sat_n = sat_n + 1.0;
        } else {
            val_sum = val_sum + g;
            val_n = val_n + 1.0;
        }
    }
    if p.wave2 != 0.0 {
        let g = wave(p.wave2, iter);
        if p.wave2_channel == 0 {
            hue_sum = hue_sum + g;
            hue_n = hue_n + 1.0;
        } else if p.wave2_channel == 1 {
            sat_sum = sat_sum + g;
            sat_n = sat_n + 1.0;
        } else {
            val_sum = val_sum + g;
            val_n = val_n + 1.0;
        }
    }
    if p.wave3 != 0.0 {
        let g = wave(p.wave3, iter);
        if p.wave3_channel == 0 {
            hue_sum = hue_sum + g;
            hue_n = hue_n + 1.0;
        } else if p.wave3_channel == 1 {
            sat_sum = sat_sum + g;
            sat_n = sat_n + 1.0;
        } else {
            val_sum = val_sum + g;
            val_n = val_n + 1.0;
        }
    }
    if p.wave4 != 0.0 {
        let g = wave(p.wave4, iter);
        if p.wave4_channel == 0 {
            hue_sum = hue_sum + g;
            hue_n = hue_n + 1.0;
        } else if p.wave4_channel == 1 {
            sat_sum = sat_sum + g;
            sat_n = sat_n + 1.0;
        } else {
            val_sum = val_sum + g;
            val_n = val_n + 1.0;
        }
    }
    if p.wave5 != 0.0 {
        let g = wave(p.wave5, iter);
        if p.wave5_channel == 0 {
            hue_sum = hue_sum + g;
            hue_n = hue_n + 1.0;
        } else if p.wave5_channel == 1 {
            sat_sum = sat_sum + g;
            sat_n = sat_n + 1.0;
        } else {
            val_sum = val_sum + g;
            val_n = val_n + 1.0;
        }
    }
    if p.wave6 != 0.0 {
        let g = wave(p.wave6, iter);
        if p.wave6_channel == 0 {
            hue_sum = hue_sum + g;
            hue_n = hue_n + 1.0;
        } else if p.wave6_channel == 1 {
            sat_sum = sat_sum + g;
            sat_n = sat_n + 1.0;
        } else {
            val_sum = val_sum + g;
            val_n = val_n + 1.0;
        }
    }
    let hue = hue_sum / max(hue_n, 1.0);
    let sat = sat_sum / max(sat_n, 1.0);
    let val = val_sum / max(val_n, 1.0);
    let r = hsv_part(hue, sat, val, 1.0);
    let g = hsv_part(hue, sat, val, 2.0 / 3.0);
    let b = hsv_part(hue, sat, val, 1.0 / 3.0);
    // Half the palette mixed back in, a cycle per 1024, in display space.
    let mixed = if p.blend == 1 {
        let pal = palette_srgb(fract(ctx.value / 1024.0));
        vec3(r + (pal.x - r) * 0.5, g + (pal.y - g) * 0.5, b + (pal.z - b) * 0.5)
    } else {
        vec3(r, g, b)
    };
    // Display space, decoded as the palette is.
    vec3(pow(max(mixed.x, 0.0), 2.2), pow(max(mixed.y, 0.0), 2.2), pow(max(mixed.z, 0.0), 2.2))
}
