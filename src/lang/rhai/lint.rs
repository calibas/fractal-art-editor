//! **Operators whose mix reads one way and parses another**
//! (engine-work-plan.md, C3): a warning, never an error, for an expression
//! that mixes them without parentheses.
//!
//! Rhai's precedence is not C's, Rust's or WGSL's (`tokenizer.rs`'s
//! table): `^` and `|` bind at the same level, below `+`, `*` and every
//! comparison, and `&` below the comparisons too; the shifts bind ABOVE
//! `*`, `/`, `+` and `-`, where C puts them below. So `v0 + a ^ b` is
//! `(v0 + a) ^ b`, `x & 1 == 1` is `x & (1 == 1)`, `a | b ^ c` is
//! `(a | b) ^ c` and `a + b << 2` is `a + (b << 2)`: each correct Rhai,
//! and each cost a port an hour. WGSL refuses the same mixes outright, and
//! this repository's WGSL is linted for them (`shader_lint::mixed_operators`).
//!
//! The rule is WGSL's, on Rhai's own tokens (so strings, comments and
//! unary minus are Rhai's): within one expression -- what lies between
//! delimiters at one depth of brackets -- a bitwise operator beside any
//! other operator kind, or two different bitwise operators, or a shift
//! beside arithmetic. `&&` and `||` are left alone: they bind as
//! everywhere else.

use super::Positions;
use crate::lang::{Diag, Span};
use ::rhai::{Engine, Token};

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Arith,
    Shift,
    Rel,
    BitAnd,
    BitOr,
    BitXor,
}

impl Op {
    fn bitwise(self) -> bool {
        matches!(self, Op::BitAnd | Op::BitOr | Op::BitXor)
    }
}

/// One expression's operators so far: each kind once, with the token it
/// was first written as, and where the expression starts and ends.
#[derive(Default)]
struct Group {
    ops: Vec<(Op, String)>,
    start: Option<usize>,
    end: usize,
}

impl Group {
    fn add(&mut self, op: Op, text: &str) {
        if !self.ops.iter().any(|(o, _)| *o == op) {
            self.ops.push((op, text.to_string()));
        }
    }

    fn mixed(&self) -> bool {
        let has = |op: Op| self.ops.iter().any(|(o, _)| *o == op);
        let bitwise = self.ops.iter().filter(|(o, _)| o.bitwise()).count();
        (bitwise > 0 && self.ops.len() > 1) || (has(Op::Shift) && has(Op::Arith))
    }

    /// Its warning, if it is mixed; and it starts again.
    fn close(&mut self, source: &str, out: &mut Vec<Diag>) {
        if let Some(start) = self.start.filter(|_| self.mixed()) {
            let span = Span { start, end: self.end.max(start + 1).min(source.len()) };
            let names: Vec<String> = self.ops.iter().map(|(_, t)| format!("`{t}`")).collect();
            let text: String = source[span.start..span.end].split_whitespace().collect::<Vec<_>>().join(" ");
            out.push(Diag::warning(
                span,
                format!(
                    "`{text}` mixes {} without parentheses, and Rhai's precedence is not C's: `^` and `|` bind below `+` and `==`, `&` below `==`, and `<<` and `>>` above `*` and `+`. Add parentheses to say which you mean",
                    names.join(" and ")
                ),
            ));
        }
        *self = Group::default();
    }
}

/// The source's mixed expressions, as warnings. A source that does not
/// tokenize gives none: its errors are the compiler's to report.
pub fn operator_mixes(source: &str) -> Vec<Diag> {
    let pos = Positions::new(source);
    let engine = Engine::new_raw();
    let inputs = [source];
    let (tokens, _) = engine.lex(&inputs);
    let mut out = Vec::new();
    let mut stack: Vec<Group> = vec![Group::default()];
    // Whether the token before ends an operand, so a `|` here is binary
    // rather than a closure's parameter list.
    let mut after_operand = false;
    let mut in_closure_params = false;
    for (token, p) in tokens {
        if matches!(token, Token::EOF) {
            break;
        }
        let at = pos.span(p);
        let top = stack.len() - 1;
        // A closure's parameters, `|x, y|`: skipped, and the body is an
        // expression of its own.
        if in_closure_params {
            if matches!(token, Token::Pipe) {
                in_closure_params = false;
                stack[top].close(source, &mut out);
            }
            continue;
        }
        let op = match &token {
            Token::Plus | Token::Minus | Token::Multiply | Token::Divide | Token::Modulo | Token::PowerOf => Some(Op::Arith),
            Token::LeftShift | Token::RightShift => Some(Op::Shift),
            Token::EqualsTo | Token::NotEqualsTo | Token::LessThan | Token::LessThanEqualsTo | Token::GreaterThan | Token::GreaterThanEqualsTo => Some(Op::Rel),
            Token::Ampersand => Some(Op::BitAnd),
            Token::Pipe if !after_operand => {
                in_closure_params = true;
                stack[top].close(source, &mut out);
                after_operand = false;
                continue;
            }
            Token::Pipe => Some(Op::BitOr),
            Token::XOr => Some(Op::BitXor),
            _ => None,
        };
        if let Some(op) = op {
            stack[top].add(op, token.literal_syntax());
            stack[top].end = at.end;
            after_operand = false;
            continue;
        }
        match &token {
            Token::LeftParen | Token::LeftBracket => {
                if stack[top].start.is_none() {
                    stack[top].start = Some(at.start);
                }
                stack[top].end = at.end;
                stack.push(Group::default());
                after_operand = false;
            }
            Token::RightParen | Token::RightBracket => {
                stack[top].close(source, &mut out);
                if stack.len() > 1 {
                    stack.pop();
                }
                let top = stack.len() - 1;
                stack[top].end = at.end;
                after_operand = true;
            }
            // Everything an expression cannot continue through: its
            // operands' separators, assignment, a block, a map, a range,
            // the keywords that start or end one.
            Token::Comma
            | Token::SemiColon
            | Token::Colon
            | Token::LeftBrace
            | Token::RightBrace
            | Token::MapStart
            | Token::Equals
            | Token::PlusAssign
            | Token::MinusAssign
            | Token::MultiplyAssign
            | Token::DivideAssign
            | Token::ModuloAssign
            | Token::PowerOfAssign
            | Token::LeftShiftAssign
            | Token::RightShiftAssign
            | Token::AndAssign
            | Token::OrAssign
            | Token::XOrAssign
            | Token::ExclusiveRange
            | Token::InclusiveRange
            | Token::And
            | Token::Or
            | Token::DoubleQuestion
            | Token::Let
            | Token::Const
            | Token::If
            | Token::Else
            | Token::While
            | Token::Until
            | Token::Do
            | Token::Loop
            | Token::For
            | Token::In
            | Token::Return
            | Token::Throw
            | Token::Fn => {
                stack[top].close(source, &mut out);
                after_operand = matches!(token, Token::RightBrace);
            }
            // An operand, or part of one (`a.b`, `!x`, `-x`).
            _ => {
                if stack[top].start.is_none() {
                    stack[top].start = Some(at.start);
                }
                stack[top].end = at.end;
                after_operand = !matches!(token, Token::Bang | Token::UnaryMinus | Token::UnaryPlus | Token::Period);
            }
        }
    }
    for mut g in stack.into_iter().rev() {
        g.close(source, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flagged(src: &str) -> Vec<String> {
        operator_mixes(src).into_iter().map(|d| src[d.span.start..d.span.end].to_string()).collect()
    }

    /// The mixes that read one way and parse another are flagged, each
    /// once, as the expression they are in.
    #[test]
    fn the_misleading_mixes_are_flagged() {
        for (src, want) in [
            // XTEA's, which cost the port an hour.
            ("let v = v0 + a ^ b;", "v0 + a ^ b"),
            ("if x & 1 == 1 { y }", "x & 1 == 1"),
            ("let h = a | b ^ c;", "a | b ^ c"),
            ("let s = a + b << 2;", "a + b << 2"),
            ("let t = (x >> 3) * 2 + y & 0xff;", "(x >> 3) * 2 + y & 0xff"),
            // Inside a call's argument, and a map's value.
            ("let m = f(a, b * c ^ d);", "b * c ^ d"),
            ("let m = #{ k: a - b | c };", "a - b | c"),
        ] {
            assert_eq!(flagged(src), vec![want.to_string()], "{src}");
        }
    }

    /// What reads as it parses passes: one kind of operator, parentheses
    /// that say which, comparisons and logic, a closure's `|x|`, and the
    /// operators inside strings and comments.
    #[test]
    fn what_reads_as_it_parses_passes() {
        for src in [
            "let v = v0 + (a ^ b);",
            "let w = (h << 13) ^ (h >> 19) ^ h;",
            "let ok = (x & 1) == 1;",
            "let k = a * b + c - d / e % f ** 2;",
            "if a < b && c >= d || !e { 1 } else { 2 }",
            "let s = arr.map(|x| x * 2 + 1);",
            "let t = \"a + b ^ c\"; // a + b ^ c\n",
            "let n = -x + y;",
            "for i in 0..n * 2 { s += i; }",
            "s.w = rotate_left(w + k, 7) ^ rotate_right(w, 13);",
            "fn hash(x) { (x * 0x9e3779b9) ^ (x >> 16) }",
        ] {
            assert!(flagged(src).is_empty(), "{src}: {:?}", flagged(src));
        }
    }

    /// The shipped Rhai sources: what the lint says of them, so a new
    /// flag is seen. Every formula, colouring, variation, solid, effect,
    /// simulation and script under `assets/`.
    #[test]
    fn the_shipped_sources_are_clean() {
        fn visit(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    visit(&p, out);
                } else if p.extension().and_then(|x| x.to_str()) == Some("rhai") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        visit(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"), &mut files);
        assert!(files.len() > 100, "found {} sources", files.len());
        let mut found = Vec::new();
        for f in &files {
            let text = std::fs::read_to_string(f).expect("readable");
            for d in operator_mixes(&text) {
                let (line, _) = crate::lang::line_col(&text, d.span.start);
                found.push(format!("{}:{line}: {}", f.display(), &text[d.span.start..d.span.end]));
            }
        }
        assert!(found.is_empty(), "{} flagged:\n{}", found.len(), found.join("\n"));
    }
}
