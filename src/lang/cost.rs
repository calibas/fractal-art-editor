//! **What one pass of a formula costs**, estimated from its program
//! (docs/projects/resumable-orbits.md, §3.1): the weight that decides
//! whether an escape-time render resumes its orbits across dispatches,
//! and how thin the direct path's bands are.
//!
//! A count of the loop's operations, a complex multiply or a function
//! heavier than an add; a loop inside the step multiplied by its trip
//! count, a loop bounded by a parameter by that parameter's maximum, one
//! it cannot bound by [`UNKNOWN_TRIPS`]. Scaled so the Mandelbrot's step
//! is about 1. It errs high on purpose: an over-estimate costs a
//! resumable render where a direct one would have done (a little
//! overhead), an under-estimate a dispatch that can outrun the driver's
//! watchdog.

use super::ast::BinOp;
use super::builtins::Builtin;
use super::ir::*;

/// The trips of a loop whose bound is not found.
pub const UNKNOWN_TRIPS: f64 = 32.0;

/// No loop is counted past this many trips (a bound of `ctx.maxiter`,
/// say, which is not a loop's cost in practice).
const MAX_TRIPS: f64 = 4096.0;

/// The Mandelbrot's step in raw units (`z * z + c`, and its `|z|^2`
/// test): what a weight of 1 is.
const MANDELBROT_UNITS: f64 = 10.0;

/// The estimated cost of one pass of `p`'s loop and its bailout test,
/// in Mandelbrot steps.
pub fn step_weight(p: &Program) -> f64 {
    let c = Cost { p };
    let raw = c.stmts(&p.loop_body) + p.bailout.as_ref().map_or(0.0, |b| c.expr(b));
    (raw / MANDELBROT_UNITS).max(0.1)
}

/// The estimated cost of what `p` does once a pixel, before its loop, in
/// Mandelbrot steps. A formula may do all its work there (a decision map:
/// a small network and 200 training points in `start`, one pass of
/// nothing), and counted by its step alone it looked free.
pub fn start_weight(p: &Program) -> f64 {
    Cost { p }.stmts(&p.init) / MANDELBROT_UNITS
}

struct Cost<'a> {
    p: &'a Program,
}

impl Cost<'_> {
    fn stmts(&self, stmts: &[IStmt]) -> f64 {
        stmts.iter().map(|s| self.stmt(s)).sum()
    }

    fn stmt(&self, s: &IStmt) -> f64 {
        match s {
            IStmt::Assign(_, e) => 1.0 + self.expr(e),
            IStmt::SetElem { index, value, .. } => 3.0 + self.expr(index) + self.expr(value),
            IStmt::If { arms, otherwise } => {
                // Every test may run; the dearest arm is what a pixel
                // can cost.
                let tests: f64 = arms.iter().map(|(c, _)| self.expr(c)).sum();
                let dearest = arms.iter().map(|(_, b)| self.stmts(b)).chain(std::iter::once(self.stmts(otherwise))).fold(0.0, f64::max);
                tests + dearest
            }
            IStmt::While { cond, body } => self.trips(cond) * (self.expr(cond) + self.stmts(body)),
            IStmt::Repeat { body, cond } => UNKNOWN_TRIPS * (self.expr(cond) + self.stmts(body)),
            IStmt::Map { input, .. } => 50.0 + input.iter().map(|e| self.expr(e)).sum::<f64>(),
            IStmt::Host(_, args) => 4.0 + args.iter().map(|e| self.expr(e)).sum::<f64>(),
            IStmt::Scope(body) => self.stmts(body),
            IStmt::Break | IStmt::Continue | IStmt::Return => 0.0,
        }
    }

    fn expr(&self, e: &IExpr) -> f64 {
        let cx = e.ty == Ty::Complex;
        match &e.kind {
            IExprKind::Bool(_) | IExprKind::Int(_) | IExprKind::Float(_) | IExprKind::Complex(..) | IExprKind::Var(_) | IExprKind::Param(_) | IExprKind::Predef(_) | IExprKind::FuncChoice(_) => 0.0,
            // A run-time index into an array: the compiler keeps such an
            // array in memory, not registers.
            IExprKind::Elem(_, i) => 3.0 + self.expr(i),
            IExprKind::Convert(a) | IExprKind::Unary(_, a) => 1.0 + self.expr(a),
            IExprKind::MakeComplex(a, b) => self.expr(a) + self.expr(b),
            IExprKind::Binary(op, a, b) => {
                let operands = self.expr(a) + self.expr(b);
                let wide = a.ty == Ty::Complex || b.ty == Ty::Complex;
                operands
                    + match op {
                        BinOp::Add | BinOp::Sub => {
                            if wide {
                                2.0
                            } else {
                                1.0
                            }
                        }
                        BinOp::Mul => {
                            if wide {
                                4.0
                            } else {
                                1.0
                            }
                        }
                        BinOp::Div => {
                            if wide {
                                8.0
                            } else {
                                2.0
                            }
                        }
                        BinOp::Pow => {
                            if wide {
                                20.0
                            } else {
                                10.0
                            }
                        }
                        BinOp::Mod => 2.0,
                        _ => 1.0,
                    }
            }
            IExprKind::PowInt(a, n) => self.expr(a) + if cx { 4.0 } else { 1.0 } * (n.unsigned_abs().max(2) - 1).min(16) as f64,
            IExprKind::Modulus(a) => 3.0 + self.expr(a),
            IExprKind::Call(f, a) => self.expr(a) + call_cost(*f) * if cx || a.ty == Ty::Complex { 2.0 } else { 1.0 },
            IExprKind::UserCall(_, a) | IExprKind::UserDeriv(_, a) | IExprKind::UserJac(_, a, _) => 16.0 + self.expr(a),
            IExprKind::UserDiff(_, a, b) => 16.0 + self.expr(a) + self.expr(b),
            IExprKind::Host(_, args) => 4.0 + args.iter().map(|x| self.expr(x)).sum::<f64>(),
        }
    }

    /// A `while` loop's trips: `i < bound` (or `bound > i`) from zero, the
    /// bound's largest value; [`UNKNOWN_TRIPS`] where it is not found.
    fn trips(&self, cond: &IExpr) -> f64 {
        let bound = match &cond.kind {
            IExprKind::Binary(BinOp::Lt | BinOp::Le, _, b) => self.upper(b, 4),
            IExprKind::Binary(BinOp::Gt | BinOp::Ge, a, _) => self.upper(a, 4),
            _ => None,
        };
        bound.map_or(UNKNOWN_TRIPS, |b| b.clamp(1.0, MAX_TRIPS))
    }

    /// An expression's largest value, where it can be bounded: a
    /// literal, a parameter's maximum, a variable's largest assignment, a
    /// sum or a product of those.
    fn upper(&self, e: &IExpr, depth: u32) -> Option<f64> {
        if depth == 0 {
            return None;
        }
        match &e.kind {
            IExprKind::Int(i) => Some(*i as f64),
            IExprKind::Float(f) => Some(*f),
            IExprKind::Param(id) => self.p.params.get(*id).and_then(|q| q.max),
            IExprKind::Convert(a) => self.upper(a, depth),
            IExprKind::Binary(BinOp::Add, a, b) => Some(self.upper(a, depth - 1)? + self.upper(b, depth - 1)?),
            IExprKind::Binary(BinOp::Mul, a, b) => Some(self.upper(a, depth - 1)? * self.upper(b, depth - 1)?),
            IExprKind::Binary(BinOp::Sub, a, _) => self.upper(a, depth - 1),
            IExprKind::Var(v) => {
                let mut assigned = Vec::new();
                collect_assignments(&self.p.init, *v, &mut assigned);
                collect_assignments(&self.p.loop_body, *v, &mut assigned);
                collect_assignments(&self.p.global_body, *v, &mut assigned);
                if assigned.is_empty() {
                    return None;
                }
                let mut best: f64 = f64::MIN;
                for a in assigned {
                    best = best.max(self.upper(a, depth - 1)?);
                }
                Some(best)
            }
            _ => None,
        }
    }
}

/// Every expression assigned to `v` in `stmts`, nested ones included.
pub(super) fn collect_assignments<'a>(stmts: &'a [IStmt], v: VarId, out: &mut Vec<&'a IExpr>) {
    for s in stmts {
        match s {
            IStmt::Assign(Place::Var(w), e) if *w == v => out.push(e),
            IStmt::If { arms, otherwise } => {
                for (_, b) in arms {
                    collect_assignments(b, v, out);
                }
                collect_assignments(otherwise, v, out);
            }
            IStmt::While { body, .. } | IStmt::Repeat { body, .. } | IStmt::Scope(body) => collect_assignments(body, v, out),
            _ => {}
        }
    }
}

/// A built-in's cost on a real operand (doubled on a complex one).
fn call_cost(f: Builtin) -> f64 {
    use Builtin::*;
    match f {
        Sqr | Abs | Real | Imag | Conj | Flip | Ident | F32 | Zero | Round | Trunc | Ceil | Floor | RoundEven | Fract | IsInf | IsNan => 1.0,
        Cabs | Sqrt | Recip => 4.0,
        _ => 8.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weight(src: &str) -> f64 {
        step_weight(&super::super::rhai::program(src).unwrap_or_else(|d| panic!("{d:?}")))
    }

    /// The Mandelbrot is about 1, the scale's unit.
    #[test]
    fn the_mandelbrot_weighs_one() {
        let w = weight(include_str!("../../assets/formulas/mandelbrot.rhai"));
        assert!((0.5..=2.0).contains(&w), "{w}");
    }

    /// What `start` does is counted apart from the step.
    #[test]
    fn the_start_weighs_its_own_work() {
        let src = "fn start(pixel, p) { let z = pixel; for k in 0..500 { z = z * z + pixel; } #{ z: z } }\nfn step(s, p) { s }\nfn escaped(s, p) { false }\n";
        let p = super::super::rhai::program(src).unwrap_or_else(|d| panic!("{d:?}"));
        assert!(step_weight(&p) < 1.0, "{}", step_weight(&p));
        assert!((250.0..=1000.0).contains(&start_weight(&p)), "{}", start_weight(&p));
    }

    /// A loop inside the step counts by its trips: a literal bound, a
    /// parameter's maximum, a bound it cannot find counted high.
    #[test]
    fn loops_count_by_their_bounds() {
        let base = weight("fn start(pixel, p) { #{ z: pixel, c: pixel } }\nfn step(s, p) { s.z = s.z * s.z + s.c; s }\nfn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n");
        let ten = weight("fn start(pixel, p) { #{ z: pixel, c: pixel } }\nfn step(s, p) { for k in 0..10 { s.z = s.z * s.z + s.c; } s }\nfn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n");
        let param = weight("const PARAMS = #{ n: #{ value: 4, min: 1, max: 100 } };\nfn start(pixel, p) { #{ z: pixel, c: pixel } }\nfn step(s, p) { for k in 0..p.n { s.z = s.z * s.z + s.c; } s }\nfn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n");
        assert!(ten > 5.0 * base && ten < 20.0 * base, "ten trips {ten} against one {base}");
        assert!(param > 5.0 * ten, "a parameter's maximum, 100: {param} against ten trips {ten}");
    }
}

