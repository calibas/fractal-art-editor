/// Full 3D affine `x' = M·x + t`, all twelve coefficients as
/// parameters. The container for script-built 3D IFS pieces.
///
/// # Authors
/// - Fractals for All
/// - Claude Fable 5

// Matrix 3D, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    xx: #{
        value: 1.0, min: -4.0, max: 4.0, free: true,
        caption: "XX",
        hint: "How much X goes into X.",
    },
    xy: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "XY",
        hint: "How much Y goes into X.",
    },
    xz: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "XZ",
        hint: "How much Z goes into X.",
    },
    yx: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "YX",
        hint: "How much X goes into Y.",
    },
    yy: #{
        value: 1.0, min: -4.0, max: 4.0, free: true,
        caption: "YY",
        hint: "How much Y goes into Y.",
    },
    yz: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "YZ",
        hint: "How much Z goes into Y.",
    },
    zx: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "ZX",
        hint: "How much X goes into Z.",
    },
    zy: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "ZY",
        hint: "How much Y goes into Z.",
    },
    zz: #{
        value: 1.0, min: -4.0, max: 4.0, free: true,
        caption: "ZZ",
        hint: "How much Z goes into Z.",
    },
    tx: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "TX",
        hint: "Moves the picture along X.",
    },
    ty: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "TY",
        hint: "Moves the picture along Y.",
    },
    tz: #{
        value: 0.0, min: -4.0, max: 4.0, free: true,
        caption: "TZ",
        hint: "Moves the picture along Z.",
    },
};

const INFO = #{ title: "Matrix 3D", name: "rhai_matrix3d", category: "full_3d" };

fn variation(z, p) {
    let xx = p.xx;
    let xy = p.xy;
    let yx = p.yx;
    let yy = p.yy;
    let tx = p.tx;
    let ty = p.ty;
    complex(xx * z.re + xy * z.im + tx, yx * z.re + yy * z.im + ty)
}

fn variation3(v, p) {
    let xx = p.xx;
    let xy = p.xy;
    let xz = p.xz;
    let yx = p.yx;
    let yy = p.yy;
    let yz = p.yz;
    let zx = p.zx;
    let zy = p.zy;
    let zz = p.zz;
    let tx = p.tx;
    let ty = p.ty;
    let tz = p.tz;
    vec3(xx * v.x + xy * v.y + xz * v.z + tx, yx * v.x + yy * v.y + yz * v.z + ty, zx * v.x + zy * v.y + zz * v.z + tz)
}
