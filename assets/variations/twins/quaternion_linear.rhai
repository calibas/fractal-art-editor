/// A full 4D affine q' = M·q + t on the point q = (x,y,z,w).
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Quaternion Linear, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    m00: #{
        value: 1.0, min: -2.0, max: 2.0, free: true,
        caption: "M00 (x'<-x)",
        hint: "One number of the four-dimensional matrix: how much X goes into X.",
    },
    m01: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M01 (x'<-y)",
        hint: "How much Y goes into X.",
    },
    m02: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M02 (x'<-z)",
        hint: "How much Z goes into X.",
    },
    m03: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M03 (x'<-w)",
        hint: "How much the fourth dimension goes into X. 3D only.",
    },
    m10: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M10 (y'<-x)",
        hint: "How much X goes into Y.",
    },
    m11: #{
        value: 1.0, min: -2.0, max: 2.0, free: true,
        caption: "M11 (y'<-y)",
        hint: "How much Y goes into Y.",
    },
    m12: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M12 (y'<-z)",
        hint: "How much Z goes into Y.",
    },
    m13: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M13 (y'<-w)",
        hint: "How much the fourth dimension goes into Y.",
    },
    m20: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M20 (z'<-x)",
        hint: "How much X goes into Z. 3D only.",
    },
    m21: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M21 (z'<-y)",
        hint: "How much Y goes into Z. 3D only.",
    },
    m22: #{
        value: 1.0, min: -2.0, max: 2.0, free: true,
        caption: "M22 (z'<-z)",
        hint: "How much Z goes into Z. 3D only.",
    },
    m23: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M23 (z'<-w)",
        hint: "How much the fourth dimension goes into Z. 3D only.",
    },
    m30: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M30 (w'<-x)",
        hint: "One number of the four-dimensional matrix: how much X goes into the fourth dimension. 3D only.",
    },
    m31: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M31 (w'<-y)",
        hint: "How much Y goes into the fourth dimension. 3D only.",
    },
    m32: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "M32 (w'<-z)",
        hint: "How much Z goes into the fourth dimension. 3D only.",
    },
    m33: #{
        value: 1.0, min: -2.0, max: 2.0, free: true,
        caption: "M33 (w'<-w)",
        hint: "How much the fourth dimension goes into the fourth dimension. 3D only.",
    },
    tx: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Translate X",
        hint: "Moves the picture along X.",
    },
    ty: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Translate Y",
        hint: "Moves the picture along Y.",
    },
    tz: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Translate Z",
        hint: "Moves the picture along Z. 3D only.",
    },
    tw: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Translate W",
        hint: "Moves the picture along the fourth dimension. 3D only.",
    },
    projection: #{
        value: 0, min: 0, max: 2, free: true,
        caption: "Projection",
        hint: "How four dimensions become three: 0 leaves W out, 1 shows it as Z, 2 as perspective. 3D only.",
    },
    w_color: #{
        value: 0.0, min: 0.0, max: 8.0,
        caption: "Color by W",
        hint: "Colors by the fourth dimension. 0 is off. Needs the transform's Direct Color above 0.",
    },
    w_bright: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Brightness by W",
        hint: "Brightens or darkens by the fourth dimension. 0 is off. 3D only. Needs the transform's Direct Color above 0.",
    },
    w_sat: #{
        value: 0.0, min: -2.0, max: 2.0, free: true,
        caption: "Saturation by W",
        hint: "Makes colors stronger or grayer by the fourth dimension. 0 is off. 3D only. Needs the transform's Direct Color above 0.",
    },
};

const INFO = #{ title: "Quaternion Linear", name: "rhai_quaternion_linear", category: "advanced_2d" };

fn srgb_to_linear(c) {
    let t1 = max(c, vec3(0.0, 0.0, 0.0));
    let t2 = vec3(2.2, 2.2, 2.2);
    vec3(pow(t1.x, t2.x), pow(t1.y, t2.y), pow(t1.z, t2.z))
}

fn variation(z, p, ctx) {
    let color = ctx.color;
    let rgb = ctx.rgb;
    let m00 = p.m00;
    let m01 = p.m01;
    let m10 = p.m10;
    let m11 = p.m11;
    let tx = p.tx;
    let ty = p.ty;
    let out = complex(m00 * z.re + m01 * z.im + tx, m10 * z.re + m11 * z.im + ty);
    let wcol = p.w_color;
    if (wcol > 1.0e-6) {
        color = fract(out.abs() * wcol);
    }
    #{ z: out, color: color, rgb: rgb }
}

fn variation3(v, p, ctx) {
    let color = ctx.color;
    let rgb_v = ctx.rgb;
    let w_out = 0.0;
    let result = vec3(0.0, 0.0, 0.0);
    let q = vec4(v.x, v.y, v.z, ctx.w);
    let row0 = vec4(p.m00, p.m01, p.m02, p.m03);
    let row1 = vec4(p.m10, p.m11, p.m12, p.m13);
    let row2 = vec4(p.m20, p.m21, p.m22, p.m23);
    let row3 = vec4(p.m30, p.m31, p.m32, p.m33);
    let t = vec4(p.tx, p.ty, p.tz, p.tw);
    let r = vec4((row0.x * q.x + row0.y * q.y + row0.z * q.z + row0.w * q.w), (row1.x * q.x + row1.y * q.y + row1.z * q.z + row1.w * q.w), (row2.x * q.x + row2.y * q.y + row2.z * q.z + row2.w * q.w), (row3.x * q.x + row3.y * q.y + row3.z * q.z + row3.w * q.w)) + t;
    let wcol = p.w_color;
    if (wcol > 1.0e-6) {
        color = fract(r.w * wcol);
    }
    let wb = p.w_bright;
    let ws = p.w_sat;
    if (abs(wb) > 1.0e-6 || abs(ws) > 1.0e-6) {
        let srgb = palette_srgb(clamp(color, 0.0, 1.0));
        let col = srgb_to_linear(srgb) * clamp(1.0 + wb * r.w, 0.0, 4.0);
        let luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
        col = mix(vec3(luma, luma, luma), col, clamp(1.0 + ws * r.w, 0.0, 2.0));
        rgb_v = col;
    }
    let mode = u32(to_float(p.projection) + 0.5);
    let t2 = (mode);
    if t2 == u32(1) {
        w_out = r.z;
        result = vec3(r.x, r.y, r.w);
    } else if t2 == u32(2) {
        w_out = r.w;
        let denom = 1.0 - r.w;
        let safe = (if abs(denom) < 1.0e-3 { 1.0e-3 } else { denom });
        result = vec3(r.x, r.y, r.z) / safe;
    } else {
        w_out = r.w;
        result = vec3(r.x, r.y, r.z);
    }
    #{ z: result, color: color, rgb: rgb_v, w: w_out }
}
