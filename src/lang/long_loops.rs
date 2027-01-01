//! **Loops written to run past the cap** ([`LOOP_CAP`]): a warning.
//!
//! A loop stops after `LOOP_CAP` turns, so that no formula hangs the GPU,
//! and it stopped without a word: a sum over `for i in 0..12000` was cut
//! at 4,096 terms, a picture that looked right and was not
//! (output/FAE_ISSUES_FROM_CARPETS.md).
//!
//! Never an error: such a loop may `break` long before the cap, and a file
//! saved with one must still draw. Said only where the count is known --
//! from a constant, to a constant or to a parameter's maximum -- so a loop
//! over `ctx.maxiter`, or from a start worked out as it runs (one block of
//! a longer sum), is not guessed at.

use super::check::LOOP_CAP;
use super::cost::collect_assignments;
use super::ir::*;
use super::{ast::BinOp, wgsl, Diag, Span};

/// A loop that counts up by one to a bound (`wgsl::counted_loop`), and
/// where it is written.
pub(super) struct Counted {
    span: Span,
    counter: VarId,
    bound: IExpr,
    inclusive: bool,
}

impl Counted {
    pub(super) fn of(span: Span, cond: &IExpr, body: &[IStmt]) -> Option<Self> {
        let l = wgsl::counted_loop(cond, body)?;
        let IExprKind::Var(counter) = l.counter.kind else { return None };
        Some(Counted { span, counter, bound: l.bound.clone(), inclusive: l.inclusive })
    }
}

/// The loops of `p` known to ask for more turns than they get.
pub(super) fn warnings(p: &Program, loops: &[Counted]) -> Vec<Diag> {
    let mut out: Vec<Diag> = Vec::new();
    for l in loops {
        let Some((turns, by_parameter)) = turns(p, l) else { continue };
        // A helper's loop is lowered once for each call.
        if turns <= f64::from(LOOP_CAP) || out.iter().any(|d| d.span == l.span) {
            continue;
        }
        let asks = if by_parameter { format!("can be asked to run {turns} times, with its parameters at their largest") } else { format!("is written to run {turns} times") };
        out.push(Diag::warning(
            l.span,
            format!("this loop {asks}, but a loop stops after {LOOP_CAP}, and the rest is left out. Split it into a loop inside a loop: each counts its own turns"),
        ));
    }
    out
}

/// How many turns a loop asks for, where that is known, and whether a
/// parameter at its maximum is what asks.
fn turns(p: &Program, l: &Counted) -> Option<(f64, bool)> {
    // What the counter starts from: its assignments but the loop's own
    // steps, the largest of them if it starts more than one loop.
    let mut from: f64 = f64::MIN;
    for e in assignments(p, l.counter) {
        if steps(e, l.counter) {
            continue;
        }
        let (v, by_parameter) = largest(p, e, 6)?;
        if by_parameter {
            return None;
        }
        from = from.max(v);
    }
    if from == f64::MIN {
        return None;
    }
    let (to, by_parameter) = largest(p, &l.bound, 6)?;
    Some((to - from + if l.inclusive { 1.0 } else { 0.0 }, by_parameter))
}

fn steps(e: &IExpr, i: VarId) -> bool {
    matches!(&e.kind, IExprKind::Binary(BinOp::Add, a, b) if matches!(a.kind, IExprKind::Var(w) if w == i) && matches!(b.kind, IExprKind::Int(1)))
}

fn assignments(p: &Program, v: VarId) -> Vec<&IExpr> {
    let mut out = Vec::new();
    for s in [&p.global_body, &p.init, &p.loop_body, &p.final_body, &p.perturb_init, &p.perturb_loop, &p.creases, &p.transform] {
        collect_assignments(s, v, &mut out);
    }
    out
}

/// A whole-number expression's largest value, and whether a parameter's
/// maximum is in it; `None` where it is not known.
fn largest(p: &Program, e: &IExpr, depth: u32) -> Option<(f64, bool)> {
    if depth == 0 {
        return None;
    }
    let of = |e: &IExpr| largest(p, e, depth - 1);
    match &e.kind {
        IExprKind::Int(i) => Some((*i as f64, false)),
        IExprKind::Float(f) => Some((*f, false)),
        IExprKind::Param(i) => Some((p.params.get(*i)?.max?, true)),
        IExprKind::Convert(a) => of(a),
        IExprKind::Binary(op @ (BinOp::Add | BinOp::Sub | BinOp::Mul), a, b) => {
            let ((a, pa), (b, pb)) = (of(a)?, of(b)?);
            match op {
                BinOp::Add => Some((a + b, pa || pb)),
                // Less a parameter, it is largest at that one's minimum.
                BinOp::Sub if !pb => Some((a - b, pa)),
                BinOp::Mul if a >= 0.0 && b >= 0.0 => Some((a * b, pa || pb)),
                _ => None,
            }
        }
        IExprKind::Var(v) => match assignments(p, *v)[..] {
            [e] => of(e),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::lang::{line_col, rhai};

    /// The warnings for a step whose body is `body`, as `line: message`.
    fn said(body: &str) -> Vec<String> {
        let src = format!(
            "const PARAMS = #{{ terms: #{{ value: 100, min: 1, max: 9000 }}, few: #{{ value: 100, min: 1, max: 500 }} }};
fn sum(n) {{ let t = 0.0; for i in 0..n {{ t += 1.0; }} t }}
fn start(pixel, p) {{ #{{ z: pixel }} }}
fn step(s, p, ctx) {{
    let t = 0.0;
{body}
    s.z = s.z * s.z + t;
    s
}}"
        );
        let p = rhai::program(&src).unwrap_or_else(|d| panic!("{body}: {}", d[0].render(&src)));
        p.warnings.iter().map(|d| format!("{}: {}", line_col(&src, d.span.start).0, d.message)).collect()
    }

    #[test]
    fn a_loop_past_the_cap_is_said_where_it_is() {
        for (body, line, says) in [
            ("for i in 0..12000 { t += 1.0; }", 6, "is written to run 12000 times"),
            ("for i in 1..=4097 { t += 1.0; }", 6, "4097 times"),
            ("let n = 5 * 1000;\nfor i in 0..n { if t > 3.0 { continue; } t += 1.0; }", 7, "5000 times"),
            ("for i in 0..p.terms { t += 1.0; }", 6, "can be asked to run 9000 times"),
            ("let i = 0;\nwhile i < 5000 { t += 1.0; i += 1; }", 7, "5000 times"),
            ("t = sum(6000);", 2, "6000 times"),
        ] {
            let w = said(body);
            assert!(w.len() == 1 && w[0].starts_with(&format!("{line}: ")) && w[0].contains(says), "{body}: {w:?}");
        }
    }

    /// At the cap, in blocks, and where the count is not known: nothing.
    #[test]
    fn a_loop_within_the_cap_or_of_an_unknown_length_is_not() {
        for body in [
            "for i in 0..4096 { t += 1.0; }",
            "for i in 8000..12000 { t += 1.0; }",
            "for i in 0..p.few { t += 1.0; }",
            "for b in 0..3 { for i in 0..4000 { t += 1.0; } }",
            "for b in 0..12 { for i in b * 1000..(b + 1) * 1000 { t += 1.0; } }",
            "for i in 0..ctx.maxiter { t += 1.0; }",
            "for i in 0..min(p.terms, 4096) { t += 1.0; }",
        ] {
            assert_eq!(said(body), Vec::<String>::new(), "{body}");
        }
    }
}
