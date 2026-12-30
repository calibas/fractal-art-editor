/// A 4D camera for the quaternion variations (rotates the full q =
/// (x,y,z,w) before projection).
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Quaternion Camera (4D), the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    cam_x: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "Camera X",
        hint: "Moves the camera along X.",
    },
    cam_y: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "Camera Y",
        hint: "Moves the camera along Y.",
    },
    cam_z: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "Camera Z",
        hint: "Moves the camera along Z.",
    },
    cam_w: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "Camera W",
        hint: "Moves the camera through the fourth dimension. Animate it to fly through the shape.",
    },
    rot_xw: #{
        value: 0.0, min: -3.1416, max: 3.1416, free: true, type: "radians",
        caption: "Rotate XW",
        hint: "Turns the view into the fourth dimension.",
    },
    rot_yw: #{
        value: 0.0, min: -3.1416, max: 3.1416, free: true, type: "radians",
        caption: "Rotate YW",
        hint: "Turns the view into the fourth dimension, with Y.",
    },
    rot_zw: #{
        value: 0.0, min: -3.1416, max: 3.1416, free: true, type: "radians",
        caption: "Rotate ZW",
        hint: "Turns the view into the fourth dimension, with Z.",
    },
    persp: #{
        value: 1.0, min: 0.0, max: 4.0,
        caption: "Perspective",
        hint: "How strongly the fourth dimension shrinks what is farther away. 0 is flat; higher hides what is behind the camera.",
    },
    w_depth: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "W to Depth",
        hint: "Turns the fourth dimension into depth, so blur, fog and fading follow it. 0 is off.",
    },
    model: #{
        value: 0, choices: ["Off", "Poincaré H3", "Half-Space H3", "Poincaré H4", "Half-Space H4"],
        caption: "Hyperbolic Model",
        hint: "For the honeycombs with their Beltrami–Klein projection: shows them in another model. Poincaré is a ball, Half-Space sits above a floor.",
    },
};

const INFO = #{ title: "Quaternion Camera (4D)", name: "rhai_quaternion_camera", category: "advanced_2d" };

fn variation(z, p, ctx) {
    let hidden = ctx.hide;
    #{ z: z, hide: hidden }
}

fn variation3(v, p, ctx) {
    let hidden = ctx.hide;
    let w_out = 0.0;
    let qin = vec4(v.x, v.y, v.z, ctx.w);
    let model = u32(to_float(p.model));
    if (model == u32(1) || model == u32(2)) {
        let b = vec3(qin.x, qin.y, qin.z);
        let r2 = min(dot(b, b), 1.0 - 1.0e-6);
        let t = 1.0 / sqrt(1.0 - r2);
        if (model == u32(1)) {
            let t1 = b * (t / (1.0 + t));
            qin = vec4(t1.x, t1.y, t1.z, qin.w);
        } else {
            let dz = max(1.0e-6, 1.0 - b.z);
            qin = vec4(b.x / dz, b.y / dz, 1.0 / (t * dz), qin.w);
        }
    } else if (model == u32(3) || model == u32(4)) {
        let b4 = qin;
        let r2 = min((b4.x * b4.x + b4.y * b4.y + b4.z * b4.z + b4.w * b4.w), 1.0 - 1.0e-6);
        let t = 1.0 / sqrt(1.0 - r2);
        if (model == u32(3)) {
            qin = b4 * (t / (1.0 + t));
        } else {
            let dw = max(1.0e-6, 1.0 - b4.w);
            qin = vec4(b4.x / dw, b4.y / dw, b4.z / dw, 1.0 / (t * dw));
        }
    }
    let q = qin - vec4(p.cam_x, p.cam_y, p.cam_z, p.cam_w);
    let axw = p.rot_xw;
    let cxw = cos(axw);
    let sxw = sin(axw);
    q = vec4(cxw * q.x + sxw * q.w, q.y, q.z, cxw * q.w - sxw * q.x);
    let ayw = p.rot_yw;
    let cyw = cos(ayw);
    let syw = sin(ayw);
    q = vec4(q.x, cyw * q.y + syw * q.w, q.z, cyw * q.w - syw * q.y);
    let azw = p.rot_zw;
    let czw = cos(azw);
    let szw = sin(azw);
    q = vec4(q.x, q.y, czw * q.z + szw * q.w, czw * q.w - szw * q.z);
    w_out = q.w;
    let wd = p.w_depth;
    q.z = q.z + wd * q.w;
    let persp = p.persp;
    if (persp < 1.0e-6) {
        return #{ z: vec3(q.x, q.y, q.z), hide: hidden, w: w_out };
    }
    let denom = 1.0 - persp * q.w;
    if (denom < 1.0e-3) {
        hidden = true;
        return #{ z: vec3(q.x, q.y, q.z), hide: hidden, w: w_out };
    }
    #{ z: vec3(q.x, q.y, q.z) / denom, hide: hidden, w: w_out }
}
