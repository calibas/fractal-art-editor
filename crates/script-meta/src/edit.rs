//! Writing one `INFO` field into a source, the rest of it untouched: how
//! a form that shows a script's title, handle, description or authors
//! edits them -- in the file, which stays the whole script.

use crate::lex::{self, Tok, Token};
use crate::{scan, Label, Problem, Value};

/// A value `set_info` writes.
#[derive(Debug, Clone, PartialEq)]
pub enum InfoValue {
    /// A string: an id, a handle, a category, a plain title.
    Str(String),
    /// A list of strings: authors.
    List(Vec<String>),
    /// A text per locale: a title or description in several languages.
    Locales(Vec<(String, String)>),
}

impl InfoValue {
    /// As a Rhai literal.
    fn literal(&self) -> String {
        match self {
            InfoValue::Str(s) => quote(s),
            InfoValue::List(items) => format!("[{}]", items.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ")),
            InfoValue::Locales(entries) => {
                let body: Vec<String> = entries.iter().map(|(k, v)| format!("{}: {}", key(k), quote(v))).collect();
                format!("#{{ {} }}", body.join(", "))
            }
        }
    }

    /// What reading it back gives.
    fn read_back(&self) -> Value {
        match self {
            InfoValue::Str(s) => Value::Str(s.clone()),
            InfoValue::List(items) => Value::List(items.iter().cloned().map(Value::Str).collect()),
            InfoValue::Locales(entries) => Value::Map(entries.iter().map(|(k, v)| (k.clone(), Value::Str(v.clone()))).collect()),
        }
    }

    /// As a label, when it is one.
    pub fn label(&self) -> Option<Label> {
        Label::of(&self.read_back())
    }
}

/// A string as a Rhai literal.
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A map key: bare when it is a name, quoted otherwise (`"zh-CN"`).
fn key(k: &str) -> String {
    let bare = k.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if bare {
        k.to_string()
    } else {
        quote(k)
    }
}

/// One entry of the `INFO` map: its key, where the entry starts (the
/// key's token), and its value's tokens `[from, to)`.
struct Entry {
    key: String,
    key_tok: usize,
    from: usize,
    to: usize,
}

/// The entries of the map whose `#{` is at `open` and whose `}` is
/// `close` (token indices).
fn entries(tokens: &[Token], open: usize, close: usize) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut i = open + 1;
    while i < close {
        let k = match &tokens[i].tok {
            Tok::Ident(s) | Tok::Str(s) => s.clone(),
            _ => {
                i += 1;
                continue;
            }
        };
        let key_tok = i;
        let from = i + 2; // past the key and its `:`
        let mut depth = 0usize;
        let mut to = from;
        while to < close {
            match &tokens[to].tok {
                Tok::Punct('(' | '[' | '{') | Tok::MapOpen => depth += 1,
                Tok::Punct(')' | ']' | '}') => depth = depth.saturating_sub(1),
                Tok::Punct(',') if depth == 0 => break,
                _ => {}
            }
            to += 1;
        }
        out.push(Entry { key: k, key_tok, from, to });
        i = to + 1;
    }
    out
}

/// `source` with `INFO.<key>` set to `value`, or removed when `value` is
/// `None`; the rest of the text as it was. A source without an `INFO` map
/// gets one, after the comments it opens with (its doc block or header
/// stays first). Read back before it is returned: an edit that would not
/// read as asked is refused.
pub fn set_info(source: &str, field: &str, value: Option<&InfoValue>) -> Result<String, Problem> {
    let tokens = lex::tokens(source)?;
    let top = scan::top_level(&tokens)?;
    let out = match top.info_span {
        None => match value {
            None => return Ok(source.to_string()),
            Some(v) => {
                let at = after_leading_comments(source);
                let mut s = String::with_capacity(source.len() + 64);
                s.push_str(&source[..at]);
                s.push_str(&format!("const INFO = #{{ {}: {} }};\n", key(field), v.literal()));
                s.push_str(&source[at..]);
                s
            }
        },
        Some((open, end)) => {
            let close = end - 1;
            let list = entries(&tokens, open, close);
            match (list.iter().position(|e| e.key == field), value) {
                // Replace the value in place.
                (Some(n), Some(v)) => {
                    let e = &list[n];
                    let (a, b) = (tokens[e.from].start, tokens[e.to - 1].end);
                    format!("{}{}{}", &source[..a], v.literal(), &source[b..])
                }
                // Remove the entry, its comma and the space up to the next.
                (Some(n), None) => {
                    let e = &list[n];
                    let a = line_start_if_alone(source, tokens[e.key_tok].start);
                    let b = if e.to < close && tokens[e.to].tok == Tok::Punct(',') {
                        // Through the comma, and to where the next entry
                        // (or the closing brace) begins.
                        // Alone on its line: the whole line goes; else up
                        // to the next entry.
                        if a != tokens[e.key_tok].start {
                            line_end_after(source, tokens[e.to].end)
                        } else {
                            tokens[e.to + 1].start
                        }
                    } else if n > 0 {
                        // The last entry, no trailing comma: the comma
                        // before it goes instead.
                        let prev_end = tokens[list[n - 1].to - 1].end;
                        return Ok(format!("{}{}", &source[..prev_end], &source[tokens[e.to - 1].end..]));
                    } else {
                        tokens[e.to - 1].end
                    };
                    format!("{}{}", &source[..a], &source[b..])
                }
                (None, None) => return Ok(source.to_string()),
                // Add it, as the map is laid out: a line of its own in a
                // map written across lines, else after the last entry.
                (None, Some(v)) => {
                    let entry = format!("{}: {}", key(field), v.literal());
                    let close_at = tokens[close].start;
                    let multi_line = source[tokens[open].end..close_at].contains('\n');
                    match list.last() {
                        None if multi_line => {
                            let indent = indent_of(source, close_at);
                            format!("{}{}    {entry},\n{}{}", &source[..line_start(source, close_at)], indent, indent, &source[line_start(source, close_at) + indent.len()..])
                        }
                        None => format!("{}#{{ {entry} }}{}", &source[..tokens[open].start], &source[tokens[close].end..]),
                        Some(last) => {
                            let last_end = tokens[last.to - 1].end;
                            let has_comma = last.to < close && tokens[last.to].tok == Tok::Punct(',');
                            if multi_line {
                                let indent = indent_of(source, tokens[last.key_tok].start);
                                let comma_end = if has_comma { tokens[last.to].end } else { last_end };
                                let comma = if has_comma { "" } else { "," };
                                format!("{}{comma}\n{indent}{entry},{}", &source[..comma_end], &source[comma_end..])
                            } else {
                                let comma_end = if has_comma { tokens[last.to].end } else { last_end };
                                let sep = if has_comma { " " } else { ", " };
                                format!("{}{sep}{entry}{}", &source[..comma_end], &source[comma_end..])
                            }
                        }
                    }
                }
            }
        }
    };
    // Read back: the field says what was asked, and nothing else moved.
    let back = crate::read(&out)?;
    let got = back.info.as_ref().and_then(|i| i.get(field)).cloned();
    if got != value.map(InfoValue::read_back) {
        return Err(Problem::Unwritable);
    }
    Ok(out)
}

/// Where the leading comment lines (and blank lines among them) end, in
/// bytes: the start of the first line of code, or the end of the source.
fn after_leading_comments(source: &str) -> usize {
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") {
            at += line.len();
        } else {
            break;
        }
    }
    at
}

/// The start of the line holding byte `at`.
fn line_start(source: &str, at: usize) -> usize {
    source[..at].rfind('\n').map_or(0, |n| n + 1)
}

/// `at`'s line start when only spaces precede it there, else `at`.
fn line_start_if_alone(source: &str, at: usize) -> usize {
    let start = line_start(source, at);
    if source[start..at].trim().is_empty() {
        start
    } else {
        at
    }
}

/// The end of the line holding byte `at` (past its newline).
fn line_end_after(source: &str, at: usize) -> usize {
    match source[at..].find('\n') {
        Some(n) if source[at..at + n].trim().is_empty() => at + n + 1,
        _ => at,
    }
}

/// The indentation of the line holding byte `at`.
fn indent_of(source: &str, at: usize) -> &str {
    let start = line_start(source, at);
    let rest = &source[start..];
    &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> InfoValue {
        InfoValue::Str(v.to_string())
    }

    #[test]
    fn a_field_is_replaced_in_place() {
        let src = "const INFO = #{\n    title: \"Old\",\n    maxiter: 128,\n};\nfn step(s, p, ctx) { s }\n";
        let out = set_info(src, "title", Some(&s("New \"one\""))).unwrap();
        assert_eq!(out, "const INFO = #{\n    title: \"New \\\"one\\\"\",\n    maxiter: 128,\n};\nfn step(s, p, ctx) { s }\n");
    }

    #[test]
    fn a_field_is_added_as_the_map_is_laid_out() {
        let multi = "const INFO = #{\n    title: \"T\",\n    maxiter: 128\n};\n";
        assert_eq!(set_info(multi, "name", Some(&s("spiral"))).unwrap(), "const INFO = #{\n    title: \"T\",\n    maxiter: 128,\n    name: \"spiral\",\n};\n");
        let trailing = "const INFO = #{\n    title: \"T\",\n};\n";
        assert_eq!(set_info(trailing, "name", Some(&s("x"))).unwrap(), "const INFO = #{\n    title: \"T\",\n    name: \"x\",\n};\n");
        let one = "const INFO = #{ title: \"T\" };";
        assert_eq!(set_info(one, "authors", Some(&InfoValue::List(vec!["A".into(), "B".into()]))).unwrap(), "const INFO = #{ title: \"T\", authors: [\"A\", \"B\"] };");
        assert_eq!(set_info("const INFO = #{};", "name", Some(&s("x"))).unwrap(), "const INFO = #{ name: \"x\" };");
        let locales = InfoValue::Locales(vec![("en".into(), "Spiral".into()), ("zh-CN".into(), "螺旋".into())]);
        assert_eq!(set_info(one, "title", Some(&locales)).unwrap(), "const INFO = #{ title: #{ en: \"Spiral\", \"zh-CN\": \"螺旋\" } };");
    }

    #[test]
    fn an_info_is_added_after_the_header() {
        let src = "// Random Palette\n//\n// Makes one.\nscript(\"Random Palette\", \"generator\");\n";
        let out = set_info(src, "name", Some(&s("random_palette"))).unwrap();
        assert_eq!(out, "// Random Palette\n//\n// Makes one.\nconst INFO = #{ name: \"random_palette\" };\nscript(\"Random Palette\", \"generator\");\n");
        assert_eq!(crate::doc::header(&out), crate::doc::header(src), "the header still reads");
    }

    #[test]
    fn a_field_is_removed() {
        let multi = "const INFO = #{\n    title: \"T\",\n    author: \"A\",\n    maxiter: 1,\n};\n";
        assert_eq!(set_info(multi, "author", None).unwrap(), "const INFO = #{\n    title: \"T\",\n    maxiter: 1,\n};\n");
        assert_eq!(set_info("const INFO = #{ a: \"1\", b: \"2\" };", "b", None).unwrap(), "const INFO = #{ a: \"1\" };");
        assert_eq!(set_info("const INFO = #{ a: \"1\", b: \"2\" };", "a", None).unwrap(), "const INFO = #{ b: \"2\" };");
        assert_eq!(set_info("fn f() {}", "a", None).unwrap(), "fn f() {}", "nothing to remove");
    }

    #[test]
    fn every_edit_reads_back() {
        let src = "/// Doc.\nconst INFO = #{ title: \"T\", center: complex(0.0, 0.0), maxiter: 64 };\nfn step(s, p, ctx) { s }\n";
        for (k, v) in [("title", s("Ti\\tle\n2")), ("name", s("n")), ("description", s("D")), ("authors", InfoValue::List(vec!["X".into()]))] {
            let out = set_info(src, k, Some(&v)).unwrap();
            let m = crate::read(&out).unwrap();
            assert_eq!(m.info.as_ref().unwrap().get(k), Some(&v.read_back()), "{k}: {out}");
            assert_eq!(m.info.as_ref().unwrap().get("maxiter"), Some(&Value::Num("64".into())));
            assert_eq!(m.functions, ["step"]);
        }
    }
}
