//! Rhai's tokens, as far as metadata needs them: strings (and their
//! text), comments (skipped), brackets, numbers, names and punctuation.
//! Never recursive: a back-ticked string's `${ ... }` interpolations,
//! which may hold strings of their own, are walked with an explicit
//! stack of a fixed depth.

use crate::Problem;

/// One token.
#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    /// A name: `INFO`, `fn`, `true`.
    Ident(String),
    /// A string constant, its escapes decoded: `"..."`, or a back-ticked
    /// one without interpolations.
    Str(String),
    /// A back-ticked string with `${ ... }` in it: an expression, not a
    /// constant (as Rhai's parse tree has it).
    Interpolated,
    /// A character literal, `'a'`.
    Char,
    /// A number, as written.
    Num(String),
    /// `#{`, an object map's opening.
    MapOpen,
    /// Any other single character: `{ } ( ) [ ] , : ; = - +` and the rest.
    Punct(char),
}

/// A token, the line it starts on (1-based), and where it is in the
/// source, in bytes (`start..end`).
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

/// How deep a back-ticked string's interpolations may nest.
const MAX_INTERPOLATION: usize = 64;

/// Every token of `src`.
pub fn tokens(src: &str) -> Result<Vec<Token>, Problem> {
    let chars: Vec<char> = src.chars().collect();
    // Each character's byte offset, and the source's length after them.
    let offsets: Vec<usize> = src.char_indices().map(|(b, _)| b).chain(std::iter::once(src.len())).collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    while i < chars.len() {
        let c = chars[i];
        let at = line;
        let begin = i;
        let before = out.len();
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            c if c.is_whitespace() => i += 1,
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i = block_comment(&chars, i, &mut line)?;
            }
            '"' => {
                let (s, next) = quoted(&chars, i, &mut line)?;
                out.push(Token { tok: Tok::Str(s), line: at, start: 0, end: 0 });
                i = next;
            }
            '`' => {
                let (tok, next) = back_ticked(&chars, i, &mut line)?;
                out.push(Token { tok, line: at, start: 0, end: 0 });
                i = next;
            }
            '\'' => {
                i = char_literal(&chars, i, line)?;
                out.push(Token { tok: Tok::Char, line: at, start: 0, end: 0 });
            }
            '#' if chars.get(i + 1) == Some(&'{') => {
                out.push(Token { tok: Tok::MapOpen, line: at, start: 0, end: 0 });
                i += 2;
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while i < chars.len() {
                    let d = chars[i];
                    if d.is_ascii_alphanumeric() || d == '_' || d == '.' {
                        // `1e-5`, `2E+3`: the sign belongs to the exponent.
                        if (d == 'e' || d == 'E') && matches!(chars.get(i + 1), Some('-') | Some('+')) && !is_hex(&chars[start..i]) {
                            i += 2;
                            continue;
                        }
                        // `1..5` is a range: the number stops before it.
                        if d == '.' && chars.get(i + 1) == Some(&'.') {
                            break;
                        }
                        i += 1;
                    } else {
                        break;
                    }
                }
                out.push(Token { tok: Tok::Num(chars[start..i].iter().collect()), line: at, start: 0, end: 0 });
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                out.push(Token { tok: Tok::Ident(chars[start..i].iter().collect()), line: at, start: 0, end: 0 });
            }
            c => {
                out.push(Token { tok: Tok::Punct(c), line: at, start: 0, end: 0 });
                i += 1;
            }
        }
        if out.len() > before {
            let t = out.last_mut().expect("a token pushed");
            t.start = offsets[begin];
            t.end = offsets[i.min(chars.len())];
        }
    }
    Ok(out)
}

fn is_hex(digits: &[char]) -> bool {
    digits.len() >= 2 && digits[0] == '0' && matches!(digits[1], 'x' | 'X')
}

/// A `/* ... */` comment from `i`, nested ones counted (Rhai's nest): the
/// index after it.
fn block_comment(chars: &[char], mut i: usize, line: &mut usize) -> Result<usize, Problem> {
    let start = *line;
    let mut depth = 0usize;
    while i < chars.len() {
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            depth += 1;
            i += 2;
        } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Ok(i);
            }
        } else {
            if chars[i] == '\n' {
                *line += 1;
            }
            i += 1;
        }
    }
    Err(Problem::Unterminated { what: "comment", line: start })
}

/// A `"..."` string from `i`: its text, escapes decoded, and the index
/// after it.
fn quoted(chars: &[char], mut i: usize, line: &mut usize) -> Result<(String, usize), Problem> {
    let start = *line;
    let mut s = String::new();
    i += 1;
    while i < chars.len() {
        match chars[i] {
            '"' => return Ok((s, i + 1)),
            '\n' => {
                // Rhai refuses a raw line break in a quoted string.
                return Err(Problem::Unterminated { what: "string", line: start });
            }
            '\\' => {
                let (decoded, next) = escape(chars, i, line);
                if let Some(c) = decoded {
                    s.push(c);
                }
                i = next;
            }
            c => {
                s.push(c);
                i += 1;
            }
        }
    }
    Err(Problem::Unterminated { what: "string", line: start })
}

/// The escape at `i` (a backslash): the character it stands for (`None`
/// for a line continuation), and the index after it.
fn escape(chars: &[char], i: usize, line: &mut usize) -> (Option<char>, usize) {
    let hex = |from: usize, n: usize| -> Option<char> {
        let digits: String = chars.get(from..from + n)?.iter().collect();
        char::from_u32(u32::from_str_radix(&digits, 16).ok()?)
    };
    match chars.get(i + 1) {
        Some('n') => (Some('\n'), i + 2),
        Some('t') => (Some('\t'), i + 2),
        Some('r') => (Some('\r'), i + 2),
        Some('0') => (Some('\0'), i + 2),
        Some('x') => (hex(i + 2, 2), i + 4),
        Some('u') => (hex(i + 2, 4), i + 6),
        Some('U') => (hex(i + 2, 8), i + 10),
        // A line continuation: the break and the next line's indent go.
        Some('\n') => {
            *line += 1;
            let mut j = i + 2;
            while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                j += 1;
            }
            (None, j)
        }
        Some(&c) => (Some(c), i + 2),
        None => (None, i + 1),
    }
}

/// A `'a'` character literal from `i`: the index after it.
fn char_literal(chars: &[char], i: usize, line: usize) -> Result<usize, Problem> {
    let mut j = i + 1;
    if chars.get(j) == Some(&'\\') {
        let mut l = line;
        j = escape(chars, j, &mut l).1;
    } else {
        j += 1;
    }
    if chars.get(j) == Some(&'\'') {
        Ok(j + 1)
    } else {
        Err(Problem::Unterminated { what: "character", line })
    }
}

/// A back-ticked string from `i`: a constant when it interpolates
/// nothing, and the index after it. An interpolation is walked as code
/// (its strings, comments and braces), with an explicit stack: `Text` a
/// back-ticked string's text, `Code(n)` an interpolation `n` braces deep.
fn back_ticked(chars: &[char], mut i: usize, line: &mut usize) -> Result<(Tok, usize), Problem> {
    enum Mode {
        Text,
        Code(usize),
    }
    let start = *line;
    let mut stack = vec![Mode::Text];
    let mut text = String::new();
    let mut interpolated = false;
    i += 1;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            *line += 1;
        }
        match stack.last_mut().expect("a mode while walking") {
            Mode::Text => match c {
                '`' => {
                    stack.pop();
                    i += 1;
                    if stack.is_empty() {
                        let tok = if interpolated { Tok::Interpolated } else { Tok::Str(text) };
                        return Ok((tok, i));
                    }
                }
                '$' if chars.get(i + 1) == Some(&'{') => {
                    interpolated = true;
                    if stack.len() >= MAX_INTERPOLATION {
                        return Err(Problem::TooDeep { line: *line });
                    }
                    stack.push(Mode::Code(0));
                    i += 2;
                }
                c => {
                    if stack.len() == 1 {
                        text.push(c);
                    }
                    i += 1;
                }
            },
            Mode::Code(depth) => match c {
                '{' => {
                    *depth += 1;
                    i += 1;
                }
                '}' if *depth == 0 => {
                    stack.pop();
                    i += 1;
                }
                '}' => {
                    *depth -= 1;
                    i += 1;
                }
                '"' => i = quoted(chars, i, line)?.1,
                '\'' => i = char_literal(chars, i, *line)?,
                '/' if chars.get(i + 1) == Some(&'/') => {
                    while i < chars.len() && chars[i] != '\n' {
                        i += 1;
                    }
                }
                '/' if chars.get(i + 1) == Some(&'*') => i = block_comment(chars, i, line)?,
                '`' => {
                    if stack.len() >= MAX_INTERPOLATION {
                        return Err(Problem::TooDeep { line: *line });
                    }
                    stack.push(Mode::Text);
                    i += 1;
                }
                _ => i += 1,
            },
        }
    }
    Err(Problem::Unterminated { what: "string", line: start })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Tok> {
        tokens(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn strings_comments_and_maps() {
        assert_eq!(
            toks("const INFO = #{ title: \"A \\\"b\\\"\\n\" }; // c\n/* x /* y */ z */ fn"),
            vec![
                Tok::Ident("const".into()),
                Tok::Ident("INFO".into()),
                Tok::Punct('='),
                Tok::MapOpen,
                Tok::Ident("title".into()),
                Tok::Punct(':'),
                Tok::Str("A \"b\"\n".into()),
                Tok::Punct('}'),
                Tok::Punct(';'),
                Tok::Ident("fn".into()),
            ]
        );
    }

    #[test]
    fn back_ticks_and_interpolations() {
        assert_eq!(toks("`plain`"), vec![Tok::Str("plain".into())]);
        assert_eq!(toks("`a ${ #{ b: \"}\" }.b } c` x"), vec![Tok::Interpolated, Tok::Ident("x".into())]);
        assert_eq!(toks("`${ `${1}` }`"), vec![Tok::Interpolated]);
    }

    #[test]
    fn numbers() {
        assert_eq!(toks("1.5e-3 0x1E 1..5"), vec![Tok::Num("1.5e-3".into()), Tok::Num("0x1E".into()), Tok::Num("1".into()), Tok::Punct('.'), Tok::Punct('.'), Tok::Num("5".into())]);
    }

    #[test]
    fn what_is_left_open_is_refused() {
        assert!(matches!(tokens("\"abc"), Err(Problem::Unterminated { what: "string", .. })));
        assert!(matches!(tokens("/* /* */"), Err(Problem::Unterminated { what: "comment", .. })));
        assert!(matches!(tokens("`abc ${ x"), Err(Problem::Unterminated { what: "string", .. })));
    }
}
