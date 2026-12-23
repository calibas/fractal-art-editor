//! A formula's derivative with respect to its pixel, by forward-mode
//! differentiation of the program.
//!
//! Every complex variable gets a companion holding its derivative, and
//! every assignment to one is preceded by its derivative's assignment
//! (both read the values from before it). Differentiating with respect
//! to `#pixel` is both planes' rule at once: a Mandelbrot-style program
//! gets `2 z dz + 1`, a Julia-style one (`z = #pixel` first) `2 z dz`.
//!
//! The result is an ordinary program, so the interpreter and the WGSL
//! back end run it unchanged; [`Program::dz_var`] names the iterate's
//! derivative. Only the variables the iterate depends on get one. A
//! user function on the pixel's path is chosen at run time, and the
//! choice may be a fold: it takes the Jacobian, below.
//!
//! **The Jacobian** (plan, phase 4, step 9d). A formula whose iterate
//! depends on its pixel through something not complex-differentiable
//! (`abs`, `conj`, `real`, `|x|`, a real variable that follows the
//! pixel) has no complex derivative, but it has a real one: a 2x2 real
//! matrix, written as the real-linear map `d -> P d + Q conj(d)`, as the
//! real-linear BLA tables are (Q zero where the map is holomorphic, P
//! zero where it is anti-holomorphic). [`with_jacobian`] carries a pair
//! of companions, P and Q, for every variable the iterate depends on,
//! real ones too (a real value's pair has `Q = conj(P)`), and names the
//! iterate's Q [`Program::dzq_var`].
//!
//! What a colouring reads from it is one complex number: the gradient of
//! the escape potential is `J^T u` for `u = z/|z|`, which is
//! `conj(P) u + Q conj(u)`, and the derivative that reports it as `dz`
//! does for a complex one (`|dz|` its length, `z / dz` its direction) is
//! `dz = P + conj(Q) u^2` -- `P` when the map is holomorphic. So
//! distance estimation, the normal map and analytic relief run unchanged
//! on a folding formula ([`effective_dz`]).

use super::ast::{BinOp, UnOp};
use super::builtins::{Builtin, C64, USER_FUNCTIONS};
use super::ir::*;
use std::cell::RefCell;

/// The most variables a derivative may add. Over UF's public library
/// (9,250 formulas) half add 15 or fewer, 99% at most 724; the few past
/// a few thousand are giants of thousands of lines (`as.ufm`'s Insect3,
/// 53,108, a derivative of 20 MB of WGSL that validating took minutes
/// over and overflowed the stack), whose state no GPU pixel holds well:
/// they go without, as a formula without a derivative does.
pub const MAX_DERIVATIVE_VARIABLES: usize = 2048;

/// The program extended with its derivative: the complex one where the
/// iterate has it, the Jacobian ([`with_jacobian`]) where it folds;
/// `None` when it has neither, or past [`MAX_DERIVATIVE_VARIABLES`].
pub fn with_derivative(p: &Program) -> Option<Program> {
    complex_derivative(p).or_else(|| with_jacobian(p)).filter(|d| d.vars.len() - p.vars.len() <= MAX_DERIVATIVE_VARIABLES)
}

/// The derivative a colouring reads from a Jacobian `(P, Q)` at the
/// iterate `z`: `P + conj(Q) (z/|z|)^2`, whose length is the escape
/// potential's gradient's and whose direction `z / dz` is its direction
/// (the module's docs). `P` where `z` is zero.
pub fn effective_dz(z: C64, p: C64, q: C64) -> C64 {
    let r = z.abs();
    if !(r > 0.0) || !r.is_finite() {
        return p;
    }
    let u = z.scale(1.0 / r);
    p.add(q.conj().mul(u.mul(u)))
}

/// The program extended with its complex derivative, or `None` when the
/// iterate has none.
fn complex_derivative(p: &Program) -> Option<Program> {
    let taint = tainted(p);
    let need = needed(p);
    let mut out = p.clone();
    // The derivative variables: one per complex variable the iterate
    // depends on, then the iterate's.
    let mut dvar: Vec<Option<VarId>> = vec![None; p.vars.len()];
    for (i, v) in p.vars.iter().enumerate() {
        // A global is one value per image: constant in the pixel.
        if v.ty == Ty::Complex && need[i] && !v.global && !v.is_array() {
            dvar[i] = Some(out.vars.len());
            out.vars.push(Var {
                name: format!("d_{}", v.name),
                ty: Ty::Complex,
                span: v.span,
                stored_real: false,
                global: false,
                perturb: false,
                dims: Vec::new(),
                size: Vec::new(),
            });
        }
    }
    let dz = out.vars.len();
    out.vars.push(Var {
        name: "d_z".to_string(),
        ty: Ty::Complex,
        span: Default::default(),
        stored_real: false,
        global: false,
        perturb: false,
        dims: Vec::new(),
        size: Vec::new(),
    });
    let dpix = pixel_unit(&mut out);
    let d = D { taint: &taint, dvar: &dvar, dz, dpix };
    out.init = [vec![set_unit(dpix)], d.stmts(&p.init)?].concat();
    out.loop_body = d.stmts(&p.loop_body)?;
    out.dz_var = Some(dz);
    out.dpixel_var = Some(dpix);
    Some(out)
}

/// The pixel's own derivative as a variable, `d_pixel`, 1 from the
/// init's first statement: what a derivative seeds from. The perturbed
/// path's floatexp rung holds the derivative as a mantissa and an
/// exponent `e`, and sets it to `2^-e` before each pass, so the
/// derivative's inhomogeneous term comes out in the mantissa's units
/// (plan, phase 4, step 9d).
fn pixel_unit(out: &mut Program) -> VarId {
    out.vars.push(Var { name: "d_pixel".to_string(), ty: Ty::Complex, span: Default::default(), stored_real: false, global: false, perturb: false, dims: Vec::new(), size: Vec::new() });
    out.vars.len() - 1
}

fn set_unit(dpix: VarId) -> IStmt {
    IStmt::Assign(Place::Var(dpix), konst(1.0, 0.0))
}

/// What a derivative follows: the pixel and the iterate (`#pixel`,
/// `#z`), as a pixel's derivative does, or a tangent's seeds
/// ([`with_tangent`]), which may include the iterate but never the pixel.
#[derive(Clone, Copy)]
struct Roots {
    pixel: bool,
    z: bool,
    /// A solid's position's third part (`#pixelz`), which only its
    /// position tangent follows ([`with_position_tangent`]).
    pixel_z: bool,
}

const PIXEL_ROOTS: Roots = Roots { pixel: true, z: true, pixel_z: false };

/// Whether each variable follows the pixel: assigned from the pixel, the
/// iterate, or a variable that does.
fn tainted(p: &Program) -> Vec<bool> {
    tainted_from(p, vec![false; p.vars.len()], PIXEL_ROOTS)
}

/// [`tainted`] from given roots: the variables marked in `t` from the
/// start, and the predefined values `roots` names.
fn tainted_from(p: &Program, mut t: Vec<bool>, roots: Roots) -> Vec<bool> {
    loop {
        let mut changed = false;
        let mut visit = |stmts: &[IStmt], t: &mut Vec<bool>| {
            fn walk(stmts: &[IStmt], t: &mut Vec<bool>, changed: &mut bool, roots: Roots) {
                for s in stmts {
                    match s {
                        IStmt::Scope(body) => walk(body, t, changed, roots),
                        IStmt::Host(..) => {}
                        IStmt::Break | IStmt::Continue | IStmt::Return => {}
                        IStmt::Assign(Place::Var(v), e) => {
                            if !t[*v] && follows_from(e, t, roots) {
                                t[*v] = true;
                                *changed = true;
                            }
                        }
                        // A solid's map follows the pixel as its input does.
                        IStmt::Map { input, out, .. } => {
                            if input.iter().any(|x| follows_from(x, t, roots)) {
                                for v in out {
                                    if !t[*v] {
                                        t[*v] = true;
                                        *changed = true;
                                    }
                                }
                            }
                        }
                        // An array follows the pixel once an element does.
                        IStmt::SetElem { var, index, value } => {
                            if !t[*var] && (follows_from(value, t, roots) || follows_from(index, t, roots)) {
                                t[*var] = true;
                                *changed = true;
                            }
                        }
                        IStmt::Assign(..) => {}
                        IStmt::If { arms, otherwise } => {
                            for (_, b) in arms {
                                walk(b, t, changed, roots);
                            }
                            walk(otherwise, t, changed, roots);
                        }
                        IStmt::While { body, .. } | IStmt::Repeat { body, .. } => walk(body, t, changed, roots),
                    }
                }
            }
            walk(stmts, t, &mut changed, roots);
        };
        visit(&p.init, &mut t);
        visit(&p.loop_body, &mut t);
        if !changed {
            return t;
        }
    }
}

/// Whether the iterate depends on each variable: read by an assignment
/// to the iterate, or to a variable it depends on. (A test only picks
/// which assignment runs, which a derivative does not see.)
fn needed(p: &Program) -> Vec<bool> {
    needed_from(p, vec![false; p.vars.len()], true)
}

/// [`needed`] from given roots: the variables marked in `need` from the
/// start, and the iterate where `z` (what the iterate's assignments read).
fn needed_from(p: &Program, mut need: Vec<bool>, z: bool) -> Vec<bool> {
    fn mark(e: &IExpr, need: &mut [bool], changed: &mut bool) {
        match &e.kind {
            IExprKind::Var(v) => {
                if !need[*v] {
                    need[*v] = true;
                    *changed = true;
                }
            }
            IExprKind::Elem(v, a) => {
                if !need[*v] {
                    need[*v] = true;
                    *changed = true;
                }
                mark(a, need, changed);
            }
            IExprKind::Convert(a) | IExprKind::Unary(_, a) | IExprKind::PowInt(a, _) | IExprKind::Modulus(a) | IExprKind::Call(_, a) | IExprKind::UserCall(_, a) | IExprKind::UserDeriv(_, a) | IExprKind::UserJac(_, a, _) => mark(a, need, changed),
            IExprKind::MakeComplex(a, b) | IExprKind::Binary(_, a, b) | IExprKind::UserDiff(_, a, b) => {
                mark(a, need, changed);
                mark(b, need, changed);
            }
            _ => {}
        }
    }
    fn walk(stmts: &[IStmt], need: &mut Vec<bool>, changed: &mut bool, z: bool) {
        for s in stmts {
            match s {
                IStmt::Scope(body) => walk(body, need, changed, z),
                IStmt::Host(_, args) => {
                    for x in args {
                        mark(x, need, changed);
                    }
                }
                IStmt::Break | IStmt::Continue | IStmt::Return => {}
                IStmt::Assign(Place::Z, e) if z => mark(e, need, changed),
                IStmt::Assign(Place::Var(v), e) if need[*v] => mark(e, need, changed),
                IStmt::SetElem { var, index, value } if need[*var] => {
                    mark(index, need, changed);
                    mark(value, need, changed);
                }
                IStmt::Map { input, out, .. } if out.iter().any(|v| need[*v]) => {
                    for x in input.iter() {
                        mark(x, need, changed);
                    }
                }
                IStmt::Assign(..) | IStmt::SetElem { .. } | IStmt::Map { .. } => {}
                IStmt::If { arms, otherwise } => {
                    for (_, b) in arms {
                        walk(b, need, changed, z);
                    }
                    walk(otherwise, need, changed, z);
                }
                IStmt::While { body, .. } | IStmt::Repeat { body, .. } => walk(body, need, changed, z),
            }
        }
    }
    loop {
        let mut changed = false;
        walk(&p.init, &mut need, &mut changed, z);
        walk(&p.loop_body, &mut need, &mut changed, z);
        if !changed {
            return need;
        }
    }
}

/// Whether an expression's value follows the pixel.
fn follows(e: &IExpr, t: &[bool]) -> bool {
    follows_from(e, t, PIXEL_ROOTS)
}

/// [`follows`] for given roots.
fn follows_from(e: &IExpr, t: &[bool], roots: Roots) -> bool {
    let f = |a: &IExpr| follows_from(a, t, roots);
    match &e.kind {
        IExprKind::Var(v) => t[*v],
        IExprKind::Elem(v, a) => t[*v] || f(a),
        IExprKind::Predef(Predef::Pixel) => roots.pixel,
        IExprKind::Predef(Predef::Z) => roots.z,
        IExprKind::Predef(Predef::PixelZ) => roots.pixel_z,
        IExprKind::Convert(a) | IExprKind::Unary(_, a) | IExprKind::PowInt(a, _) | IExprKind::Modulus(a) | IExprKind::Call(_, a) | IExprKind::UserCall(_, a) | IExprKind::UserDeriv(_, a) | IExprKind::UserJac(_, a, _) => f(a),
        IExprKind::MakeComplex(a, b) | IExprKind::Binary(_, a, b) | IExprKind::UserDiff(_, a, b) => f(a) || f(b),
        _ => false,
    }
}

struct D<'a> {
    taint: &'a [bool],
    dvar: &'a [Option<VarId>],
    dz: VarId,
    dpix: VarId,
}

/// The complex type, for building derivative expressions.
fn cx(kind: IExprKind) -> IExpr {
    IExpr { kind, ty: Ty::Complex }
}

fn konst(re: f64, im: f64) -> IExpr {
    cx(IExprKind::Complex(re, im))
}

fn bin(op: BinOp, a: IExpr, b: IExpr) -> IExpr {
    cx(IExprKind::Binary(op, Box::new(a), Box::new(b)))
}

fn call(f: Builtin, a: IExpr) -> IExpr {
    cx(IExprKind::Call(f, Box::new(a)))
}

fn neg(a: IExpr) -> IExpr {
    cx(IExprKind::Unary(UnOp::Neg, Box::new(a)))
}

/// `factor * da`, the chain rule's shape.
fn times(factor: IExpr, da: IExpr) -> IExpr {
    bin(BinOp::Mul, factor, da)
}

/// `a` as a complex expression (a real constant lifted).
fn as_cx(a: &IExpr) -> IExpr {
    if a.ty == Ty::Complex {
        a.clone()
    } else {
        cx(IExprKind::Convert(Box::new(a.clone())))
    }
}

impl D<'_> {
    fn stmts(&self, stmts: &[IStmt]) -> Option<Vec<IStmt>> {
        let mut out = Vec::new();
        for s in stmts {
            match s {
                IStmt::Scope(..) => return None,
                IStmt::Host(..) => return None,
                IStmt::Break | IStmt::Continue | IStmt::Return => return None,
                // No derivative through a solid's call of a variation.
                IStmt::Map { .. } => return None,
                IStmt::Assign(place, e) => {
                    let target = match place {
                        Place::Z => Some(self.dz),
                        Place::Var(v) => self.dvar[*v],
                        _ => None,
                    };
                    if let Some(dv) = target {
                        // A complex place the iterate depends on: its
                        // derivative first, from the values before this
                        // assignment.
                        let de = self.d(e).ok()?.unwrap_or_else(|| konst(0.0, 0.0));
                        out.push(IStmt::Assign(Place::Var(dv), de));
                    }
                    out.push(s.clone());
                }
                // An array keeps no derivatives: one that follows the
                // pixel refuses where it is read (`d`).
                IStmt::SetElem { .. } => out.push(s.clone()),
                IStmt::If { arms, otherwise } => {
                    let mut a = Vec::new();
                    for (c, b) in arms {
                        a.push((c.clone(), self.stmts(b)?));
                    }
                    out.push(IStmt::If { arms: a, otherwise: self.stmts(otherwise)? });
                }
                IStmt::While { cond, body } => out.push(IStmt::While { cond: cond.clone(), body: self.stmts(body)? }),
                IStmt::Repeat { body, cond } => out.push(IStmt::Repeat { body: self.stmts(body)?, cond: cond.clone() }),
            }
        }
        Some(out)
    }

    /// The derivative of a complex-valued expression: `Ok(None)` when it
    /// is zero, `Err` when it does not exist.
    fn d(&self, e: &IExpr) -> Result<Option<IExpr>, ()> {
        use Builtin::*;
        // A real value (a real variable, `|x|`, `real(z)`) has no complex
        // derivative unless it is constant in the pixel.
        if e.ty != Ty::Complex {
            return if follows(e, self.taint) { Err(()) } else { Ok(None) };
        }
        let f = |x: &IExpr| follows(x, self.taint);
        Ok(match &e.kind {
            IExprKind::Host(..) => return Err(()),
            IExprKind::Complex(..) | IExprKind::Param(_) | IExprKind::FuncChoice(_) => None,
            // The perturbation equations', which are not differentiated.
            IExprKind::UserDiff(..) => return Err(()),
            IExprKind::Predef(Predef::Pixel) => Some(cx(IExprKind::Var(self.dpix))),
            IExprKind::Predef(Predef::Z) => Some(cx(IExprKind::Var(self.dz))),
            IExprKind::Predef(_) => None,
            IExprKind::Var(v) => self.dvar[*v].map(|dv| cx(IExprKind::Var(dv))),
            IExprKind::Elem(..) if f(e) => return Err(()),
            IExprKind::Elem(..) => None,
            // A real number made complex, or a complex built from parts:
            // differentiable only where it does not follow the pixel.
            IExprKind::Convert(a) | IExprKind::Modulus(a) => {
                if f(a) {
                    return Err(());
                }
                None
            }
            IExprKind::MakeComplex(a, b) => {
                if f(a) || f(b) {
                    return Err(());
                }
                None
            }
            IExprKind::Unary(UnOp::Neg, a) => self.d(a)?.map(neg),
            IExprKind::Unary(UnOp::Not, _) => None,
            IExprKind::Binary(op, a, b) => {
                let (da, db) = (self.d(a)?, self.d(b)?);
                match op {
                    BinOp::Add => match (da, db) {
                        (None, None) => None,
                        (Some(x), None) | (None, Some(x)) => Some(x),
                        (Some(x), Some(y)) => Some(bin(BinOp::Add, x, y)),
                    },
                    BinOp::Sub => match (da, db) {
                        (None, None) => None,
                        (Some(x), None) => Some(x),
                        (None, Some(y)) => Some(neg(y)),
                        (Some(x), Some(y)) => Some(bin(BinOp::Sub, x, y)),
                    },
                    BinOp::Mul => match (da, db) {
                        (None, None) => None,
                        (Some(x), None) => Some(bin(BinOp::Mul, x, as_cx(b))),
                        (None, Some(y)) => Some(bin(BinOp::Mul, as_cx(a), y)),
                        (Some(x), Some(y)) => Some(bin(BinOp::Add, bin(BinOp::Mul, x, as_cx(b)), bin(BinOp::Mul, as_cx(a), y))),
                    },
                    // (da b - a db) / b^2
                    BinOp::Div => match (da, db) {
                        (None, None) => None,
                        (Some(x), None) => Some(bin(BinOp::Div, x, as_cx(b))),
                        (dx, Some(y)) => {
                            let top = match dx {
                                Some(x) => bin(BinOp::Sub, bin(BinOp::Mul, x, as_cx(b)), bin(BinOp::Mul, as_cx(a), y)),
                                None => neg(bin(BinOp::Mul, as_cx(a), y)),
                            };
                            Some(bin(BinOp::Div, top, call(Sqr, as_cx(b))))
                        }
                    },
                    // a^b = exp(b log a): b a^(b-1) da + a^b log(a) db.
                    BinOp::Pow => {
                        let ab = bin(BinOp::Pow, as_cx(a), as_cx(b));
                        let first = da.map(|x| {
                            let pow1 = bin(BinOp::Pow, as_cx(a), bin(BinOp::Sub, as_cx(b), konst(1.0, 0.0)));
                            bin(BinOp::Mul, bin(BinOp::Mul, as_cx(b), pow1), x)
                        });
                        let second = db.map(|y| bin(BinOp::Mul, bin(BinOp::Mul, ab, call(Log, as_cx(a))), y));
                        match (first, second) {
                            (None, None) => None,
                            (Some(x), None) | (None, Some(x)) => Some(x),
                            (Some(x), Some(y)) => Some(bin(BinOp::Add, x, y)),
                        }
                    }
                    // Comparisons and logic are bools, never here.
                    _ => None,
                }
            }
            IExprKind::PowInt(a, n) => match (self.d(a)?, *n) {
                (None, _) | (_, 0) => None,
                (Some(x), 1) => Some(x),
                // The square's derivative as the built-in Mandelbrot
                // writes it, 2 z dz, so the two agree to the bit.
                (Some(x), 2) => Some(bin(BinOp::Mul, konst(2.0, 0.0), times(as_cx(a), x))),
                (Some(x), n) => {
                    let pow = cx(IExprKind::PowInt(Box::new(as_cx(a)), n - 1));
                    Some(times(bin(BinOp::Mul, konst(n as f64, 0.0), pow), x))
                }
            },
            IExprKind::Call(fun, a) => {
                let Some(da) = self.d(a)? else {
                    // Constant in the pixel: any function of it is too.
                    return Ok(None);
                };
                let a = as_cx(a);
                let one = konst(1.0, 0.0);
                let sq = |x: IExpr| call(Sqr, x);
                let factor = match fun {
                    Sqr => return Ok(Some(bin(BinOp::Mul, konst(2.0, 0.0), times(a, da)))),
                    Ident | F32 => return Ok(Some(da)),
                    Zero => return Ok(None),
                    // An effect's image: no formula derives through it.
                    SampleR | SampleG | SampleB | SampleA | LoadR | LoadG | LoadB | LoadA | Cell | PaletteR | PaletteG | PaletteB | NbrX | NbrY | NbrZ | NbrW | SimRand | InitAt | Pcg | HostInt | Tap | Disc | Hash2 => return Ok(None),
                    // Functions of an int's bits: constant between their jumps.
                    CountOnes | LeadingZeros | TrailingZeros | ReverseBits | FloatBits | BitsFloat => return Ok(None),
                    // A sawtooth's slope is 1, between its jumps.
                    Fract => return Ok(Some(da)),
                    Sqrt => bin(BinOp::Div, konst(0.5, 0.0), call(Sqrt, a)),
                    Log => bin(BinOp::Div, one, a),
                    Exp => call(Exp, a),
                    Sin => call(Cos, a),
                    Cos => neg(call(Sin, a)),
                    Tan => bin(BinOp::Div, one, sq(call(Cos, a))),
                    Cotan => neg(bin(BinOp::Div, one, sq(call(Sin, a)))),
                    Sinh => call(Cosh, a),
                    Cosh => call(Sinh, a),
                    Tanh => bin(BinOp::Div, one, sq(call(Cosh, a))),
                    Cotanh => neg(bin(BinOp::Div, one, sq(call(Sinh, a)))),
                    Recip => neg(bin(BinOp::Div, one, sq(a))),
                    Asin => bin(BinOp::Div, one.clone(), call(Sqrt, bin(BinOp::Sub, one, sq(a)))),
                    Acos => neg(bin(BinOp::Div, one.clone(), call(Sqrt, bin(BinOp::Sub, one, sq(a))))),
                    Atan => bin(BinOp::Div, one.clone(), bin(BinOp::Add, one, sq(a))),
                    Asinh => bin(BinOp::Div, one.clone(), call(Sqrt, bin(BinOp::Add, sq(a), one))),
                    Acosh => bin(
                        BinOp::Div,
                        one.clone(),
                        bin(BinOp::Mul, call(Sqrt, bin(BinOp::Sub, a.clone(), one.clone())), call(Sqrt, bin(BinOp::Add, a, one))),
                    ),
                    Atanh => bin(BinOp::Div, one.clone(), bin(BinOp::Sub, one, sq(a))),
                    Expm1 => call(Exp, a),
                    Log1p => bin(BinOp::Div, one.clone(), bin(BinOp::Add, one, a)),
                    // Folds, parts, roundings: not complex-differentiable.
                    Abs | Cabs | Real | Imag | Conj | Flip | Atan2 | Round | Trunc | Ceil | Floor | RoundEven | Log2 | Cosxx | IsInf | IsNan | Reduce => {
                        return Err(())
                    }
                };
                Some(times(factor, da))
            }
            // The user's choice decides, at run time, and it may be a fold
            // with no complex derivative: one on the pixel's path takes the
            // Jacobian, which has the right one for every choice (step 9d;
            // this pass gave a fold zero, and distance estimation went
            // flat).
            IExprKind::UserCall(_, a) => {
                if f(a) {
                    return Err(());
                }
                None
            }
            IExprKind::UserDeriv(..) | IExprKind::UserJac(..) | IExprKind::Bool(_) | IExprKind::Int(_) | IExprKind::Float(_) => None,
        })
    }
}

/// The program extended with its Jacobian (the module's docs): `None`
/// when the iterate depends on the pixel through something with no
/// derivative at all (another formula's perturbation equations).
pub fn with_jacobian(p: &Program) -> Option<Program> {
    let taint = tainted(p);
    let need = needed(p);
    // An array keeps no derivatives: one the iterate needs that follows
    // the pixel has none.
    if p.vars.iter().enumerate().any(|(i, v)| v.is_array() && taint[i] && need[i]) {
        return None;
    }
    let mut out = p.clone();
    let mut dvar: Vec<Option<(VarId, VarId)>> = vec![None; p.vars.len()];
    let companion = |out: &mut Program, name: String| {
        out.vars.push(Var { name, ty: Ty::Complex, span: Default::default(), stored_real: false, global: false, perturb: false, dims: Vec::new(), size: Vec::new() });
        out.vars.len() - 1
    };
    for (i, v) in p.vars.iter().enumerate() {
        // A global is one value per image: constant in the pixel. So is a
        // variable nothing pixel-dependent is ever assigned to.
        if matches!(v.ty, Ty::Complex | Ty::Float) && need[i] && taint[i] && !v.global && !v.is_array() {
            let pv = companion(&mut out, format!("d_{}", v.name));
            let qv = companion(&mut out, format!("dq_{}", v.name));
            dvar[i] = Some((pv, qv));
        }
    }
    let dz = (companion(&mut out, "d_z".to_string()), companion(&mut out, "dq_z".to_string()));
    let dpix = pixel_unit(&mut out);
    let j = J { dvar: &dvar, dz, dpix, pixel_z: None, base: out.vars.len(), temps: RefCell::new(Vec::new()), prelude: RefCell::new(Vec::new()) };
    let init = [vec![set_unit(dpix)], j.stmts(&p.init)?].concat();
    let loop_body = j.stmts(&p.loop_body)?;
    out.vars.extend(j.temps.into_inner());
    out.init = init;
    out.loop_body = loop_body;
    out.dz_var = Some(dz.0);
    out.dzq_var = Some(dz.1);
    out.dpixel_var = Some(dpix);
    Some(out)
}

/// What a tangent starts from ([`with_tangent`]): the iterate, or a
/// state variable, real or complex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seed {
    Z,
    Var(VarId),
}

/// **The program carrying a tangent** (engine-work-plan.md, E2): the
/// derivative of its state with respect to the state's start -- `seeds`,
/// one complex variable (or the iterate) or one or two real ones, as
/// `start` (the init) leaves them -- rather than the pixel. With two real
/// seeds they are the plane's two axes, so the tangent is the whole 2x2
/// real Jacobian; one real seed is a line; a complex one its own plane.
///
/// It is [`with_jacobian`]'s transform from other roots: a pair `(P, Q)`
/// for every variable the seeds depend on that follows them, set as the
/// init ends (each seed's to the identity, the rest zero; the pixel's
/// own derivative stays zero). Every pass then ends by measuring the
/// tangent -- `N`, the largest entry of the seeds' 2x2 block, floored at
/// 1e-20 -- dividing every pair by it and adding `ln N` up, so it never
/// overflows; a tangent collapsed to the floor (started on a critical
/// point, say) starts again from the identity. The chaos indicators ([`Predef::Growth`], `Lyapunov`,
/// `Fli`, `Megno`) read in the loop are rewritten as the statements
/// computing them from the tangent as it stands, so each counts this
/// pass when read after the state's update; the back ends never see
/// them. An error where the loop holds what the Jacobian cannot follow
/// (a `break`, an early `return`), an array the seeds read follows them,
/// or an indicator is read outside the loop.
pub fn with_tangent(p: &Program, seeds: &[Seed]) -> Result<Program, String> {
    let complex = |s: &Seed| match s {
        Seed::Z => true,
        Seed::Var(v) => p.vars[*v].ty == Ty::Complex,
    };
    match seeds {
        [a] if complex(a) || p.vars.get(match a { Seed::Var(v) => *v, Seed::Z => 0 }).is_some_and(|v| v.ty == Ty::Float) => {}
        [a, b] if !complex(a) && !complex(b) && a != b => {}
        _ => return Err("a tangent starts from one complex state field or one or two real ones".into()),
    }
    for s in seeds {
        if let Seed::Var(v) = s {
            let var = &p.vars[*v];
            if var.global || var.is_array() || !matches!(var.ty, Ty::Float | Ty::Complex) {
                return Err(format!("the tangent's `{}` is not a number the state keeps", var.name.trim_start_matches("s_")));
            }
        }
    }
    let indicators = [Predef::Growth, Predef::Lyapunov, Predef::Fli, Predef::Megno];
    let read_in = |stmts: &[IStmt]| stmts_read(stmts, &|q| indicators.contains(&q));
    if read_in(&p.init) || p.bailout.as_ref().is_some_and(|b| expr_reads(b, &|q| indicators.contains(&q))) {
        return Err("the chaos indicators (`ctx.growth`, `ctx.lyapunov`, `ctx.fli`, `ctx.megno`) are read in `step`".into());
    }
    let seed_z = seeds.contains(&Seed::Z);
    let mut start = vec![false; p.vars.len()];
    for s in seeds {
        if let Seed::Var(v) = s {
            start[*v] = true;
        }
    }
    let taint = tainted_from(p, start.clone(), Roots { pixel: false, z: seed_z, pixel_z: false });
    let need = needed_from(p, start.clone(), seed_z);
    if let Some(i) = p.vars.iter().enumerate().position(|(i, v)| v.is_array() && taint[i] && need[i]) {
        return Err(format!("the tangent cannot follow an array (`{}`)", p.vars[i].name.trim_start_matches("s_")));
    }
    let mut out = p.clone();
    let companion = |out: &mut Program, name: String, ty: Ty| {
        out.vars.push(Var { name, ty, span: Default::default(), stored_real: false, global: false, perturb: false, dims: Vec::new(), size: Vec::new() });
        out.vars.len() - 1
    };
    let mut dvar: Vec<Option<(VarId, VarId)>> = vec![None; p.vars.len()];
    let mut pairs = Vec::new();
    for (i, v) in p.vars.iter().enumerate() {
        if matches!(v.ty, Ty::Complex | Ty::Float) && need[i] && taint[i] && !v.global && !v.is_array() {
            let pv = companion(&mut out, format!("t_{}", v.name), Ty::Complex);
            let qv = companion(&mut out, format!("tq_{}", v.name), Ty::Complex);
            dvar[i] = Some((pv, qv));
            pairs.push((pv, qv));
        }
    }
    let dz = (companion(&mut out, "t_z".to_string(), Ty::Complex), companion(&mut out, "tq_z".to_string(), Ty::Complex));
    pairs.push(dz);
    let dpix = pixel_unit(&mut out);
    // The indicators' running sums: passes, growths, their running
    // maximum, the MEGNO sums; and what a measure or a read computes.
    let real = |out: &mut Program, name: &str| companion(out, name.to_string(), Ty::Float);
    let [n, sum, fli, wsum, ysum, norm, rg, rl, rf, rm] =
        ["t_passes", "t_sum", "t_fli", "t_wsum", "t_ysum", "t_norm", "t_growth", "t_lyapunov", "t_fli_now", "t_megno"].map(|name| real(&mut out, name));
    let j = J { dvar: &dvar, dz, dpix, pixel_z: None, base: out.vars.len(), temps: RefCell::new(Vec::new()), prelude: RefCell::new(Vec::new()) };
    let body = j.stmts(&p.loop_body).ok_or("the tangent cannot follow this step (a `break`, an early `return`, or a call it has no derivative for)")?;
    out.vars.extend(j.temps.into_inner());

    // The seeds' 2x2 block, entry by entry: a real value's pair has
    // Q = conj(P), so its row is (2 re P, -2 im P); a complex one's
    // columns are P + Q and i (P - Q).
    let seed_pairs: Vec<(VarId, VarId, bool)> = seeds
        .iter()
        .map(|s| match s {
            Seed::Z => (dz.0, dz.1, true),
            Seed::Var(v) => {
                let (pv, qv) = dvar[*v].expect("a seed follows itself");
                (pv, qv, p.vars[*v].ty == Ty::Complex)
            }
        })
        .collect();
    let fvar = |v: VarId| IExpr { kind: IExprKind::Var(v), ty: Ty::Float };
    let flt = |x: f64| IExpr { kind: IExprKind::Float(x), ty: Ty::Float };
    let fbin = |op: BinOp, a: IExpr, b: IExpr| IExpr { kind: IExprKind::Binary(op, Box::new(a), Box::new(b)), ty: Ty::Float };
    let fcall = |f: Builtin, a: IExpr| IExpr { kind: IExprKind::Call(f, Box::new(a)), ty: Ty::Float };
    let gt = |a: IExpr, b: IExpr| IExpr { kind: IExprKind::Binary(BinOp::Gt, Box::new(a), Box::new(b)), ty: Ty::Bool };
    let set = |v: VarId, e: IExpr| IStmt::Assign(Place::Var(v), e);
    let measure = || {
        let mut s = vec![set(norm, flt(1e-20))];
        for &(pv, qv, cplx) in &seed_pairs {
            let entries: Vec<IExpr> = if cplx {
                let plus = bin(BinOp::Add, var(pv), var(qv));
                let minus = bin(BinOp::Sub, var(pv), var(qv));
                vec![fcall(Builtin::Real, plus.clone()), fcall(Builtin::Imag, plus), fcall(Builtin::Imag, minus.clone()), fcall(Builtin::Real, minus)]
            } else {
                vec![fbin(BinOp::Mul, flt(2.0), fcall(Builtin::Real, var(pv))), fbin(BinOp::Mul, flt(2.0), fcall(Builtin::Imag, var(pv)))]
            };
            for e in entries {
                let a = fcall(Builtin::Abs, e);
                s.push(IStmt::If { arms: vec![(gt(a.clone(), fvar(norm)), vec![set(norm, a)])], otherwise: Vec::new() });
            }
        }
        s
    };
    // A read: the indicators with this pass counted, from the sums so far
    // and the tangent as it stands.
    let read = || {
        let mut s = measure();
        let k = fbin(BinOp::Add, fvar(n), flt(1.0));
        s.push(set(rg, fcall(Builtin::Log, fvar(norm))));
        s.push(set(rl, fbin(BinOp::Div, fbin(BinOp::Add, fvar(sum), fvar(rg)), k.clone())));
        s.push(set(rf, fbin(BinOp::Add, fvar(sum), fvar(rg))));
        s.push(IStmt::If { arms: vec![(gt(fvar(fli), fvar(rf)), vec![set(rf, fvar(fli))])], otherwise: Vec::new() });
        let y = fbin(BinOp::Div, fbin(BinOp::Mul, flt(2.0), fbin(BinOp::Add, fvar(wsum), fbin(BinOp::Mul, k.clone(), fvar(rg)))), k.clone());
        s.push(set(rm, fbin(BinOp::Div, fbin(BinOp::Add, fvar(ysum), y), k)));
        s
    };
    let swap = |q: Predef| match q {
        Predef::Growth => Some(fvar(rg)),
        Predef::Lyapunov => Some(fvar(rl)),
        Predef::Fli => Some(fvar(rf)),
        Predef::Megno => Some(fvar(rm)),
        _ => None,
    };
    let mut body = rewrite_reads(&body, &|q| indicators.contains(&q), &read, &swap);
    // The pass's end: measured, counted, renormalised.
    body.extend(measure());
    body.push(set(rg, fcall(Builtin::Log, fvar(norm))));
    body.push(set(n, fbin(BinOp::Add, fvar(n), flt(1.0))));
    body.push(set(sum, fbin(BinOp::Add, fvar(sum), fvar(rg))));
    body.push(IStmt::If { arms: vec![(gt(fvar(sum), fvar(fli)), vec![set(fli, fvar(sum))])], otherwise: Vec::new() });
    body.push(set(wsum, fbin(BinOp::Add, fvar(wsum), fbin(BinOp::Mul, fvar(n), fvar(rg)))));
    body.push(set(ysum, fbin(BinOp::Add, fvar(ysum), fbin(BinOp::Div, fbin(BinOp::Mul, flt(2.0), fvar(wsum)), fvar(n)))));
    // The pairs whose values pass from one pass to the next: those of the
    // variables the loop reads before it certainly writes them (the
    // state, and what `start` leaves for the loop), the iterate's and the
    // seeds'. A local's pair is worked out again from them each pass
    // before it is read, so it is neither renormalised nor reset: doing
    // so read every local's pair at the pass's end, where its branch may
    // not have run, which made every one a field of the state -- 830 of
    // them in Folded Rational's tangent twin, a 3 GB GPU compile
    // (output/formula-sessions-feedback.md, item 3).
    let mut flow_of_loop = super::check::Flow::default();
    super::check::flow(&p.loop_body, &mut flow_of_loop);
    let mut kept: Vec<(VarId, VarId)> = (0..p.vars.len())
        .filter(|i| flow_of_loop.exposed.contains(i) || start[*i])
        .filter_map(|i| dvar[i])
        .collect();
    kept.push(dz);
    let pairs = kept;
    // The tangent from the state as it stands: every pair zero, each
    // seed's the identity.
    let zero = konst(0.0, 0.0);
    let reals: Vec<&(VarId, VarId, bool)> = seed_pairs.iter().filter(|s| !s.2).collect();
    let mut seeded = Vec::new();
    for &(pv, qv) in &pairs {
        seeded.push(set(pv, zero.clone()));
        seeded.push(set(qv, zero.clone()));
    }
    for &(pv, qv, cplx) in &seed_pairs {
        let (sp, sq) = if cplx {
            (konst(1.0, 0.0), zero.clone())
        } else if reals.first().is_some_and(|s| s.0 == pv) {
            // re(d): the first axis.
            (konst(0.5, 0.0), konst(0.5, 0.0))
        } else {
            // im(d): the second.
            (konst(0.0, -0.5), konst(0.0, 0.5))
        };
        seeded.push(set(pv, sp));
        seeded.push(set(qv, sq));
    }
    // Renormalised; or, collapsed to the floor (a critical point, where
    // the derivative is zero and would stay so), started again: that pass
    // counts ln 1e-20, as a hand-carried `ln(max(d, 1e-20))` does.
    let by = as_cx(&fvar(norm));
    let mut scaled = Vec::new();
    for &(pv, qv) in &pairs {
        scaled.push(set(pv, bin(BinOp::Div, var(pv), by.clone())));
        scaled.push(set(qv, bin(BinOp::Div, var(qv), by.clone())));
    }
    body.push(IStmt::If { arms: vec![(gt(fvar(norm), flt(1e-20)), scaled)], otherwise: seeded.clone() });

    // The init as it was, then the tangent from the state it leaves, the
    // sums zero.
    let mut init = vec![set(dpix, zero.clone())];
    init.extend(p.init.iter().cloned());
    init.extend(seeded);
    for v in [n, sum, fli, wsum, ysum] {
        init.push(set(v, flt(0.0)));
    }
    out.init = init;
    out.loop_body = body;
    out.tangent = true;
    Ok(out)
}

/// **A solid's derivative along its position** (`INFO.tangent:
/// "position"`; docs/archive/projects/solid-tangent.md): the derivative of the
/// state the solid reads it of -- the fields its `ctx.dpos`, `ctx.stretch`
/// and `ctx.dstretch` name, the [`Host::Dpos`] placeholders the lowering
/// left -- with respect to its position's three axes.
///
/// [`J`] twice, each variable a pair a root: the position's x and y as one
/// complex direction (`#pixel`, as a formula's pixel derivative), its z
/// (`#pixelz`) as a second. A real variable's column along x is its first
/// pair's `P + Q`, along y `i (P - Q)`, along z its second pair's `P + Q`.
/// At every pass's end the pairs that pass to the next pass -- what the
/// loop reads before it writes, the fields read, and the previous
/// columns -- are divided by their largest entry `N` and `ln N` added to
/// a scale, so a converging orbit's derivative (which shrinks past f32
/// within a few steps) and an escaping one's stay in range. The previous
/// columns ([`Host::DposPrev`], `ctx.dstretch`) are the fields' pairs as
/// each pass begins. The placeholders become those expressions; the
/// result is an ordinary program. An error where `start` or `escaped`
/// reads one, a placeholder's first argument is no state part, or the
/// step holds what the derivative cannot follow.
pub fn with_position_tangent(p: &Program) -> Result<Program, String> {
    use super::builtins::Host;
    // The placeholders: the parts they read, now and a pass ago.
    let mut targets = vec![false; p.vars.len()];
    let mut prev = vec![false; p.vars.len()];
    // The parts `ctx.basin_distance` reads as the last step began, and
    // the lengths of the steps before.
    let mut basin = vec![false; p.vars.len()];
    let mut wrong: Option<String> = None;
    for body in [&p.loop_body, &p.final_body] {
        hosts_in(body, &mut |h, args| {
            let state = |a: Option<&IExpr>| match a.map(|a| &a.kind) {
                Some(IExprKind::Var(v)) if p.vars[*v].ty == Ty::Float && !p.vars[*v].global => Some(*v),
                _ => None,
            };
            if matches!(h, Host::BasinPrev | Host::BasinStep) {
                let step = h == Host::BasinPrev || matches!(args.get(1).map(|a| &a.kind), Some(IExprKind::Int(1 | 2)));
                match state(args.first()) {
                    Some(v) if step => basin[v] = true,
                    _ => wrong = Some("`ctx.basin_distance` reads a field of the state, a number or a vector: `ctx.basin_distance(s.z)`".into()),
                }
                return;
            }
            if !matches!(h, Host::Dpos | Host::DposPrev) {
                return;
            }
            match (args.first().map(|a| &a.kind), args.get(1).map(|a| &a.kind)) {
                (Some(IExprKind::Var(v)), Some(IExprKind::Int(k))) if (0..3).contains(k) && p.vars[*v].ty == Ty::Float && !p.vars[*v].global => {
                    targets[*v] = true;
                    if h == Host::DposPrev {
                        prev[*v] = true;
                    }
                }
                _ => wrong = Some("`ctx.dpos` reads a field of the state, a number or a vector's, along axis 0, 1 or 2: `ctx.dpos(s.z, 0)`".into()),
            }
        });
    }
    if let Some(w) = wrong {
        return Err(w);
    }
    let mut early = false;
    hosts_in(&p.init, &mut |h, _| early |= h.tangent());
    if let Some(b) = &p.bailout {
        hosts_in_expr(b, &mut |h, _| early |= h.tangent());
    }
    if early {
        return Err("a solid's derivative is read in `step` and `distance`: `start` sets the state it starts from, and `escaped` is one test".into());
    }
    let need = needed_from(p, targets.clone(), false);
    let taint_xy = tainted_from(p, vec![false; p.vars.len()], Roots { pixel: true, z: false, pixel_z: false });
    let taint_z = tainted_from(p, vec![false; p.vars.len()], Roots { pixel: false, z: false, pixel_z: true });
    if let Some(i) = p.vars.iter().enumerate().position(|(i, v)| v.is_array() && need[i] && (taint_xy[i] || taint_z[i])) {
        return Err(format!("the derivative cannot follow an array (`{}`)", p.vars[i].name.trim_start_matches("s_")));
    }
    let mut out = p.clone();
    let companion = |out: &mut Program, name: String| {
        out.vars.push(Var { name, ty: Ty::Complex, span: Default::default(), stored_real: false, global: false, perturb: false, dims: Vec::new(), size: Vec::new() });
        out.vars.len() - 1
    };
    let follows = |taint: &[bool], i: usize, v: &Var| matches!(v.ty, Ty::Complex | Ty::Float) && need[i] && taint[i] && !v.global && !v.is_array();
    // The pairs: x and y's, then z's.
    let mut pair_xy: Vec<Option<(VarId, VarId)>> = vec![None; p.vars.len()];
    let mut pair_z: Vec<Option<(VarId, VarId)>> = vec![None; p.vars.len()];
    for (i, v) in p.vars.iter().enumerate() {
        if follows(&taint_xy, i, v) {
            pair_xy[i] = Some((companion(&mut out, format!("t_{}", v.name)), companion(&mut out, format!("tq_{}", v.name))));
        }
        if follows(&taint_z, i, v) {
            pair_z[i] = Some((companion(&mut out, format!("tz_{}", v.name)), companion(&mut out, format!("tzq_{}", v.name))));
        }
    }
    // The units: `#pixel`'s along x and y (its pair (1, 0)), `#pixelz`'s
    // along z (a real direction's, (0.5, 0.5)); and the iterate's pairs,
    // which a solid never reads (its iterate is a state field).
    let unit_xy = companion(&mut out, "t_pixel".into());
    let none_xy = (companion(&mut out, "t_z".into()), companion(&mut out, "tq_z".into()));
    let zero_xy = companion(&mut out, "tz_pixel".into());
    let unit_z = (companion(&mut out, "tz_pixelz".into()), companion(&mut out, "tzq_pixelz".into()));
    let none_z = (companion(&mut out, "tz_z".into()), companion(&mut out, "tzq_z".into()));
    // Pass one: x and y.
    let j = J { dvar: &pair_xy, dz: none_xy, dpix: unit_xy, pixel_z: None, base: out.vars.len(), temps: RefCell::new(Vec::new()), prelude: RefCell::new(Vec::new()) };
    let follow = "the derivative cannot follow this step (a `break`, an early `return`, a call of a variation, or a call it has no derivative for)";
    let init = j.stmts(&p.init).ok_or(follow)?;
    let body = j.stmts(&p.loop_body).ok_or(follow)?;
    out.vars.extend(j.temps.into_inner());
    // Pass two: z, over the first pass's statements, whose companions it
    // passes through as it does any variable it does not follow.
    let mut pair_z_all = pair_z.clone();
    pair_z_all.resize(out.vars.len(), None);
    let j = J { dvar: &pair_z_all, dz: none_z, dpix: zero_xy, pixel_z: Some(unit_z), base: out.vars.len(), temps: RefCell::new(Vec::new()), prelude: RefCell::new(Vec::new()) };
    let init = j.stmts(&init).ok_or(follow)?;
    let mut body = j.stmts(&body).ok_or(follow)?;
    out.vars.extend(j.temps.into_inner());

    let real_var = |out: &mut Program, name: &str| {
        out.vars.push(Var { name: name.into(), ty: Ty::Float, span: Default::default(), stored_real: false, global: false, perturb: false, dims: Vec::new(), size: Vec::new() });
        out.vars.len() - 1
    };
    let scale = real_var(&mut out, "t_scale");
    let norm = real_var(&mut out, "t_norm");
    // `ctx.basin_distance`'s history: each part as the step began, and
    // its squared change over the two steps before -- set as each pass
    // begins, before the step moves it.
    let mut history: Vec<Option<[VarId; 3]>> = vec![None; p.vars.len()];
    let mut moves = Vec::new();
    let mut settle = Vec::new();
    for i in (0..p.vars.len()).filter(|&i| basin[i]) {
        let name = p.vars[i].name.clone();
        let h = [real_var(&mut out, &format!("tbp_{name}")), real_var(&mut out, &format!("tbs1_{name}")), real_var(&mut out, &format!("tbs2_{name}"))];
        let fv = |v: VarId| IExpr { kind: IExprKind::Var(v), ty: Ty::Float };
        let change = IExpr { kind: IExprKind::Binary(BinOp::Sub, Box::new(fv(i)), Box::new(fv(h[0]))), ty: Ty::Float };
        moves.push(IStmt::Assign(Place::Var(h[2]), fv(h[1])));
        moves.push(IStmt::Assign(Place::Var(h[1]), IExpr { kind: IExprKind::Binary(BinOp::Mul, Box::new(change.clone()), Box::new(change)), ty: Ty::Float }));
        moves.push(IStmt::Assign(Place::Var(h[0]), fv(i)));
        settle.push(IStmt::Assign(Place::Var(h[0]), fv(i)));
        for &s in &h[1..] {
            settle.push(IStmt::Assign(Place::Var(s), IExpr { kind: IExprKind::Float(0.0), ty: Ty::Float }));
        }
        history[i] = Some(h);
    }
    // The previous columns: the fields' pairs as each pass begins.
    let mut prev_xy: Vec<Option<(VarId, VarId)>> = vec![None; p.vars.len()];
    let mut prev_z: Vec<Option<(VarId, VarId)>> = vec![None; p.vars.len()];
    let mut copies = Vec::new();
    for i in (0..p.vars.len()).filter(|&i| prev[i]) {
        let name = p.vars[i].name.clone();
        if let Some((pv, qv)) = pair_xy[i] {
            let c = (companion(&mut out, format!("tp_{name}")), companion(&mut out, format!("tpq_{name}")));
            copies.push(IStmt::Assign(Place::Var(c.0), var(pv)));
            copies.push(IStmt::Assign(Place::Var(c.1), var(qv)));
            prev_xy[i] = Some(c);
        }
        if let Some((pv, qv)) = pair_z[i] {
            let c = (companion(&mut out, format!("tzp_{name}")), companion(&mut out, format!("tzpq_{name}")));
            copies.push(IStmt::Assign(Place::Var(c.0), var(pv)));
            copies.push(IStmt::Assign(Place::Var(c.1), var(qv)));
            prev_z[i] = Some(c);
        }
    }
    body.splice(0..0, copies);
    body.splice(0..0, moves);

    // The pass's end: what passes on, divided by its largest entry.
    let mut flow_of_loop = super::check::Flow::default();
    super::check::flow(&p.loop_body, &mut flow_of_loop);
    let mut kept: Vec<(VarId, VarId)> = Vec::new();
    for i in 0..p.vars.len() {
        if flow_of_loop.exposed.contains(&i) || targets[i] {
            kept.extend(pair_xy[i]);
            kept.extend(pair_z[i]);
        }
        kept.extend(prev_xy[i]);
        kept.extend(prev_z[i]);
    }
    let fvar = |v: VarId| IExpr { kind: IExprKind::Var(v), ty: Ty::Float };
    let flt = |x: f64| IExpr { kind: IExprKind::Float(x), ty: Ty::Float };
    let fcall = |f: Builtin, a: IExpr| IExpr { kind: IExprKind::Call(f, Box::new(a)), ty: Ty::Float };
    let gt = |a: IExpr, b: IExpr| IExpr { kind: IExprKind::Binary(BinOp::Gt, Box::new(a), Box::new(b)), ty: Ty::Bool };
    let set = |v: VarId, e: IExpr| IStmt::Assign(Place::Var(v), e);
    body.push(set(norm, flt(0.0)));
    for &(pv, qv) in &kept {
        for c in [pv, qv] {
            for part in [Builtin::Real, Builtin::Imag] {
                let a = fcall(Builtin::Abs, fcall(part, var(c)));
                body.push(IStmt::If { arms: vec![(gt(a.clone(), fvar(norm)), vec![set(norm, a)])], otherwise: Vec::new() });
            }
        }
    }
    let by = as_cx(&fvar(norm));
    let mut scaled: Vec<IStmt> = kept.iter().flat_map(|&(pv, qv)| [set(pv, bin(BinOp::Div, var(pv), by.clone())), set(qv, bin(BinOp::Div, var(qv), by.clone()))]).collect();
    scaled.push(set(scale, IExpr { kind: IExprKind::Binary(BinOp::Add, Box::new(fvar(scale)), Box::new(fcall(Builtin::Log, fvar(norm)))), ty: Ty::Float }));
    // A derivative of nothing (every entry zero) is left as it is.
    body.push(IStmt::If { arms: vec![(gt(fvar(norm), flt(1e-30)), scaled)], otherwise: Vec::new() });

    // The placeholders, now: a part's column from its pairs.
    let column = |pairs: (&[Option<(VarId, VarId)>], &[Option<(VarId, VarId)>]), v: VarId, k: i64| -> IExpr {
        let (xy, z) = pairs;
        let col = match k {
            0 => xy[v].map(|(pv, qv)| bin(BinOp::Add, var(pv), var(qv))),
            1 => xy[v].map(|(pv, qv)| times(konst(0.0, 1.0), bin(BinOp::Sub, var(pv), var(qv)))),
            _ => z[v].map(|(pv, qv)| bin(BinOp::Add, var(pv), var(qv))),
        };
        col.map_or_else(|| flt(0.0), |c| fcall(Builtin::Real, c))
    };
    let swap = |h: Host, args: &[IExpr]| -> Option<IExpr> {
        let part = || match (&args[0].kind, &args[1].kind) {
            (IExprKind::Var(v), IExprKind::Int(k)) => Some((*v, *k)),
            _ => None,
        };
        match h {
            Host::Dpos => part().map(|(v, k)| column((&pair_xy, &pair_z), v, k)),
            Host::DposPrev => part().map(|(v, k)| column((&prev_xy, &prev_z), v, k)),
            Host::DposScale => Some(fvar(scale)),
            Host::BasinPrev => match &args[0].kind {
                IExprKind::Var(v) => history[*v].map(|h| fvar(h[0])),
                _ => None,
            },
            Host::BasinStep => match (&args[0].kind, &args[1].kind) {
                (IExprKind::Var(v), IExprKind::Int(k)) => history[*v].map(|h| fvar(h[*k as usize])),
                _ => None,
            },
            _ => None,
        }
    };
    // The units first: `start` differentiates the position through them.
    let mut first = vec![
        set(zero_xy, konst(0.0, 0.0)),
        set(unit_xy, konst(1.0, 0.0)),
        set(unit_z.0, konst(0.5, 0.0)),
        set(unit_z.1, konst(0.5, 0.0)),
        set(scale, flt(0.0)),
    ];
    first.extend(init);
    // The history starts where `start` leaves the state.
    first.extend(settle);
    out.init = first;
    out.loop_body = replace_hosts(&body, &swap);
    out.final_body = replace_hosts(&p.final_body, &swap);
    out.tangent = true;
    Ok(out)
}

/// Every host call in statements (their expressions'), to `f`.
fn hosts_in(stmts: &[IStmt], f: &mut dyn FnMut(super::builtins::Host, &[IExpr])) {
    for s in stmts {
        match s {
            IStmt::Assign(_, e) => hosts_in_expr(e, f),
            IStmt::SetElem { index, value, .. } => {
                hosts_in_expr(index, f);
                hosts_in_expr(value, f);
            }
            IStmt::If { arms, otherwise } => {
                for (c, b) in arms {
                    hosts_in_expr(c, f);
                    hosts_in(b, f);
                }
                hosts_in(otherwise, f);
            }
            IStmt::While { cond, body } | IStmt::Repeat { body, cond } => {
                hosts_in_expr(cond, f);
                hosts_in(body, f);
            }
            IStmt::Map { input, .. } => input.iter().for_each(|e| hosts_in_expr(e, f)),
            IStmt::Host(_, args) => args.iter().for_each(|e| hosts_in_expr(e, f)),
            IStmt::Scope(b) => hosts_in(b, f),
            IStmt::Break | IStmt::Continue | IStmt::Return => {}
        }
    }
}

fn hosts_in_expr(e: &IExpr, f: &mut dyn FnMut(super::builtins::Host, &[IExpr])) {
    match &e.kind {
        IExprKind::Host(h, args) => {
            f(*h, args);
            args.iter().for_each(|a| hosts_in_expr(a, f));
        }
        IExprKind::Elem(_, a) | IExprKind::Convert(a) | IExprKind::Unary(_, a) | IExprKind::PowInt(a, _) | IExprKind::Modulus(a) | IExprKind::Call(_, a) | IExprKind::UserCall(_, a) | IExprKind::UserDeriv(_, a) | IExprKind::UserJac(_, a, _) => {
            hosts_in_expr(a, f)
        }
        IExprKind::MakeComplex(a, b) | IExprKind::Binary(_, a, b) | IExprKind::UserDiff(_, a, b) => {
            hosts_in_expr(a, f);
            hosts_in_expr(b, f);
        }
        _ => {}
    }
}

/// Statements with each host call `swap` answers replaced by its answer.
fn replace_hosts(stmts: &[IStmt], swap: &dyn Fn(super::builtins::Host, &[IExpr]) -> Option<IExpr>) -> Vec<IStmt> {
    let e = |x: &IExpr| replace_host_expr(x, swap);
    let body = |b: &[IStmt]| replace_hosts(b, swap);
    stmts
        .iter()
        .map(|s| match s {
            IStmt::Assign(place, x) => IStmt::Assign(place.clone(), e(x)),
            IStmt::SetElem { var, index, value } => IStmt::SetElem { var: *var, index: e(index), value: e(value) },
            IStmt::If { arms, otherwise } => IStmt::If { arms: arms.iter().map(|(c, b)| (e(c), body(b))).collect(), otherwise: body(otherwise) },
            IStmt::While { cond, body: b } => IStmt::While { cond: e(cond), body: body(b) },
            IStmt::Repeat { body: b, cond } => IStmt::Repeat { body: body(b), cond: e(cond) },
            IStmt::Map { call, input, out } => IStmt::Map { call: *call, input: Box::new([e(&input[0]), e(&input[1]), e(&input[2])]), out: *out },
            IStmt::Host(h, args) => IStmt::Host(*h, args.iter().map(e).collect()),
            IStmt::Scope(b) => IStmt::Scope(body(b)),
            other => other.clone(),
        })
        .collect()
}

fn replace_host_expr(x: &IExpr, swap: &dyn Fn(super::builtins::Host, &[IExpr]) -> Option<IExpr>) -> IExpr {
    let b = |a: &IExpr| Box::new(replace_host_expr(a, swap));
    let kind = match &x.kind {
        IExprKind::Host(h, args) => match swap(*h, args) {
            Some(y) => return y,
            None => IExprKind::Host(*h, args.iter().map(|a| replace_host_expr(a, swap)).collect()),
        },
        IExprKind::Elem(v, a) => IExprKind::Elem(*v, b(a)),
        IExprKind::Convert(a) => IExprKind::Convert(b(a)),
        IExprKind::Unary(op, a) => IExprKind::Unary(*op, b(a)),
        IExprKind::PowInt(a, k) => IExprKind::PowInt(b(a), *k),
        IExprKind::Modulus(a) => IExprKind::Modulus(b(a)),
        IExprKind::Call(f, a) => IExprKind::Call(*f, b(a)),
        IExprKind::UserCall(f, a) => IExprKind::UserCall(*f, b(a)),
        IExprKind::UserDeriv(f, a) => IExprKind::UserDeriv(*f, b(a)),
        IExprKind::UserJac(f, a, q) => IExprKind::UserJac(*f, b(a), *q),
        IExprKind::MakeComplex(p, q) => IExprKind::MakeComplex(b(p), b(q)),
        IExprKind::Binary(op, p, q) => IExprKind::Binary(*op, b(p), b(q)),
        IExprKind::UserDiff(f, p, q) => IExprKind::UserDiff(*f, b(p), b(q)),
        other => other.clone(),
    };
    IExpr { kind, ty: x.ty }
}

/// Whether an expression reads a predefined value `which` picks.
fn expr_reads(e: &IExpr, which: &dyn Fn(Predef) -> bool) -> bool {
    let f = |a: &IExpr| expr_reads(a, which);
    match &e.kind {
        IExprKind::Predef(q) => which(*q),
        IExprKind::Elem(_, a) | IExprKind::Convert(a) | IExprKind::Unary(_, a) | IExprKind::PowInt(a, _) | IExprKind::Modulus(a) | IExprKind::Call(_, a) | IExprKind::UserCall(_, a) | IExprKind::UserDeriv(_, a) | IExprKind::UserJac(_, a, _) => f(a),
        IExprKind::MakeComplex(a, b) | IExprKind::Binary(_, a, b) | IExprKind::UserDiff(_, a, b) => f(a) || f(b),
        IExprKind::Host(_, args) => args.iter().any(f),
        _ => false,
    }
}

/// Whether statements read a predefined value `which` picks, anywhere.
fn stmts_read(stmts: &[IStmt], which: &dyn Fn(Predef) -> bool) -> bool {
    stmts.iter().any(|s| own_reads(s, which) || children(s).iter().any(|b| stmts_read(b, which)))
}

/// Whether a statement's own expressions (not its bodies') read one.
fn own_reads(s: &IStmt, which: &dyn Fn(Predef) -> bool) -> bool {
    let r = |e: &IExpr| expr_reads(e, which);
    match s {
        IStmt::Assign(_, e) => r(e),
        IStmt::SetElem { index, value, .. } => r(index) || r(value),
        IStmt::If { arms, .. } => arms.iter().any(|(c, _)| r(c)),
        IStmt::While { cond, .. } | IStmt::Repeat { cond, .. } => r(cond),
        IStmt::Map { input, .. } => input.iter().any(r),
        IStmt::Host(_, args) => args.iter().any(r),
        IStmt::Scope(_) | IStmt::Break | IStmt::Continue | IStmt::Return => false,
    }
}

/// A statement's bodies.
fn children(s: &IStmt) -> Vec<&[IStmt]> {
    match s {
        IStmt::If { arms, otherwise } => arms.iter().map(|(_, b)| b.as_slice()).chain(std::iter::once(otherwise.as_slice())).collect(),
        IStmt::While { body, .. } | IStmt::Repeat { body, .. } | IStmt::Scope(body) => vec![body.as_slice()],
        _ => Vec::new(),
    }
}

/// `e` with each predefined value `swap` answers replaced.
fn swap_expr(e: &IExpr, swap: &dyn Fn(Predef) -> Option<IExpr>) -> IExpr {
    let b = |a: &IExpr| Box::new(swap_expr(a, swap));
    let kind = match &e.kind {
        IExprKind::Predef(q) => match swap(*q) {
            Some(x) => return x,
            None => e.kind.clone(),
        },
        IExprKind::Elem(v, a) => IExprKind::Elem(*v, b(a)),
        IExprKind::Convert(a) => IExprKind::Convert(b(a)),
        IExprKind::Unary(op, a) => IExprKind::Unary(*op, b(a)),
        IExprKind::PowInt(a, k) => IExprKind::PowInt(b(a), *k),
        IExprKind::Modulus(a) => IExprKind::Modulus(b(a)),
        IExprKind::Call(f, a) => IExprKind::Call(*f, b(a)),
        IExprKind::UserCall(f, a) => IExprKind::UserCall(*f, b(a)),
        IExprKind::UserDeriv(f, a) => IExprKind::UserDeriv(*f, b(a)),
        IExprKind::UserJac(f, a, q) => IExprKind::UserJac(*f, b(a), *q),
        IExprKind::MakeComplex(x, y) => IExprKind::MakeComplex(b(x), b(y)),
        IExprKind::Binary(op, x, y) => IExprKind::Binary(*op, b(x), b(y)),
        IExprKind::UserDiff(f, x, y) => IExprKind::UserDiff(*f, b(x), b(y)),
        IExprKind::Host(h, args) => IExprKind::Host(*h, args.iter().map(|a| swap_expr(a, swap)).collect()),
        other => other.clone(),
    };
    IExpr { kind, ty: e.ty }
}

/// Statements with every read of a predefined value `which` picks
/// replaced by `swap`'s variable, `read`'s statements computing them put
/// before each statement whose own expressions read one.
fn rewrite_reads(stmts: &[IStmt], which: &dyn Fn(Predef) -> bool, read: &dyn Fn() -> Vec<IStmt>, swap: &dyn Fn(Predef) -> Option<IExpr>) -> Vec<IStmt> {
    let mut out = Vec::new();
    for s in stmts {
        if own_reads(s, which) {
            out.extend(read());
        }
        let e = |x: &IExpr| swap_expr(x, swap);
        let body = |b: &[IStmt]| rewrite_reads(b, which, read, swap);
        out.push(match s {
            IStmt::Assign(place, x) => IStmt::Assign(place.clone(), e(x)),
            IStmt::SetElem { var, index, value } => IStmt::SetElem { var: *var, index: e(index), value: e(value) },
            IStmt::If { arms, otherwise } => IStmt::If { arms: arms.iter().map(|(c, b)| (e(c), body(b))).collect(), otherwise: body(otherwise) },
            IStmt::While { cond, body: b } => IStmt::While { cond: e(cond), body: body(b) },
            IStmt::Repeat { body: b, cond } => IStmt::Repeat { body: body(b), cond: e(cond) },
            IStmt::Map { call, input, out } => IStmt::Map { call: *call, input: Box::new([e(&input[0]), e(&input[1]), e(&input[2])]), out: *out },
            IStmt::Host(h, args) => IStmt::Host(*h, args.iter().map(e).collect()),
            IStmt::Scope(b) => IStmt::Scope(body(b)),
            other => other.clone(),
        });
    }
    out
}

/// A derivative pair `(P, Q)`, `None` for zero.
type Pair = Option<(IExpr, IExpr)>;

/// Each user-function choice's derivative at `a` as `A d + B conj(d)`,
/// statements writing `ra` and `rb` from `a` on a program of their own:
/// the rules the Jacobian takes for the function itself, applied to the
/// unit pair (1, 0), whose image is (A, B). The GPU's helper
/// (`uf_user_jac`) and the f64 model (`interp::user_jac`) run them, so
/// a user call in a Jacobian is [`IExprKind::UserJac`], not an arm per
/// choice.
pub(crate) struct UserJacForms {
    pub prog: Program,
    pub a: VarId,
    pub ra: VarId,
    pub rb: VarId,
    pub choices: Vec<Vec<IStmt>>,
}

pub(crate) fn user_jac_forms() -> &'static UserJacForms {
    static FORMS: std::sync::OnceLock<UserJacForms> = std::sync::OnceLock::new();
    FORMS.get_or_init(|| {
        // A program to hold the forms' variables, from the smallest
        // formula there is.
        let (file, _) = super::parser::parse_file("J {\nloop:\n z = z\nbailout:\n false\n}");
        let (base, _) = super::check::check(&file.entries[0], super::EntryKind::Formula, super::Dialect::UltraFractal);
        let mut prog = base.expect("the forms' program");
        prog.vars.clear();
        prog.loop_body.clear();
        let var_of = |prog: &mut Program, name: &str| {
            prog.vars.push(Var { name: name.into(), ty: Ty::Complex, span: Default::default(), stored_real: false, global: false, perturb: false, dims: Vec::new(), size: Vec::new() });
            prog.vars.len() - 1
        };
        let (a, ra, rb) = (var_of(&mut prog, "a"), var_of(&mut prog, "ra"), var_of(&mut prog, "rb"));
        let none: Vec<Option<(VarId, VarId)>> = Vec::new();
        let j = J { dvar: &none, dz: (ra, rb), dpix: ra, pixel_z: None, base: prog.vars.len(), temps: RefCell::new(Vec::new()), prelude: RefCell::new(Vec::new()) };
        let unit = (konst(1.0, 0.0), konst(0.0, 0.0));
        let choices = USER_FUNCTIONS
            .iter()
            .map(|&fun| {
                let (pa, pb) = j.call_pair(fun, var(a), unit.clone()).unwrap_or_else(|| (konst(0.0, 0.0), konst(0.0, 0.0)));
                let mut code = std::mem::take(&mut *j.prelude.borrow_mut());
                code.push(IStmt::Assign(Place::Var(ra), pa));
                code.push(IStmt::Assign(Place::Var(rb), pb));
                code
            })
            .collect();
        prog.vars.extend(j.temps.into_inner());
        UserJacForms { prog, a, ra, rb, choices }
    })
}

struct J<'a> {
    dvar: &'a [Option<(VarId, VarId)>],
    dz: (VarId, VarId),
    dpix: VarId,
    /// `#pixelz`'s pair, where the derivative follows it (a solid's
    /// position tangent's third axis); constant otherwise.
    pixel_z: Option<(VarId, VarId)>,
    /// The first temporary's variable id.
    base: usize,
    temps: RefCell<Vec<Var>>,
    /// Statements an assignment's derivative needs before it: temporaries
    /// for values read more than once, a user function's choice.
    prelude: RefCell<Vec<IStmt>>,
}

fn var(v: VarId) -> IExpr {
    cx(IExprKind::Var(v))
}

fn conj(a: IExpr) -> IExpr {
    call(Builtin::Conj, a)
}

/// Whether an expression reads a variable.
fn reads(e: &IExpr, v: VarId) -> bool {
    match &e.kind {
        IExprKind::Var(w) => *w == v,
        IExprKind::Convert(a) | IExprKind::Unary(_, a) | IExprKind::PowInt(a, _) | IExprKind::Modulus(a) | IExprKind::Call(_, a) | IExprKind::UserCall(_, a) | IExprKind::UserDeriv(_, a) | IExprKind::UserJac(_, a, _) => reads(a, v),
        IExprKind::MakeComplex(a, b) | IExprKind::Binary(_, a, b) | IExprKind::UserDiff(_, a, b) => reads(a, v) || reads(b, v),
        _ => false,
    }
}

/// `sign(x)` of a real expression, +1 at zero: a fold's slope.
fn sign(x: IExpr) -> IExpr {
    let real = |kind| IExpr { kind, ty: Ty::Float };
    let ge = IExpr { kind: IExprKind::Binary(BinOp::Ge, Box::new(x), Box::new(real(IExprKind::Float(0.0)))), ty: Ty::Bool };
    let unit = real(IExprKind::Convert(Box::new(ge)));
    let twice = real(IExprKind::Binary(BinOp::Mul, Box::new(real(IExprKind::Float(2.0))), Box::new(unit)));
    as_cx(&real(IExprKind::Binary(BinOp::Sub, Box::new(twice), Box::new(real(IExprKind::Float(1.0))))))
}

fn pair_sum(a: Pair, b: Pair) -> Pair {
    match (a, b) {
        (None, None) => None,
        (Some(x), None) | (None, Some(x)) => Some(x),
        (Some((p1, q1)), Some((p2, q2))) => Some((bin(BinOp::Add, p1, p2), bin(BinOp::Add, q1, q2))),
    }
}

fn pair_neg(a: Pair) -> Pair {
    a.map(|(p, q)| (neg(p), neg(q)))
}

/// `factor` times a pair: the chain rule through a holomorphic step.
fn scaled(factor: IExpr, a: Pair) -> Pair {
    a.map(|(p, q)| (times(factor.clone(), p), times(factor, q)))
}

impl J<'_> {
    /// A temporary holding `e`, assigned in the prelude; `e` itself when
    /// it is a variable or a constant already.
    fn bind(&self, e: IExpr) -> IExpr {
        if matches!(e.kind, IExprKind::Var(_) | IExprKind::Complex(..) | IExprKind::Float(_) | IExprKind::Predef(_)) {
            return e;
        }
        let mut temps = self.temps.borrow_mut();
        let id = self.base + temps.len();
        let name = format!("dj_{}", temps.len());
        temps.push(Var { name, ty: Ty::Complex, span: Default::default(), stored_real: false, global: false, perturb: false, dims: Vec::new(), size: Vec::new() });
        self.prelude.borrow_mut().push(IStmt::Assign(Place::Var(id), e));
        var(id)
    }

    fn bound(&self, a: Pair) -> Pair {
        a.map(|(p, q)| (self.bind(p), self.bind(q)))
    }

    fn stmts(&self, stmts: &[IStmt]) -> Option<Vec<IStmt>> {
        let mut out = Vec::new();
        for s in stmts {
            match s {
                IStmt::Scope(..) => return None,
                IStmt::Host(..) => return None,
                IStmt::Break | IStmt::Continue | IStmt::Return => return None,
                // No derivative through a solid's call of a variation.
                IStmt::Map { .. } => return None,
                IStmt::Assign(place, e) => {
                    let target = match place {
                        Place::Z => Some(self.dz),
                        Place::Var(v) => self.dvar[*v],
                        _ => None,
                    };
                    if let Some((pv, qv)) = target {
                        // Both read the values from before this
                        // assignment, the companions included: where Q's
                        // reads P's companion (a conjugate swaps them), P
                        // waits in a temporary.
                        let d = self.d(e).ok()?;
                        out.append(&mut self.prelude.borrow_mut());
                        let (p, q) = d.unwrap_or_else(|| (konst(0.0, 0.0), konst(0.0, 0.0)));
                        if reads(&q, pv) {
                            let p = self.bind(p);
                            out.append(&mut self.prelude.borrow_mut());
                            out.push(IStmt::Assign(Place::Var(qv), q));
                            out.push(IStmt::Assign(Place::Var(pv), p));
                        } else {
                            out.push(IStmt::Assign(Place::Var(pv), p));
                            out.push(IStmt::Assign(Place::Var(qv), q));
                        }
                    }
                    out.push(s.clone());
                }
                IStmt::SetElem { .. } => out.push(s.clone()),
                IStmt::If { arms, otherwise } => {
                    let mut a = Vec::new();
                    for (c, b) in arms {
                        a.push((c.clone(), self.stmts(b)?));
                    }
                    out.push(IStmt::If { arms: a, otherwise: self.stmts(otherwise)? });
                }
                IStmt::While { cond, body } => out.push(IStmt::While { cond: cond.clone(), body: self.stmts(body)? }),
                IStmt::Repeat { body, cond } => out.push(IStmt::Repeat { body: self.stmts(body)?, cond: cond.clone() }),
            }
        }
        Some(out)
    }

    /// The real part's pair of a value with pair `(P, Q)`:
    /// `re(a) = (a + conj(a)) / 2`.
    fn re_pair(p: &IExpr, q: &IExpr) -> (IExpr, IExpr) {
        let half = |x| times(konst(0.5, 0.0), x);
        (half(bin(BinOp::Add, p.clone(), conj(q.clone()))), half(bin(BinOp::Add, q.clone(), conj(p.clone()))))
    }

    /// The imaginary part's: `im(a) = (a - conj(a)) / 2i`.
    fn im_pair(p: &IExpr, q: &IExpr) -> (IExpr, IExpr) {
        let by = |x| times(konst(0.0, -0.5), x);
        (by(bin(BinOp::Sub, p.clone(), conj(q.clone()))), by(bin(BinOp::Sub, q.clone(), conj(p.clone()))))
    }

    /// A function's pair at `a` (complex, lifted) from `a`'s: the
    /// holomorphic ones by their factor, the rest by their own rules.
    /// `None` inside: zero.
    fn call_pair(&self, fun: Builtin, a: IExpr, da: (IExpr, IExpr)) -> Pair {
        use Builtin::*;
        let one = konst(1.0, 0.0);
        let sq = |x: IExpr| call(Sqr, x);
        let factor = match fun {
            Sqr => times(konst(2.0, 0.0), a),
            Ident | F32 => return Some(da),
            Zero | Round | Trunc | Ceil | Floor | RoundEven | Log2 | IsInf | IsNan => return None,
            // An angle brought into one turn: itself less whole turns,
            // slope 1, as `fract`'s (a field's; the standard map's).
            Reduce => return Some(da),
            SampleR | SampleG | SampleB | SampleA | LoadR | LoadG | LoadB | LoadA | Cell | PaletteR | PaletteG | PaletteB | NbrX | NbrY | NbrZ | NbrW | SimRand | InitAt | Pcg | HostInt | Tap | Disc | Hash2 => return None,
            CountOnes | LeadingZeros | TrailingZeros | ReverseBits | FloatBits | BitsFloat => return None,
            Fract => return Some(da),
            Sqrt => bin(BinOp::Div, konst(0.5, 0.0), call(Sqrt, a)),
            Log => bin(BinOp::Div, one, a),
            Exp | Expm1 => call(Exp, a),
            Sin => call(Cos, a),
            Cos => neg(call(Sin, a)),
            Tan => bin(BinOp::Div, one, sq(call(Cos, a))),
            Cotan => neg(bin(BinOp::Div, one, sq(call(Sin, a)))),
            Sinh => call(Cosh, a),
            Cosh => call(Sinh, a),
            Tanh => bin(BinOp::Div, one, sq(call(Cosh, a))),
            Cotanh => neg(bin(BinOp::Div, one, sq(call(Sinh, a)))),
            Recip => neg(bin(BinOp::Div, one, sq(a))),
            Asin => bin(BinOp::Div, one.clone(), call(Sqrt, bin(BinOp::Sub, one, sq(a)))),
            Acos => neg(bin(BinOp::Div, one.clone(), call(Sqrt, bin(BinOp::Sub, one, sq(a))))),
            Atan => bin(BinOp::Div, one.clone(), bin(BinOp::Add, one, sq(a))),
            Asinh => bin(BinOp::Div, one.clone(), call(Sqrt, bin(BinOp::Add, sq(a), one))),
            Acosh => bin(BinOp::Div, one.clone(), bin(BinOp::Mul, call(Sqrt, bin(BinOp::Sub, a.clone(), one.clone())), call(Sqrt, bin(BinOp::Add, a, one)))),
            Atanh => bin(BinOp::Div, one.clone(), bin(BinOp::Sub, one, sq(a))),
            Log1p => bin(BinOp::Div, one.clone(), bin(BinOp::Add, one, a)),
            // The folds and the parts, by their real-linear rules.
            Conj => return Some((conj(da.1), conj(da.0))),
            // flip(a) = i conj(a).
            Flip => {
                let i = konst(0.0, 1.0);
                return Some((times(i.clone(), conj(da.1)), times(i, conj(da.0))));
            }
            Real => return Some(Self::re_pair(&da.0, &da.1)),
            Imag => return Some(Self::im_pair(&da.0, &da.1)),
            // |re| + i |im|: each part's pair by its sign.
            Abs => {
                let (pr, qr) = Self::re_pair(&da.0, &da.1);
                let (pi, qi) = Self::im_pair(&da.0, &da.1);
                let sx = self.bind(sign(IExpr { kind: IExprKind::Call(Real, Box::new(a.clone())), ty: Ty::Float }));
                let sy = self.bind(times(konst(0.0, 1.0), sign(IExpr { kind: IExprKind::Call(Imag, Box::new(a)), ty: Ty::Float })));
                return Some((bin(BinOp::Add, times(sx.clone(), pr), times(sy.clone(), pi)), bin(BinOp::Add, times(sx, qr), times(sy, qi))));
            }
            // |a| = sqrt(a conj(a)): its pair over 2|a| (a zero modulus,
            // a kink, takes the zero slope).
            Cabs => {
                let ca = self.bind(conj(a.clone()));
                let den = bin(BinOp::Add, times(konst(2.0, 0.0), as_cx(&IExpr { kind: IExprKind::Call(Cabs, Box::new(a.clone())), ty: Ty::Float })), konst(1e-30, 0.0));
                let den = self.bind(den);
                let p = bin(BinOp::Add, times(ca.clone(), da.0.clone()), times(a.clone(), conj(da.1.clone())));
                let q = bin(BinOp::Add, times(ca, da.1), times(a, conj(da.0)));
                return Some((bin(BinOp::Div, p, den.clone()), bin(BinOp::Div, q, den)));
            }
            // arg a = im(log a): the imaginary part of da / a.
            Atan2 => {
                let den = self.bind(bin(BinOp::Add, a, konst(1e-30, 0.0)));
                let w = (bin(BinOp::Div, da.0, den.clone()), bin(BinOp::Div, da.1, den));
                let (p, q) = (self.bind(w.0), self.bind(w.1));
                return Some(Self::im_pair(&p, &q));
            }
            // cosxx = conj(cos a).
            Cosxx => {
                let s = self.bind(neg(call(Sin, a)));
                return Some((conj(times(s.clone(), da.1)), conj(times(s, da.0))));
            }
        };
        let f = self.bind(factor);
        Some((times(f.clone(), da.0), times(f, da.1)))
    }

    /// The pair of an expression: `Ok(None)` when it is zero, `Err` when
    /// it does not exist.
    fn d(&self, e: &IExpr) -> Result<Pair, ()> {
        use Builtin::*;
        if matches!(e.ty, Ty::Bool | Ty::Int | Ty::UInt) {
            return Ok(None);
        }
        Ok(match &e.kind {
            // A grid's cell at a computed row is a parameter: constant
            // wherever its row is.
            IExprKind::Host(crate::lang::builtins::Host::GridParam, _) => None,
            // A solid's derivative read as a value: constant here (no
            // derivative of a derivative is carried).
            IExprKind::Host(h, _) if h.tangent() => None,
            IExprKind::Host(..) => return Err(()),
            IExprKind::Complex(..) | IExprKind::Float(_) | IExprKind::Int(_) | IExprKind::Bool(_) | IExprKind::Param(_) | IExprKind::FuncChoice(_) | IExprKind::UserDeriv(..) | IExprKind::UserJac(..) => None,
            // The perturbation equations', which are not differentiated.
            IExprKind::UserDiff(..) => return Err(()),
            IExprKind::Predef(Predef::Pixel) => Some((var(self.dpix), konst(0.0, 0.0))),
            IExprKind::Predef(Predef::Z) => Some((var(self.dz.0), var(self.dz.1))),
            IExprKind::Predef(Predef::PixelZ) => self.pixel_z.map(|(p, q)| (var(p), var(q))),
            IExprKind::Predef(_) => None,
            IExprKind::Var(v) => self.dvar[*v].map(|(p, q)| (var(p), var(q))),
            // Constant in the pixel (`with_jacobian` refuses an array that
            // is not).
            IExprKind::Elem(..) => None,
            IExprKind::Convert(a) => self.d(a)?,
            // |a|^2 = a conj(a): (conj(a) P + a conj(Q), conj(a) Q + a conj(P)).
            IExprKind::Modulus(a) => {
                let Some((pa, qa)) = self.bound(self.d(a)?) else { return Ok(None) };
                let a = as_cx(a);
                let ca = conj(a.clone());
                Some((
                    bin(BinOp::Add, times(ca.clone(), pa.clone()), times(a.clone(), conj(qa.clone()))),
                    bin(BinOp::Add, times(ca, qa), times(a, conj(pa))),
                ))
            }
            IExprKind::MakeComplex(a, b) => {
                let i = konst(0.0, 1.0);
                pair_sum(self.d(a)?, scaled(i, self.d(b)?))
            }
            IExprKind::Unary(UnOp::Neg, a) => pair_neg(self.d(a)?),
            IExprKind::Unary(UnOp::Not, _) => None,
            IExprKind::Binary(op, a, b) => {
                let (da, db) = (self.d(a)?, self.d(b)?);
                let (ca, cb) = (as_cx(a), as_cx(b));
                match op {
                    BinOp::Add => pair_sum(da, db),
                    BinOp::Sub => pair_sum(da, pair_neg(db)),
                    BinOp::Mul => pair_sum(scaled(cb, da), scaled(ca, db)),
                    // (da b - a db) / b^2
                    BinOp::Div => {
                        let first = scaled(bin(BinOp::Div, konst(1.0, 0.0), cb.clone()), da);
                        let second = db.map(|y| {
                            let k = bin(BinOp::Div, ca, call(Sqr, cb));
                            (neg(times(k.clone(), y.0)), neg(times(k, y.1)))
                        });
                        pair_sum(first, second)
                    }
                    // a^b = exp(b log a): b a^(b-1) da + a^b log(a) db.
                    BinOp::Pow => {
                        let fa = bin(BinOp::Mul, cb.clone(), bin(BinOp::Pow, ca.clone(), bin(BinOp::Sub, cb.clone(), konst(1.0, 0.0))));
                        let fb = bin(BinOp::Mul, bin(BinOp::Pow, ca.clone(), cb), call(Log, ca));
                        pair_sum(scaled(fa, da), scaled(fb, db))
                    }
                    _ => None,
                }
            }
            IExprKind::PowInt(a, n) => match (self.d(a)?, *n) {
                (None, _) | (_, 0) => None,
                (Some(x), 1) => Some(x),
                (Some(x), 2) => scaled(times(konst(2.0, 0.0), as_cx(a)), Some(x)),
                (Some(x), n) => scaled(bin(BinOp::Mul, konst(n as f64, 0.0), cx(IExprKind::PowInt(Box::new(as_cx(a)), n - 1))), Some(x)),
            },
            IExprKind::Call(fun, a) => {
                let Some(da) = self.d(a)? else {
                    return Ok(None);
                };
                // Rules reading a pair more than once read it bound.
                let da = if matches!(fun, Abs | Cabs | Real | Imag | Atan2) { self.bound(Some(da)).unwrap() } else { da };
                self.call_pair(*fun, as_cx(a), da)
            }
            // The user's choice decides, at run time: its derivative is
            // `A d + B conj(d)` (B zero for a holomorphic choice), each
            // choice's A and B by its own rule in one helper
            // (`user_jac_forms`), so the pair is A (P, Q) + B conj(Q, P).
            // An arm per choice here made a formula of a thousand user
            // calls a derivative of tens of megabytes.
            IExprKind::UserCall(id, a) => {
                let Some(da) = self.bound(self.d(a)?) else {
                    return Ok(None);
                };
                let arg = self.bind(as_cx(a));
                let jac = |b: bool| self.bind(cx(IExprKind::UserJac(*id, Box::new(arg.clone()), b)));
                let (ja, jb) = (jac(false), jac(true));
                let p = bin(BinOp::Add, times(ja.clone(), da.0.clone()), times(jb.clone(), conj(da.1.clone())));
                let q = bin(BinOp::Add, times(ja, da.1), times(jb, conj(da.0)));
                Some((p, q))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::builtins::C64;
    use super::super::check::check;
    use super::super::interp::{run, Env, ParamValues};
    use super::super::parser::parse_file;
    use super::super::{Dialect, EntryKind};
    use super::*;

    fn program(src: &str, dialect: Dialect) -> Program {
        let (file, d) = parse_file(src);
        assert!(d.is_empty(), "{d:?}");
        let (p, d) = check(&file.entries[0], EntryKind::Formula, dialect);
        assert!(!super::super::has_errors(&d), "{:?}", d.iter().map(|x| x.render(src)).collect::<Vec<_>>());
        p.unwrap()
    }

    /// The derived program's `dz` after `n` iterations at `at` against
    /// central differences of the plain program's `z`, along both axes
    /// (agreeing along both is the Cauchy-Riemann test: a complex
    /// derivative, not a real gradient).
    fn matches_differences(p: &Program, at: C64, n: u32) {
        let d = with_derivative(p).expect("differentiable");
        let plain = ParamValues::defaults(p);
        let r = run(&d, &ParamValues::defaults(&d), None, &Env::at(at, n));
        assert_eq!(r.z, run(p, &plain, None, &Env::at(at, n)).z, "the derivative changes nothing else");
        let z = |c: C64| run(p, &plain, None, &Env::at(c, n)).z;
        let h = 1e-6;
        for step in [C64::real(h), C64::new(0.0, h)] {
            let fd = z(at.add(step)).sub(z(at.sub(step))).div(step.scale(2.0));
            let err = r.dz.sub(fd).abs() / fd.abs().max(1.0);
            assert!(err < 1e-6, "{}: dz {:?}, differences {fd:?} along {step:?}", p.name, r.dz);
        }
    }

    #[test]
    fn mandelbrot_and_julia_style_derivatives() {
        let m = program("M {\ninit:\n z = 0\n c = #pixel\nloop:\n z = sqr(z) + c\nbailout:\n true\n}", Dialect::UltraFractal);
        matches_differences(&m, C64::new(-0.4, 0.3), 8);
        // Julia style: dz starts at 1 (z0 is the pixel) and the constant
        // adds nothing.
        let j = program("J {\ninit:\n z = #pixel\nloop:\n z = z^2 + (0.3, 0.5)\nbailout:\n true\n}", Dialect::UltraFractal);
        matches_differences(&j, C64::new(0.1, 0.2), 6);
        let r = run(&with_derivative(&j).unwrap(), &ParamValues::defaults(&j), None, &Env::at(C64::new(0.1, 0.2), 0));
        assert_eq!(r.dz, C64::ONE);
        // A `global:` value is the image's: constant in the pixel, and
        // no derivative variable of its own.
        let g = program(
            "G {\nglobal:\n c = (0.15, 0.25) * 2\ninit:\n z = #pixel\nloop:\n z = z^2 + c\nbailout:\n true\n}",
            Dialect::UltraFractal,
        );
        matches_differences(&g, C64::new(0.1, 0.2), 6);
        assert!(!with_derivative(&g).unwrap().vars.iter().any(|v| v.name == "d_c"));
    }

    /// Every rule at once: products, quotients, both kinds of power,
    /// functions, a user function, a branch and a loop.
    #[test]
    fn a_program_using_every_rule() {
        let p = program(
            "E {\ninit:\n z = #pixel\n w = 0.5 * z\nloop:\n w = sin(w) / (z + 3) + exp(z) * 0.1\n\
             z = z^3 * 0.2 + w - sqrt(z + 2) + log(z + 4) + cosh(z) * 0.1 + atan(z) * 0.1 + (z + 3)^(0.5, 0.1)\n\
             z = z + 2^z * 0.05 + @fn(z) * 0.1 + recip(z + 5) - z / (z^2 + 7)\n\
             if |z| > 100\n  z = z * 0.5\n endif\n\
             int k = 0\n while k < 2\n  z = z - 0.01 * tanh(z)\n  k = k + 1\n endwhile\nbailout:\n true\n\
             default:\n func fn\n  default = sin()\n endfunc\n}",
            Dialect::UltraFractal,
        );
        matches_differences(&p, C64::new(0.21, -0.33), 2);
    }

    /// Fractint's per-pixel copies of a written parameter and of `pixel`
    /// differentiate as the values they copy.
    #[test]
    fn fractint_copies_differentiate() {
        let p = program("F { c = pixel, p1 = p1 + c * 0.5, z = pixel : z = sqr(z) + p1 }", Dialect::Fractint);
        matches_differences(&p, C64::new(-0.2, 0.45), 5);
    }

    /// The folds have no complex derivative, but they have a Jacobian
    /// (phase 4, step 9d): what a colouring reads from it, `dz`, gives
    /// the escape potential's gradient, `conj(dz) z/|z|` equal to the
    /// central differences of `|z_n|` along both axes -- through abs,
    /// real, imag, conj, flip, cabs, |x|, a real variable, an argument
    /// and a user function set to a fold.
    #[test]
    fn folds_in_the_iterate_have_a_jacobian() {
        let gradient_matches = |p: &Program, at: C64, n: u32| {
            assert!(complex_derivative(p).is_none(), "{}: has a complex derivative", p.name);
            let d = with_derivative(p).expect("a Jacobian");
            assert!(d.dzq_var.is_some(), "{}", p.name);
            let plain = ParamValues::defaults(p);
            let r = run(&d, &ParamValues::defaults(&d), None, &Env::at(at, n));
            assert_eq!(r.z, run(p, &plain, None, &Env::at(at, n)).z, "the derivative changes nothing else");
            let m = |c: C64| run(p, &plain, None, &Env::at(c, n)).z.abs();
            let h = 1e-7;
            let g = C64::new((m(at.add(C64::real(h))) - m(at.sub(C64::real(h)))) / (2.0 * h), (m(at.add(C64::new(0.0, h))) - m(at.sub(C64::new(0.0, h)))) / (2.0 * h));
            let ours = r.dz.conj().mul(r.z.scale(1.0 / r.z.abs()));
            let err = ours.sub(g).abs() / g.abs().max(1.0);
            assert!(err < 1e-5, "{}: the gradient {ours:?} against the differences' {g:?}", p.name);
        };
        for (src, at, n) in [
            ("B {\ninit:\n z = 0\nloop:\n z = sqr(abs(z)) + #pixel\nbailout:\n true\n}", C64::new(-0.55, -0.42), 6),
            ("R {\ninit:\n z = 0\nloop:\n z = sqr(z) + real(#pixel) + (0, 0.3)\nbailout:\n true\n}", C64::new(-0.4, 0.2), 6),
            ("T {\ninit:\n z = 0\nloop:\n z = sqr(conj(z)) + #pixel\nbailout:\n true\n}", C64::new(-0.3, 0.4), 6),
            ("F {\ninit:\n z = #pixel\nloop:\n z = flip(z) * z * 0.7 + #pixel\nbailout:\n true\n}", C64::new(0.2, -0.35), 5),
            ("I {\ninit:\n z = 0\nloop:\n z = sqr(z) + #pixel + (0, 0.2) * imag(z) * cabs(z)\nbailout:\n true\n}", C64::new(-0.6, 0.3), 6),
            // A real variable that follows the pixel.
            ("V {\ninit:\n z = 0\nloop:\n float r = |z|\n z = sqr(z) + #pixel * (1 + 0.1 * r)\nbailout:\n true\n}", C64::new(-0.4, 0.5), 6),
            ("A {\ninit:\n z = #pixel\nloop:\n z = z * z * 0.9 + #pixel * (1 + 0.05 * atan2(z))\nbailout:\n true\n}", C64::new(0.3, 0.4), 4),
            ("U {\ninit:\n z = 0\nloop:\n z = sqr(@fn1(z)) + #pixel\nbailout:\n true\ndefault:\n func fn1\n  default = abs()\n endfunc\n}", C64::new(-0.55, -0.42), 6),
        ] {
            gradient_matches(&program(src, Dialect::UltraFractal), at, n);
        }
        // A fold the iterate does not depend on costs nothing: only the
        // bailout reads it.
        let p = program(
            "U {\ninit:\n z = 0\nloop:\n zold = abs(z)\n z = sqr(z) + #pixel\nbailout:\n |z - zold| < 100\n}",
            Dialect::UltraFractal,
        );
        let d = with_derivative(&p).expect("the fold is beside the iterate");
        assert!(!d.vars.iter().any(|v| v.name == "d_zold"));
        matches_differences(&p, C64::new(-0.6, 0.2), 4);
    }

    /// Each user-function choice's derivative, `A d + B conj(d)`
    /// (`user_jac_forms`), against central differences of the function
    /// itself along 1 and i.
    #[test]
    fn every_user_choice_has_its_jacobian() {
        let a = C64::new(0.37, 0.29);
        let h = 1e-6;
        for (k, f) in USER_FUNCTIONS.iter().enumerate() {
            let (ja, jb) = (super::super::interp::user_jac(k, a, false), super::super::interp::user_jac(k, a, true));
            for d in [C64::real(1.0), C64::new(0.0, 1.0)] {
                let fd = f.eval_c(a.add(d.scale(h))).sub(f.eval_c(a.sub(d.scale(h)))).scale(0.5 / h);
                let ours = ja.mul(d).add(jb.mul(d.conj()));
                assert!(ours.sub(fd).abs() < 1e-5 * fd.abs().max(1.0), "{}: {ours:?} against {fd:?} along {d:?}", f.name());
            }
        }
    }

    /// A formula of parameter branches full of user calls, as UF's
    /// largest are (`as.ufm`'s DaddyBrot: a derivative of 16.7 MB of WGSL
    /// for 435 KB of formula, which validating took minutes over): a user
    /// call costs its derivative what a built-in call does, not an arm
    /// per choice; and past [`MAX_DERIVATIVE_VARIABLES`] the formula goes
    /// without.
    #[test]
    fn a_user_call_costs_the_derivative_what_a_builtin_does() {
        let chained = |blocks: usize, f: [&str; 3]| {
            let mut s = String::from("C {\ninit:\n z = #pixel\n x = z\nloop:\n");
            for _ in 0..blocks {
                s.push_str(&format!(" if @mode == 0\n  x = {}(z^@a) + {}(z^@b)\n", f[0], f[1]));
                for (m, op) in ["-", "*", "/"].iter().enumerate() {
                    s.push_str(&format!(" elseif @mode == {}\n  x = {}(z^@a) {op} {}(z^@b)\n", m + 1, f[0], f[1]));
                }
                s.push_str(&format!(" endif\n z = {}(x) * 0.5 + #pixel\n", f[2]));
            }
            s.push_str(
                "bailout:\n |z| < 4\ndefault:\n int param mode\n  default = 0\n endparam\n complex param a\n  default = (2, 0)\n endparam\n complex param b\n  default = (3, 0)\n endparam\n}",
            );
            program(&s, Dialect::UltraFractal)
        };
        let size = |p: &Program| super::super::wgsl::formula_with_derivative(p).expect("a derivative").len();
        // Against folds, which take the Jacobian as any user call does.
        let (user, builtin) = (size(&chained(10, ["fn1", "@fn2", "fn3"])), size(&chained(10, ["abs", "flip", "abs"])));
        // 1.5 times now (a user call binds its A and B); an arm per choice
        // for each call made it several times the size.
        assert!((user as f64) < 2.0 * builtin as f64, "with user calls {user} B, with folds {builtin} B");
        assert!(with_derivative(&chained(200, ["fn1", "@fn2", "fn3"])).is_none(), "past the cap");
    }
}
