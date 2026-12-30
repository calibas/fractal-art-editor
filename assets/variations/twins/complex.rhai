/// 2D analog of `quaternion` — combines 13 complex-plane
/// trig/hyperbolic/exp sub-functions (`cos, cosh, cot, coth, csc, csch,
/// exp, sec, sech, sin, sinh, tan, tanh`), each treating the input `(x, y)`
/// as a complex number `z = x + iy` and evaluating its complex-function
/// image. Subfunctions are independently gated by their own `*pow` weight
/// (zero = disabled) and per-axis-tunable via `x1, x2, y1, y2` mixers. 12
/// subs have 5 params each; `exp` has 4 (no x2 since `e^(x·x1) · (cos,
/// sin)` is single-axis). Default has only `cos` active. 2D-only — no 3D
/// body.
///
/// # Authors
/// - cothe
/// - Brad Stefanov

// Complex, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    cospow: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cos Pow",
        hint: "How much of the cosine is mixed in. 0 is none.",
    },
    cosx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cos X1",
        hint: "Stretches the cosine along X, in the first half of its formula.",
    },
    cosx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cos X2",
        hint: "Stretches the cosine along X, in the second half of its formula.",
    },
    cosy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cos Y1",
        hint: "Stretches the cosine along Y, in the first half of its formula.",
    },
    cosy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cos Y2",
        hint: "Stretches the cosine along Y, in the second half of its formula.",
    },
    coshpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosh Pow",
        hint: "How much of the hyperbolic cosine is mixed in. 0 is none.",
    },
    coshx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosh X1",
        hint: "Stretches the hyperbolic cosine along X, in the first half of its formula.",
    },
    coshx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosh X2",
        hint: "Stretches the hyperbolic cosine along X, in the second half of its formula.",
    },
    coshy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosh Y1",
        hint: "Stretches the hyperbolic cosine along Y, in the first half of its formula.",
    },
    coshy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Cosh Y2",
        hint: "Stretches the hyperbolic cosine along Y, in the second half of its formula.",
    },
    cotpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Cot Pow",
        hint: "How much of the cotangent is mixed in. 0 is none.",
    },
    cotx1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Cot X1",
        hint: "Stretches the cotangent along X, in the first half of its formula.",
    },
    cotx2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Cot X2",
        hint: "Stretches the cotangent along X, in the second half of its formula.",
    },
    coty1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Cot Y1",
        hint: "Stretches the cotangent along Y, in the first half of its formula.",
    },
    coty2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Cot Y2",
        hint: "Stretches the cotangent along Y, in the second half of its formula.",
    },
    cothpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Coth Pow",
        hint: "How much of the hyperbolic cotangent is mixed in. 0 is none.",
    },
    cothx1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Coth X1",
        hint: "Stretches the hyperbolic cotangent along X, in the first half of its formula.",
    },
    cothx2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Coth X2",
        hint: "Stretches the hyperbolic cotangent along X, in the second half of its formula.",
    },
    cothy1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Coth Y1",
        hint: "Stretches the hyperbolic cotangent along Y, in the first half of its formula.",
    },
    cothy2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Coth Y2",
        hint: "Stretches the hyperbolic cotangent along Y, in the second half of its formula.",
    },
    cscpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Csc Pow",
        hint: "How much of the cosecant is mixed in. 0 is none.",
    },
    cscx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csc X1",
        hint: "Stretches the cosecant along X, in the first half of its formula.",
    },
    cscx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csc X2",
        hint: "Stretches the cosecant along X, in the second half of its formula.",
    },
    cscy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csc Y1",
        hint: "Stretches the cosecant along Y, in the first half of its formula.",
    },
    cscy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csc Y2",
        hint: "Stretches the cosecant along Y, in the second half of its formula.",
    },
    cschpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Csch Pow",
        hint: "How much of the hyperbolic cosecant is mixed in. 0 is none.",
    },
    cschx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csch X1",
        hint: "Stretches the hyperbolic cosecant along X, in the first half of its formula.",
    },
    cschx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csch X2",
        hint: "Stretches the hyperbolic cosecant along X, in the second half of its formula.",
    },
    cschy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csch Y1",
        hint: "Stretches the hyperbolic cosecant along Y, in the first half of its formula.",
    },
    cschy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Csch Y2",
        hint: "Stretches the hyperbolic cosecant along Y, in the second half of its formula.",
    },
    exppow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Exp Pow",
        hint: "How much of the exponential is mixed in. 0 is none.",
    },
    expx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Exp X1",
        hint: "Stretches the exponential along X.",
    },
    expy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Exp Y1",
        hint: "Stretches the exponential along Y, in the first half of its formula.",
    },
    expy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Exp Y2",
        hint: "Stretches the exponential along Y, in the second half of its formula.",
    },
    secpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Sec Pow",
        hint: "How much of the secant is mixed in. 0 is none.",
    },
    secx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sec X1",
        hint: "Stretches the secant along X, in the first half of its formula.",
    },
    secx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sec X2",
        hint: "Stretches the secant along X, in the second half of its formula.",
    },
    secy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sec Y1",
        hint: "Stretches the secant along Y, in the first half of its formula.",
    },
    secy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sec Y2",
        hint: "Stretches the secant along Y, in the second half of its formula.",
    },
    sechpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Sech Pow",
        hint: "How much of the hyperbolic secant is mixed in. 0 is none.",
    },
    sechx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sech X1",
        hint: "Stretches the hyperbolic secant along X, in the first half of its formula.",
    },
    sechx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sech X2",
        hint: "Stretches the hyperbolic secant along X, in the second half of its formula.",
    },
    sechy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sech Y1",
        hint: "Stretches the hyperbolic secant along Y, in the first half of its formula.",
    },
    sechy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sech Y2",
        hint: "Stretches the hyperbolic secant along Y, in the second half of its formula.",
    },
    sinpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Sin Pow",
        hint: "How much of the sine is mixed in. 0 is none.",
    },
    sinx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sin X1",
        hint: "Stretches the sine along X, in the first half of its formula.",
    },
    sinx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sin X2",
        hint: "Stretches the sine along X, in the second half of its formula.",
    },
    siny1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sin Y1",
        hint: "Stretches the sine along Y, in the first half of its formula.",
    },
    siny2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sin Y2",
        hint: "Stretches the sine along Y, in the second half of its formula.",
    },
    sinhpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinh Pow",
        hint: "How much of the hyperbolic sine is mixed in. 0 is none.",
    },
    sinhx1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinh X1",
        hint: "Stretches the hyperbolic sine along X, in the first half of its formula.",
    },
    sinhx2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinh X2",
        hint: "Stretches the hyperbolic sine along X, in the second half of its formula.",
    },
    sinhy1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinh Y1",
        hint: "Stretches the hyperbolic sine along Y, in the first half of its formula.",
    },
    sinhy2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Sinh Y2",
        hint: "Stretches the hyperbolic sine along Y, in the second half of its formula.",
    },
    tanpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Tan Pow",
        hint: "How much of the tangent is mixed in. 0 is none.",
    },
    tanx1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tan X1",
        hint: "Stretches the tangent along X, in the first half of its formula.",
    },
    tanx2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tan X2",
        hint: "Stretches the tangent along X, in the second half of its formula.",
    },
    tany1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tan Y1",
        hint: "Stretches the tangent along Y, in the first half of its formula.",
    },
    tany2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tan Y2",
        hint: "Stretches the tangent along Y, in the second half of its formula.",
    },
    tanhpow: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanh Pow",
        hint: "How much of the hyperbolic tangent is mixed in. 0 is none.",
    },
    tanhx1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanh X1",
        hint: "Stretches the hyperbolic tangent along X, in the first half of its formula.",
    },
    tanhx2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanh X2",
        hint: "Stretches the hyperbolic tangent along X, in the second half of its formula.",
    },
    tanhy1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanh Y1",
        hint: "Stretches the hyperbolic tangent along Y, in the first half of its formula.",
    },
    tanhy2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Tanh Y2",
        hint: "Stretches the hyperbolic tangent along Y, in the second half of its formula.",
    },
};

const INFO = #{ title: "Complex", name: "rhai_complex", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let x_in = z.re;
    let y_in = z.im;
    let ox = 0.0;
    let oy = 0.0;
    let cospow = p.cospow;
    if (cospow != 0.0) {
        let s = sin(x_in * p.cosx1);
        let c = cos(x_in * p.cosx2);
        let sh = sinh(y_in * p.cosy1);
        let ch = cosh(y_in * p.cosy2);
        ox = ox + cospow * c * ch;
        oy = oy - cospow * s * sh;
    }
    let coshpow = p.coshpow;
    if (coshpow != 0.0) {
        let sh = sinh(x_in * p.coshx1);
        let ch = cosh(x_in * p.coshx2);
        let s = sin(y_in * p.coshy1);
        let c = cos(y_in * p.coshy2);
        ox = ox + coshpow * ch * c;
        oy = oy + coshpow * sh * s;
    }
    let cotpow = p.cotpow;
    if (cotpow != 0.0) {
        let s = sin(p.cotx1 * x_in);
        let c = cos(p.cotx2 * x_in);
        let sh = sinh(p.coty1 * y_in);
        let ch = cosh(p.coty2 * y_in);
        let d = ch - c;
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 1.0 / safe_d;
        ox = ox + cotpow * den * s;
        oy = oy - cotpow * den * sh;
    }
    let cothpow = p.cothpow;
    if (cothpow != 0.0) {
        let sh = sinh(p.cothx1 * x_in);
        let ch = cosh(p.cothx2 * x_in);
        let s = sin(p.cothy1 * y_in);
        let c = cos(p.cothy2 * y_in);
        let d = ch - c;
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 1.0 / safe_d;
        ox = ox + cothpow * den * sh;
        oy = oy + cothpow * den * s;
    }
    let cscpow = p.cscpow;
    if (cscpow != 0.0) {
        let s = sin(x_in * p.cscx1);
        let c = cos(x_in * p.cscx2);
        let sh = sinh(y_in * p.cscy1);
        let ch = cosh(y_in * p.cscy2);
        let d = cosh(2.0 * y_in) - cos(2.0 * x_in);
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 2.0 / safe_d;
        ox = ox + cscpow * den * s * ch;
        oy = oy - cscpow * den * c * sh;
    }
    let cschpow = p.cschpow;
    if (cschpow != 0.0) {
        let s = sin(y_in * p.cschy1);
        let c = cos(y_in * p.cschy2);
        let sh = sinh(x_in * p.cschx1);
        let ch = cosh(x_in * p.cschx2);
        let d = cosh(2.0 * x_in) - cos(2.0 * y_in);
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 2.0 / safe_d;
        ox = ox + cschpow * den * sh * c;
        oy = oy - cschpow * den * ch * s;
    }
    let exppow = p.exppow;
    if (exppow != 0.0) {
        let e = exp(x_in * p.expx1);
        let s = sin(y_in * p.expy1);
        let c = cos(y_in * p.expy2);
        ox = ox + exppow * e * c;
        oy = oy + exppow * e * s;
    }
    let secpow = p.secpow;
    if (secpow != 0.0) {
        let s = sin(x_in * p.secx1);
        let c = cos(x_in * p.secx2);
        let sh = sinh(y_in * p.secy1);
        let ch = cosh(y_in * p.secy2);
        let d = cos(2.0 * x_in) + cosh(2.0 * y_in);
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 2.0 / safe_d;
        ox = ox + secpow * den * c * ch;
        oy = oy + secpow * den * s * sh;
    }
    let sechpow = p.sechpow;
    if (sechpow != 0.0) {
        let sechsinh = sin(y_in * p.sechy1);
        let sechcosh = cos(y_in * p.sechy2);
        let sechsin = sinh(x_in * p.sechx1);
        let sechcos = cosh(x_in * p.sechx2);
        let d = cos(2.0 * y_in) + cosh(2.0 * x_in);
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 2.0 / safe_d;
        ox = ox + sechpow * den * sechcos * sechcosh;
        oy = oy - sechpow * den * sechsin * sechsinh;
    }
    let sinpow = p.sinpow;
    if (sinpow != 0.0) {
        let s = sin(x_in * p.sinx1);
        let c = cos(x_in * p.sinx2);
        let sh = sinh(y_in * p.siny1);
        let ch = cosh(y_in * p.siny2);
        ox = ox + sinpow * s * ch;
        oy = oy + sinpow * c * sh;
    }
    let sinhpow = p.sinhpow;
    if (sinhpow != 0.0) {
        let s = sin(y_in * p.sinhy1);
        let c = cos(y_in * p.sinhy2);
        let sh = sinh(x_in * p.sinhx1);
        let ch = cosh(x_in * p.sinhx2);
        ox = ox + sinhpow * sh * c;
        oy = oy + sinhpow * ch * s;
    }
    let tanpow = p.tanpow;
    if (tanpow != 0.0) {
        let s = sin(p.tanx1 * x_in);
        let c = cos(p.tanx2 * x_in);
        let sh = sinh(p.tany1 * y_in);
        let ch = cosh(p.tany2 * y_in);
        let d = c + ch;
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 1.0 / safe_d;
        ox = ox + tanpow * den * s;
        oy = oy + tanpow * den * sh;
    }
    let tanhpow = p.tanhpow;
    if (tanhpow != 0.0) {
        let s = sin(y_in * p.tanhy1);
        let c = cos(y_in * p.tanhy2);
        let sh = sinh(x_in * p.tanhx1);
        let ch = cosh(x_in * p.tanhx2);
        let d = c + ch;
        let safe_d = (if abs(d) < 1.0e-30 { 1.0e-30 } else { d });
        let den = 1.0 / safe_d;
        ox = ox + tanhpow * den * sh;
        oy = oy + tanhpow * den * s;
    }
    complex(ox, oy)
}
