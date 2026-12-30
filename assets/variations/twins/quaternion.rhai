/// Mega-variation combining 14 quaternion-extended scalar functions — 12
/// hyperbolic-extended trig pairs (`cosq`/`coshq`, `cotq`/`cothq`,
/// `cscq`/`cschq`, `secq`/`sechq`, `sinq`/`sinhq`, `tanq`/`tanhq`) plus
/// `estiq` (exp-times-trig) and `logq` (complex log). Each subfunction
/// treats `x` as the scalar quaternion component and `|y, z|` as the
/// imaginary magnitude, evaluates a quaternion-style identity, and
/// accumulates into the output. Subfunctions are independently gated by
/// their own `*pow` weight (zero = disabled) and tunable per axis via `x1,
/// x2, y1, y2, z1, z2` mixers. Only `cosq` is active by default. At 92 user
/// params, this is one of the most parameter-heavy variations in the
/// registry — the port was unblocked by the packed-variation-params buffer
/// change.
///
/// # Authors
/// - zephyrtronium
/// - Brad Stefanov

// Quaternion, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    cosqpow: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosq Pow",
        hint: "How much of the cosine is mixed in. 0 is none.",
    },
    cosqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosq X1",
        hint: "Stretches the cosine along X, in the first half of its formula.",
    },
    cosqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosq X2",
        hint: "Stretches the cosine along X, in the second half of its formula.",
    },
    cosqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosq Y1",
        hint: "Stretches the cosine away from the X axis, in the first half of its formula.",
    },
    cosqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosq Y2",
        hint: "Stretches the cosine away from the X axis, in the second half of its formula.",
    },
    cosqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosq Z1",
        hint: "Stretches the cosine's Y and Z before anything else.",
    },
    cosqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosq Z2",
        hint: "How far the cosine moves points along Y and Z.",
    },
    coshqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Coshq Pow",
        hint: "How much of the hyperbolic cosine is mixed in. 0 is none.",
    },
    coshqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Coshq X1",
        hint: "Stretches the hyperbolic cosine along X, in the first half of its formula.",
    },
    coshqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Coshq X2",
        hint: "Stretches the hyperbolic cosine along X, in the second half of its formula.",
    },
    coshqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Coshq Y1",
        hint: "Stretches the hyperbolic cosine away from the X axis, in the first half of its formula.",
    },
    coshqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Coshq Y2",
        hint: "Stretches the hyperbolic cosine away from the X axis, in the second half of its formula.",
    },
    coshqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Coshq Z1",
        hint: "Stretches the hyperbolic cosine's Y and Z before anything else.",
    },
    coshqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Coshq Z2",
        hint: "How far the hyperbolic cosine moves points along Y and Z.",
    },
    cotqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Cotq Pow",
        hint: "How much of the cotangent is mixed in. 0 is none.",
    },
    cotqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cotq X1",
        hint: "Stretches the cotangent along X, in the first half of its formula.",
    },
    cotqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cotq X2",
        hint: "Stretches the cotangent along X, in the second half of its formula.",
    },
    cotqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cotq Y1",
        hint: "Stretches the cotangent away from the X axis, in the first half of its formula.",
    },
    cotqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cotq Y2",
        hint: "Stretches the cotangent away from the X axis, in the second half of its formula.",
    },
    cotqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cotq Z1",
        hint: "Stretches the cotangent's Y and Z before anything else.",
    },
    cotqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cotq Z2",
        hint: "How far the cotangent moves points along Y and Z.",
    },
    cothqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Cothq Pow",
        hint: "How much of the hyperbolic cotangent is mixed in. 0 is none.",
    },
    cothqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cothq X1",
        hint: "Stretches the hyperbolic cotangent along X, in the first half of its formula.",
    },
    cothqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cothq X2",
        hint: "Stretches the hyperbolic cotangent along X, in the second half of its formula.",
    },
    cothqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cothq Y1",
        hint: "Stretches the hyperbolic cotangent away from the X axis, in the first half of its formula.",
    },
    cothqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cothq Y2",
        hint: "Stretches the hyperbolic cotangent away from the X axis, in the second half of its formula.",
    },
    cothqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cothq Z1",
        hint: "Stretches the hyperbolic cotangent's Y and Z before anything else.",
    },
    cothqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cothq Z2",
        hint: "How far the hyperbolic cotangent moves points along Y and Z.",
    },
    cscqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Cscq Pow",
        hint: "How much of the cosecant is mixed in. 0 is none.",
    },
    cscqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cscq X1",
        hint: "Stretches the cosecant along X, in the first half of its formula.",
    },
    cscqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cscq X2",
        hint: "Stretches the cosecant along X, in the second half of its formula.",
    },
    cscqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cscq Y1",
        hint: "Stretches the cosecant away from the X axis, in the first half of its formula.",
    },
    cscqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cscq Y2",
        hint: "Stretches the cosecant away from the X axis, in the second half of its formula.",
    },
    cscqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cscq Z1",
        hint: "Stretches the cosecant's Y and Z before anything else.",
    },
    cscqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cscq Z2",
        hint: "How far the cosecant moves points along Y and Z.",
    },
    cschqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Cschq Pow",
        hint: "How much of the hyperbolic cosecant is mixed in. 0 is none.",
    },
    cschqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cschq X1",
        hint: "Stretches the hyperbolic cosecant along X, in the first half of its formula.",
    },
    cschqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cschq X2",
        hint: "Stretches the hyperbolic cosecant along X, in the second half of its formula.",
    },
    cschqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cschq Y1",
        hint: "Stretches the hyperbolic cosecant away from the X axis, in the first half of its formula.",
    },
    cschqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cschq Y2",
        hint: "Stretches the hyperbolic cosecant away from the X axis, in the second half of its formula.",
    },
    cschqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cschq Z1",
        hint: "Stretches the hyperbolic cosecant's Y and Z before anything else.",
    },
    cschqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cschq Z2",
        hint: "How far the hyperbolic cosecant moves points along Y and Z.",
    },
    estiqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Estiq Pow",
        hint: "How much of the exponential is mixed in. 0 is none.",
    },
    estiqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Estiq X1",
        hint: "Stretches the exponential along X.",
    },
    estiqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Estiq Y1",
        hint: "Stretches the exponential's sine away from the X axis.",
    },
    estiqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Estiq Y2",
        hint: "Stretches the exponential's cosine away from the X axis.",
    },
    estiqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Estiq Z1",
        hint: "Stretches the exponential's Y and Z before anything else.",
    },
    estiqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Estiq Z2",
        hint: "How far the exponential moves points along Y and Z.",
    },
    logqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Logq Pow",
        hint: "How much of the logarithm is mixed in. 0 is none.",
    },
    logqbase: #{
        value: 2.7182817, min: 0.001, max: 100.0, free: true,
        caption: "Logq Base",
        hint: "The logarithm's base. Smaller spreads the picture out, larger shrinks it.",
    },
    secqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Secq Pow",
        hint: "How much of the secant is mixed in. 0 is none.",
    },
    secqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Secq X1",
        hint: "Stretches the secant along X, in the first half of its formula.",
    },
    secqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Secq X2",
        hint: "Stretches the secant along X, in the second half of its formula.",
    },
    secqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Secq Y1",
        hint: "Stretches the secant away from the X axis, in the first half of its formula.",
    },
    secqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Secq Y2",
        hint: "Stretches the secant away from the X axis, in the second half of its formula.",
    },
    secqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Secq Z1",
        hint: "Stretches the secant's Y and Z before anything else.",
    },
    secqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Secq Z2",
        hint: "How far the secant moves points along Y and Z.",
    },
    sechqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Sechq Pow",
        hint: "How much of the hyperbolic secant is mixed in. 0 is none.",
    },
    sechqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sechq X1",
        hint: "Stretches the hyperbolic secant along X, in the first half of its formula.",
    },
    sechqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sechq X2",
        hint: "Stretches the hyperbolic secant along X, in the second half of its formula.",
    },
    sechqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sechq Y1",
        hint: "Stretches the hyperbolic secant away from the X axis, in the first half of its formula.",
    },
    sechqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sechq Y2",
        hint: "Stretches the hyperbolic secant away from the X axis, in the second half of its formula.",
    },
    sechqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sechq Z1",
        hint: "Stretches the hyperbolic secant's Y and Z before anything else.",
    },
    sechqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sechq Z2",
        hint: "How far the hyperbolic secant moves points along Y and Z.",
    },
    sinqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinq Pow",
        hint: "How much of the sine is mixed in. 0 is none.",
    },
    sinqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinq X1",
        hint: "Stretches the sine along X, in the first half of its formula.",
    },
    sinqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinq X2",
        hint: "Stretches the sine along X, in the second half of its formula.",
    },
    sinqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinq Y1",
        hint: "Stretches the sine away from the X axis, in the first half of its formula.",
    },
    sinqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinq Y2",
        hint: "Stretches the sine away from the X axis, in the second half of its formula.",
    },
    sinqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinq Z1",
        hint: "Stretches the sine's Y and Z before anything else.",
    },
    sinqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinq Z2",
        hint: "How far the sine moves points along Y and Z.",
    },
    sinhqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinhq Pow",
        hint: "How much of the hyperbolic sine is mixed in. 0 is none.",
    },
    sinhqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinhq X1",
        hint: "Stretches the hyperbolic sine along X, in the first half of its formula.",
    },
    sinhqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinhq X2",
        hint: "Stretches the hyperbolic sine along X, in the second half of its formula.",
    },
    sinhqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinhq Y1",
        hint: "Stretches the hyperbolic sine away from the X axis, in the first half of its formula.",
    },
    sinhqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinhq Y2",
        hint: "Stretches the hyperbolic sine away from the X axis, in the second half of its formula.",
    },
    sinhqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinhq Z1",
        hint: "Stretches the hyperbolic sine's Y and Z before anything else.",
    },
    sinhqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinhq Z2",
        hint: "How far the hyperbolic sine moves points along Y and Z.",
    },
    tanqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanq Pow",
        hint: "How much of the tangent is mixed in. 0 is none.",
    },
    tanqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanq X1",
        hint: "Stretches the tangent along X, in the first half of its formula.",
    },
    tanqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanq X2",
        hint: "Stretches the tangent along X, in the second half of its formula.",
    },
    tanqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanq Y1",
        hint: "Stretches the tangent away from the X axis, in the first half of its formula.",
    },
    tanqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanq Y2",
        hint: "Stretches the tangent away from the X axis, in the second half of its formula.",
    },
    tanqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanq Z1",
        hint: "Stretches the tangent's Y and Z before anything else.",
    },
    tanqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanq Z2",
        hint: "How far the tangent moves points along Y and Z.",
    },
    tanhqpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanhq Pow",
        hint: "How much of the hyperbolic tangent is mixed in. 0 is none.",
    },
    tanhqx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanhq X1",
        hint: "Stretches the hyperbolic tangent along X, in the first half of its formula.",
    },
    tanhqx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanhq X2",
        hint: "Stretches the hyperbolic tangent along X, in the second half of its formula.",
    },
    tanhqy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanhq Y1",
        hint: "Stretches the hyperbolic tangent away from the X axis, in the first half of its formula.",
    },
    tanhqy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanhq Y2",
        hint: "Stretches the hyperbolic tangent away from the X axis, in the second half of its formula.",
    },
    tanhqz1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanhq Z1",
        hint: "Stretches the hyperbolic tangent's Y and Z before anything else.",
    },
    tanhqz2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanhq Z2",
        hint: "How far the hyperbolic tangent moves points along Y and Z.",
    },
};

const INFO = #{ title: "Quaternion", name: "rhai_quaternion", category: "full_3d", phase: "any" };

fn prepare(p) {
    let logqbase = p.logqbase;
    let safe_base = max(1.0001, logqbase);
    #{ denom_init: 0.5 / ln(safe_base) }
}

fn variation(z, p) {
    let x_in = z.re;
    let y_in = z.im;
    let z_in = 0.0;
    let ox = 0.0;
    let oy = 0.0;
    let cosqpow = p.cosqpow;
    if (cosqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cosqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.cosqx1);
        let c = cos(x_in * p.cosqx2);
        let sh = sinh(abs_v * p.cosqy1);
        let ch = cosh(abs_v * p.cosqy2);
        let cap = s * sh / safe_abs * p.cosqz2;
        ox = ox + cosqpow * c * ch;
        oy = oy + cosqpow * cap * y_in;
    }
    let coshqpow = p.coshqpow;
    if (coshqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.coshqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.coshqy1);
        let c = cos(abs_v * p.coshqy2);
        let sh = sinh(x_in * p.coshqx1);
        let ch = cosh(x_in * p.coshqx2);
        let cap = sh * s / safe_abs * p.coshqz2;
        ox = ox + coshqpow * ch * c;
        oy = oy + coshqpow * cap * y_in;
    }
    let cotqpow = p.cotqpow;
    if (cotqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cotqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.cotqx1);
        let c = cos(x_in * p.cotqx2);
        let sh = sinh(abs_v * p.cotqy1);
        let ch = cosh(abs_v * p.cotqy2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = c * sh / safe_abs * p.cotqz2;
        let cap_b = -s * sh / safe_abs;
        let stcv = s * ch;
        let nstcv = -stcv;
        let ctcv = c * ch;
        ox = ox + cotqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy - cotqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
    }
    let cothqpow = p.cothqpow;
    if (cothqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cothqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.cothqy1);
        let c = cos(abs_v * p.cothqy2);
        let sh = sinh(x_in * p.cothqx1);
        let ch = cosh(x_in * p.cothqx2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ch * s / safe_abs * p.cothqz2;
        let cap_b = sh * s / safe_abs;
        let stcv = sh * c;
        let nstcv = -stcv;
        let ctcv = ch * c;
        ox = ox + cothqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy + cothqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
    }
    let cscqpow = p.cscqpow;
    if (cscqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cscqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.cscqx1);
        let c = cos(x_in * p.cscqx2);
        let sh = sinh(abs_v * p.cscqy1);
        let ch = cosh(abs_v * p.cscqy2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * c * sh / safe_abs * p.cscqz2;
        ox = ox + cscqpow * s * ch * ni;
        oy = oy - cscqpow * cap * y_in;
    }
    let cschqpow = p.cschqpow;
    if (cschqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cschqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.cschqy1);
        let c = cos(abs_v * p.cschqy2);
        let sh = sinh(x_in * p.cschqx1);
        let ch = cosh(x_in * p.cschqx2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * ch * s / safe_abs * p.cschqz2;
        ox = ox + cschqpow * sh * c * ni;
        oy = oy - cschqpow * cap * y_in;
    }
    let estiqpow = p.estiqpow;
    if (estiqpow != 0.0) {
        let e = exp(x_in * p.estiqx1);
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.estiqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.estiqy1);
        let c = cos(abs_v * p.estiqy2);
        let a = e * s / safe_abs * p.estiqz2;
        ox = ox + estiqpow * e * c;
        oy = oy + estiqpow * a * y_in;
    }
    let logqpow = p.logqpow;
    if (logqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in);
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let cap = atan2(abs_v, x_in) / safe_abs;
        let log_arg = x_in * x_in + abs_v * abs_v;
        let safe_log = max(1.0e-30, log_arg);
        let denom_init = p.denom_init;
        ox = ox + logqpow * ln(safe_log) * denom_init;
        oy = oy + logqpow * cap * y_in;
    }
    let secqpow = p.secqpow;
    if (secqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.secqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(-x_in * p.secqx1);
        let c = cos(-x_in * p.secqx2);
        let sh = sinh(abs_v * p.secqy1);
        let ch = cosh(abs_v * p.secqy2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * s * sh / safe_abs * p.secqz2;
        ox = ox + secqpow * c * ch * ni;
        oy = oy - secqpow * cap * y_in;
    }
    let sechqpow = p.sechqpow;
    if (sechqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.sechqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.sechqy1);
        let c = cos(abs_v * p.sechqy2);
        let sh = sinh(x_in * p.sechqx1);
        let ch = cosh(x_in * p.sechqx2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * sh * s / safe_abs * p.sechqz2;
        ox = ox + sechqpow * ch * c * ni;
        oy = oy - sechqpow * cap * y_in;
    }
    let sinqpow = p.sinqpow;
    if (sinqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.sinqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.sinqx1);
        let c = cos(x_in * p.sinqx2);
        let sh = sinh(abs_v * p.sinqy1);
        let ch = cosh(abs_v * p.sinqy2);
        let cap = c * sh / safe_abs * p.sinqz2;
        ox = ox + sinqpow * s * ch;
        oy = oy + sinqpow * cap * y_in;
    }
    let sinhqpow = p.sinhqpow;
    if (sinhqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.sinhqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.sinhqy1);
        let c = cos(abs_v * p.sinhqy2);
        let sh = sinh(x_in * p.sinhqx1);
        let ch = cosh(x_in * p.sinhqx2);
        let cap = ch * s / safe_abs * p.sinhqz2;
        ox = ox + sinhqpow * sh * c;
        oy = oy + sinhqpow * cap * y_in;
    }
    let tanqpow = p.tanqpow;
    if (tanqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.tanqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.tanqx1);
        let c = cos(x_in * p.tanqx2);
        let sh = sinh(abs_v * p.tanqy1);
        let ch = cosh(abs_v * p.tanqy2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = c * sh / safe_abs * p.tanqz2;
        let cap_b = -s * sh / safe_abs;
        let stcv = s * ch;
        let nstcv = -stcv;
        let ctcv = c * ch;
        ox = ox + tanqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy + tanqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
    }
    let tanhqpow = p.tanhqpow;
    if (tanhqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.tanhqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.tanhqy1);
        let c = cos(abs_v * p.tanhqy2);
        let sh = sinh(x_in * p.tanhqx1);
        let ch = cosh(x_in * p.tanhqx2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ch * s / safe_abs * p.tanhqz2;
        let cap_b = sh * s / safe_abs;
        let stcv = sh * c;
        let nstcv = -stcv;
        let ctcv = ch * c;
        ox = ox + tanhqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy + tanhqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
    }
    complex(ox, oy)
}

fn variation3(v, p) {
    let x_in = v.x;
    let y_in = v.y;
    let z_in = v.z;
    let ox = 0.0;
    let oy = 0.0;
    let oz = 0.0;
    let cosqpow = p.cosqpow;
    if (cosqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cosqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.cosqx1);
        let c = cos(x_in * p.cosqx2);
        let sh = sinh(abs_v * p.cosqy1);
        let ch = cosh(abs_v * p.cosqy2);
        let cap = s * sh / safe_abs * p.cosqz2;
        ox = ox + cosqpow * c * ch;
        oy = oy + cosqpow * cap * y_in;
        oz = oz + cosqpow * cap * z_in;
    }
    let coshqpow = p.coshqpow;
    if (coshqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.coshqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.coshqy1);
        let c = cos(abs_v * p.coshqy2);
        let sh = sinh(x_in * p.coshqx1);
        let ch = cosh(x_in * p.coshqx2);
        let cap = sh * s / safe_abs * p.coshqz2;
        ox = ox + coshqpow * ch * c;
        oy = oy + coshqpow * cap * y_in;
        oz = oz + coshqpow * cap * z_in;
    }
    let cotqpow = p.cotqpow;
    if (cotqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cotqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.cotqx1);
        let c = cos(x_in * p.cotqx2);
        let sh = sinh(abs_v * p.cotqy1);
        let ch = cosh(abs_v * p.cotqy2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = c * sh / safe_abs * p.cotqz2;
        let cap_b = -s * sh / safe_abs;
        let stcv = s * ch;
        let nstcv = -stcv;
        let ctcv = c * ch;
        ox = ox + cotqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy - cotqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
        oz = oz - cotqpow * (nstcv * cap_b * z_in + cap * z_in * ctcv) * ni;
    }
    let cothqpow = p.cothqpow;
    if (cothqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cothqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.cothqy1);
        let c = cos(abs_v * p.cothqy2);
        let sh = sinh(x_in * p.cothqx1);
        let ch = cosh(x_in * p.cothqx2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ch * s / safe_abs * p.cothqz2;
        let cap_b = sh * s / safe_abs;
        let stcv = sh * c;
        let nstcv = -stcv;
        let ctcv = ch * c;
        ox = ox + cothqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy + cothqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
        oz = oz + cothqpow * (nstcv * cap_b * z_in + cap * z_in * ctcv) * ni;
    }
    let cscqpow = p.cscqpow;
    if (cscqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cscqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.cscqx1);
        let c = cos(x_in * p.cscqx2);
        let sh = sinh(abs_v * p.cscqy1);
        let ch = cosh(abs_v * p.cscqy2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * c * sh / safe_abs * p.cscqz2;
        ox = ox + cscqpow * s * ch * ni;
        oy = oy - cscqpow * cap * y_in;
        oz = oz - cscqpow * cap * z_in;
    }
    let cschqpow = p.cschqpow;
    if (cschqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.cschqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.cschqy1);
        let c = cos(abs_v * p.cschqy2);
        let sh = sinh(x_in * p.cschqx1);
        let ch = cosh(x_in * p.cschqx2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * ch * s / safe_abs * p.cschqz2;
        ox = ox + cschqpow * sh * c * ni;
        oy = oy - cschqpow * cap * y_in;
        oz = oz - cschqpow * cap * z_in;
    }
    let estiqpow = p.estiqpow;
    if (estiqpow != 0.0) {
        let e = exp(x_in * p.estiqx1);
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.estiqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.estiqy1);
        let c = cos(abs_v * p.estiqy2);
        let a = e * s / safe_abs * p.estiqz2;
        ox = ox + estiqpow * e * c;
        oy = oy + estiqpow * a * y_in;
        oz = oz + estiqpow * a * z_in;
    }
    let logqpow = p.logqpow;
    if (logqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in);
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let cap = atan2(abs_v, x_in) / safe_abs;
        let log_arg = x_in * x_in + abs_v * abs_v;
        let safe_log = max(1.0e-30, log_arg);
        let denom_init = p.denom_init;
        ox = ox + logqpow * ln(safe_log) * denom_init;
        oy = oy + logqpow * cap * y_in;
        oz = oz + logqpow * cap * z_in;
    }
    let secqpow = p.secqpow;
    if (secqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.secqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(-x_in * p.secqx1);
        let c = cos(-x_in * p.secqx2);
        let sh = sinh(abs_v * p.secqy1);
        let ch = cosh(abs_v * p.secqy2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * s * sh / safe_abs * p.secqz2;
        ox = ox + secqpow * c * ch * ni;
        oy = oy - secqpow * cap * y_in;
        oz = oz - secqpow * cap * z_in;
    }
    let sechqpow = p.sechqpow;
    if (sechqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.sechqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.sechqy1);
        let c = cos(abs_v * p.sechqy2);
        let sh = sinh(x_in * p.sechqx1);
        let ch = cosh(x_in * p.sechqx2);
        let denom = x_in * x_in + y_in * y_in + z_in * z_in;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ni * sh * s / safe_abs * p.sechqz2;
        ox = ox + sechqpow * ch * c * ni;
        oy = oy - sechqpow * cap * y_in;
        oz = oz - sechqpow * cap * z_in;
    }
    let sinqpow = p.sinqpow;
    if (sinqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.sinqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.sinqx1);
        let c = cos(x_in * p.sinqx2);
        let sh = sinh(abs_v * p.sinqy1);
        let ch = cosh(abs_v * p.sinqy2);
        let cap = c * sh / safe_abs * p.sinqz2;
        ox = ox + sinqpow * s * ch;
        oy = oy + sinqpow * cap * y_in;
        oz = oz + sinqpow * cap * z_in;
    }
    let sinhqpow = p.sinhqpow;
    if (sinhqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.sinhqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.sinhqy1);
        let c = cos(abs_v * p.sinhqy2);
        let sh = sinh(x_in * p.sinhqx1);
        let ch = cosh(x_in * p.sinhqx2);
        let cap = ch * s / safe_abs * p.sinhqz2;
        ox = ox + sinhqpow * sh * c;
        oy = oy + sinhqpow * cap * y_in;
        oz = oz + sinhqpow * cap * z_in;
    }
    let tanqpow = p.tanqpow;
    if (tanqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.tanqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(x_in * p.tanqx1);
        let c = cos(x_in * p.tanqx2);
        let sh = sinh(abs_v * p.tanqy1);
        let ch = cosh(abs_v * p.tanqy2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = c * sh / safe_abs * p.tanqz2;
        let cap_b = -s * sh / safe_abs;
        let stcv = s * ch;
        let nstcv = -stcv;
        let ctcv = c * ch;
        ox = ox + tanqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy + tanqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
        oz = oz + tanqpow * (nstcv * cap_b * z_in + cap * z_in * ctcv) * ni;
    }
    let tanhqpow = p.tanhqpow;
    if (tanhqpow != 0.0) {
        let abs_v = sqrt(y_in * y_in + z_in * z_in) * p.tanhqz1;
        let safe_abs = (if abs(abs_v) < 1.0e-20 { 1.0e-20 } else { abs_v });
        let s = sin(abs_v * p.tanhqy1);
        let c = cos(abs_v * p.tanhqy2);
        let sh = sinh(x_in * p.tanhqx1);
        let ch = cosh(x_in * p.tanhqx2);
        let sysz = y_in * y_in + z_in * z_in;
        let denom = x_in * x_in + sysz;
        let safe_d = (if abs(denom) < 1.0e-20 { 1.0e-20 } else { denom });
        let ni = 1.0 / safe_d;
        let cap = ch * s / safe_abs * p.tanhqz2;
        let cap_b = sh * s / safe_abs;
        let stcv = sh * c;
        let nstcv = -stcv;
        let ctcv = ch * c;
        ox = ox + tanhqpow * (stcv * ctcv + cap * cap_b * sysz) * ni;
        oy = oy + tanhqpow * (nstcv * cap_b * y_in + cap * y_in * ctcv) * ni;
        oz = oz + tanhqpow * (nstcv * cap_b * z_in + cap * z_in * ctcv) * ni;
    }
    vec3(ox, oy, oz)
}
