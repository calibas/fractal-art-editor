//! The top level of a source: its `INFO` and `TARGETS` constants, the
//! functions it defines, and a CPU script's `script(...)` call -- what
//! Rhai's parse tree holds as top-level statements, read from tokens.
//! Brackets are counted with an explicit stack of a fixed depth.

use crate::lex::{Tok, Token};
use crate::{Problem, Value};

/// How deep brackets may nest, anywhere in a source.
pub const MAX_DEPTH: usize = 256;

/// What the top level holds.
#[derive(Debug, Default)]
pub struct TopLevel {
    /// The first top-level `INFO` constant (`const` or `let`), when its
    /// value is a map literal.
    pub info: Option<Value>,
    /// Where that map literal is, in tokens: its `#{` and the index after
    /// its `}`.
    pub info_span: Option<(usize, usize)>,
    /// A top-level `TARGETS` constant, of any value: a track's.
    pub has_targets: bool,
    /// The functions defined, by name, in order.
    pub functions: Vec<String>,
    /// The first top-level `script(name, kind, [flags])` statement's
    /// arguments, when its first two are string constants.
    pub script: Option<(String, String, Vec<Value>)>,
}

/// Read the top level of `tokens`.
pub fn top_level(tokens: &[Token]) -> Result<TopLevel, Problem> {
    let mut out = TopLevel::default();
    let mut stack: Vec<char> = Vec::new();
    let mut statement_start = true;
    let mut i = 0;
    while i < tokens.len() {
        if stack.is_empty() && statement_start {
            statement_start = false;
            let ident = |k: usize| match tokens.get(k).map(|t| &t.tok) {
                Some(Tok::Ident(s)) => Some(s.as_str()),
                _ => None,
            };
            let punct = |k: usize, c: char| matches!(tokens.get(k).map(|t| &t.tok), Some(Tok::Punct(p)) if *p == c);
            let mut k = i;
            if ident(k) == Some("private") {
                k += 1;
            }
            match ident(k) {
                Some("fn") => {
                    if let (Some(name), true) = (ident(k + 1), punct(k + 2, '(')) {
                        out.functions.push(name.to_string());
                    }
                }
                Some("const") | Some("let") => {
                    if let (Some(name), true) = (ident(k + 1), punct(k + 2, '=')) {
                        if name == "TARGETS" {
                            out.has_targets = true;
                        }
                        if name == "INFO" && out.info.is_none() && matches!(tokens.get(k + 3).map(|t| &t.tok), Some(Tok::MapOpen)) {
                            let (value, next) = value(tokens, k + 3)?;
                            out.info = Some(value);
                            out.info_span = Some((k + 3, next));
                            i = next;
                            continue;
                        }
                    }
                }
                Some("script") if punct(k + 1, '(') && out.script.is_none() => {
                    let (args, next) = arguments(tokens, k + 1)?;
                    if let (Some(Value::Str(name)), Some(Value::Str(kind))) = (args.first(), args.get(1)) {
                        out.script = Some((name.clone(), kind.clone(), args.get(2..).map(<[Value]>::to_vec).unwrap_or_default()));
                    }
                    i = next;
                    continue;
                }
                _ => {}
            }
        }
        let t = &tokens[i];
        match &t.tok {
            Tok::Punct(c @ ('(' | '[' | '{')) => push(&mut stack, *c, t.line)?,
            Tok::MapOpen => push(&mut stack, '{', t.line)?,
            Tok::Punct(c @ (')' | ']' | '}')) => {
                pop(&mut stack, *c, t.line)?;
                if stack.is_empty() && *c == '}' {
                    statement_start = true;
                }
            }
            Tok::Punct(';') if stack.is_empty() => statement_start = true,
            _ => {}
        }
        i += 1;
    }
    if !stack.is_empty() {
        let line = tokens.last().map_or(1, |t| t.line);
        return Err(Problem::Unbalanced { line });
    }
    Ok(out)
}

fn push(stack: &mut Vec<char>, c: char, line: usize) -> Result<(), Problem> {
    if stack.len() >= MAX_DEPTH {
        return Err(Problem::TooDeep { line });
    }
    stack.push(c);
    Ok(())
}

fn pop(stack: &mut Vec<char>, close: char, line: usize) -> Result<(), Problem> {
    let open = match close {
        ')' => '(',
        ']' => '[',
        _ => '{',
    };
    match stack.pop() {
        Some(o) if o == open => Ok(()),
        _ => Err(Problem::Unbalanced { line }),
    }
}

/// A call's arguments from its `(` at `at`: each a value, and the index
/// after its `)`.
fn arguments(tokens: &[Token], at: usize) -> Result<(Vec<Value>, usize), Problem> {
    let mut args = Vec::new();
    let mut i = at + 1;
    loop {
        match tokens.get(i).map(|t| &t.tok) {
            Some(Tok::Punct(')')) => return Ok((args, i + 1)),
            Some(Tok::Punct(',')) => i += 1,
            Some(_) => {
                let (v, next) = value(tokens, i)?;
                args.push(v);
                i = next;
            }
            None => return Err(Problem::Unbalanced { line: tokens.last().map_or(1, |t| t.line) }),
        }
    }
}

/// An open list or map while a value is read.
enum Frame {
    List(Vec<Value>),
    /// The entries so far, and the key whose value comes next.
    Map(Vec<(String, Value)>, Option<String>),
}

/// The value at `at`, read up to (not past) the `,`, `;` or closing
/// bracket that ends it: a constant, a list or map of them, or `Other`
/// for an expression. The index after it.
pub fn value(tokens: &[Token], at: usize) -> Result<(Value, usize), Problem> {
    let line = |k: usize| tokens.get(k).or(tokens.last()).map_or(1, |t| t.line);
    let tok = |k: usize| tokens.get(k).map(|t| &t.tok);
    let mut frames: Vec<Frame> = Vec::new();
    let mut i = at;
    loop {
        // In a map, a key and its colon first; a closing bracket ends the
        // list or map instead.
        if let Some(frame) = frames.last_mut() {
            match tok(i) {
                Some(Tok::Punct(',')) => {
                    i += 1;
                    continue;
                }
                Some(Tok::Punct(c @ (']' | '}'))) => {
                    let done = match (frames.pop().expect("a frame"), c) {
                        (Frame::List(items), ']') => Value::List(items),
                        (Frame::Map(entries, None), '}') => Value::Map(entries),
                        _ => return Err(Problem::Unbalanced { line: line(i) }),
                    };
                    i += 1;
                    match attach(&mut frames, done, tokens, i)? {
                        Attached::Done(v, end) => return Ok((v, end)),
                        Attached::Into => continue,
                        Attached::Skipped(next) => {
                            i = next;
                            continue;
                        }
                    }
                }
                _ => {}
            }
            if let Frame::Map(_, key @ None) = frame {
                let k = match tok(i) {
                    Some(Tok::Ident(s)) | Some(Tok::Str(s)) => s.clone(),
                    _ => return Err(Problem::Unbalanced { line: line(i) }),
                };
                if !matches!(tok(i + 1), Some(Tok::Punct(':'))) {
                    return Err(Problem::Unbalanced { line: line(i + 1) });
                }
                *key = Some(k);
                i += 2;
                continue;
            }
        }
        // A value.
        let (primary, next) = match tok(i) {
            Some(Tok::Punct('[')) => {
                if frames.len() >= MAX_DEPTH {
                    return Err(Problem::TooDeep { line: line(i) });
                }
                frames.push(Frame::List(Vec::new()));
                i += 1;
                continue;
            }
            Some(Tok::MapOpen) => {
                if frames.len() >= MAX_DEPTH {
                    return Err(Problem::TooDeep { line: line(i) });
                }
                frames.push(Frame::Map(Vec::new(), None));
                i += 1;
                continue;
            }
            Some(Tok::Str(s)) => (Value::Str(s.clone()), i + 1),
            Some(Tok::Num(n)) => (Value::Num(n.clone()), i + 1),
            Some(Tok::Punct(sign @ ('-' | '+'))) if matches!(tok(i + 1), Some(Tok::Num(_))) => {
                let Some(Tok::Num(n)) = tok(i + 1) else { unreachable!() };
                let n = if *sign == '-' { format!("-{n}") } else { n.clone() };
                (Value::Num(n), i + 2)
            }
            Some(Tok::Ident(b)) if b == "true" || b == "false" => (Value::Bool(b == "true"), i + 1),
            Some(_) => {
                // An expression that takes nothing -- a `;` or the wrong
                // bracket where a value belongs -- does not pair; read on,
                // it would be read again forever.
                let next = skip(tokens, i)?;
                if next == i {
                    return Err(Problem::Unbalanced { line: line(i) });
                }
                (Value::Other, next)
            }
            None => return Err(Problem::Unbalanced { line: line(i) }),
        };
        i = next;
        match attach(&mut frames, primary, tokens, i)? {
            Attached::Done(v, end) => return Ok((v, end)),
            Attached::Into => {}
            Attached::Skipped(next) => i = next,
        }
    }
}

enum Attached {
    /// No list or map was open: the value is the whole of it, ending at
    /// the index given.
    Done(Value, usize),
    /// Put into the open list or map.
    Into,
    /// It went on past a constant (`"a" + "b"`): put in as `Other`, the
    /// rest of it skipped to here.
    Skipped(usize),
}

/// Put `v`, which ended at `i`, where it belongs. A value not followed by
/// what ends one is an expression: `Other`, and the rest of it skipped.
fn attach(frames: &mut [Frame], v: Value, tokens: &[Token], i: usize) -> Result<Attached, Problem> {
    let ends = matches!(tokens.get(i).map(|t| &t.tok), None | Some(Tok::Punct(',' | ';' | ')' | ']' | '}')));
    let (v, next) = if ends { (v, i) } else { (Value::Other, skip(tokens, i)?) };
    let skipped = if ends { Attached::Into } else { Attached::Skipped(next) };
    match frames.last_mut() {
        None => Ok(Attached::Done(v, next)),
        Some(Frame::List(items)) => {
            items.push(v);
            Ok(skipped)
        }
        Some(Frame::Map(entries, key)) => {
            entries.push((key.take().unwrap_or_default(), v));
            Ok(skipped)
        }
    }
}

/// From `i`, past an expression: to the `,`, `;` or closing bracket that
/// ends it at its own depth (not consumed).
fn skip(tokens: &[Token], mut i: usize) -> Result<usize, Problem> {
    let mut depth = 0usize;
    while let Some(t) = tokens.get(i) {
        match &t.tok {
            Tok::Punct('(' | '[' | '{') | Tok::MapOpen => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(Problem::TooDeep { line: t.line });
                }
            }
            Tok::Punct(')' | ']' | '}') => {
                if depth == 0 {
                    return Ok(i);
                }
                depth -= 1;
            }
            Tok::Punct(',' | ';') if depth == 0 => return Ok(i),
            _ => {}
        }
        i += 1;
    }
    Ok(i)
}
