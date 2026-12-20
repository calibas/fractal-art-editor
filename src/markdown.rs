//! Descriptions are markdown -- a built-in's, a script's, a palette's, a
//! fractal's (docs/main/CATALOG.md, *Descriptions*). This is the format's
//! one definition in the app: what is parsed (CommonMark with tables,
//! strikethrough, superscript, subscript and math, through
//! `pulldown-cmark`), and the plain text of it, for searching and for a
//! one-line tooltip. Drawing it is `ui::markdown`.
//!
//! The extensions match the browser app's and the server's (ffapi), so a
//! description reads the same everywhere: Pandoc's `x^2^` and `H~2~O`,
//! strikethrough with two tildes (`~~x~~`; one is subscript), and math
//! as `$...$` inline and `$$...$$` for display. The browser app typesets
//! math with KaTeX; this app shows its TeX as code.
//!
//! Raw HTML is never interpreted: it reads as the text it is. Images show
//! their alternative text.

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd};

/// The extensions descriptions may use beyond CommonMark.
pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_SUPERSCRIPT
        | Options::ENABLE_SUBSCRIPT
        | Options::ENABLE_MATH
}

/// `md`'s events as the browser reads it.
///
/// pulldown-cmark reads `^` and `~` as it reads `_`, so not inside a word:
/// `x^2^` and `H~2~O`, the usual cases, stay text, while `~a b~` becomes
/// subscript. The browser reads them as Pandoc does (ffbrowser's
/// `lib/remarkSupSub.ts`): `\^([^\s^]+)\^` and `~([^\s~]+)~` over plain
/// text, so not in code or math. Here the crate's own superscripts and
/// subscripts go back to their marks, adjacent text is joined, and that
/// rule is applied -- outside code blocks. This is ffapi's
/// `markdown::events`, so the server's pages read a description as the
/// app does.
pub fn parse(md: &str) -> Vec<Event<'_>> {
    let mut out: Vec<Event<'_>> = Vec::new();
    let mut text = String::new();
    let mut code_block = false;
    for event in Parser::new_ext(md, options()) {
        match event {
            Event::Start(Tag::Superscript) | Event::End(TagEnd::Superscript) => text.push('^'),
            Event::Start(Tag::Subscript) | Event::End(TagEnd::Subscript) => text.push('~'),
            Event::Text(t) if !code_block => text.push_str(&t),
            e => {
                pandoc_marks(&std::mem::take(&mut text), &mut out);
                match &e {
                    Event::Start(Tag::CodeBlock(_)) => code_block = true,
                    Event::End(TagEnd::CodeBlock) => code_block = false,
                    _ => {}
                }
                out.push(e);
            }
        }
    }
    pandoc_marks(&text, &mut out);
    out
}

/// `text` as text, superscripts and subscripts, by Pandoc's rule: a mark,
/// at least one character that is neither a space nor that mark, the mark.
fn pandoc_marks(text: &str, out: &mut Vec<Event<'_>>) {
    let mut plain = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(['^', '~']) {
        let mark = if rest.as_bytes()[i] == b'^' { '^' } else { '~' };
        let after = &rest[i + 1..];
        let end = after.find(|c: char| c == mark || c.is_whitespace()).filter(|&j| j > 0 && after[j..].starts_with(mark));
        match end {
            Some(j) => {
                plain.push_str(&rest[..i]);
                if !plain.is_empty() {
                    out.push(Event::Text(CowStr::from(std::mem::take(&mut plain))));
                }
                let (start, end) = if mark == '^' {
                    (Tag::Superscript, TagEnd::Superscript)
                } else {
                    (Tag::Subscript, TagEnd::Subscript)
                };
                out.push(Event::Start(start));
                out.push(Event::Text(CowStr::from(after[..j].to_string())));
                out.push(Event::End(end));
                rest = &after[j + 1..];
            }
            None => {
                plain.push_str(&rest[..=i]);
                rest = after;
            }
        }
    }
    plain.push_str(rest);
    if !plain.is_empty() {
        out.push(Event::Text(CowStr::from(plain)));
    }
}

/// The text of `md` without its markup: blocks a blank line apart, list
/// items a line each, table cells a tab apart.
pub fn plain(md: &str) -> String {
    let mut out = String::new();
    for event in parse(md) {
        match event {
            Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) => out.push_str(&t),
            // Math keeps its marks: `$x^2$` reads as TeX, as it did before
            // math was parsed (and as ffapi's `description_plain` has it).
            Event::InlineMath(t) => {
                out.push('$');
                out.push_str(&t);
                out.push('$');
            }
            Event::DisplayMath(t) => {
                out.push_str("$$");
                out.push_str(&t);
                out.push_str("$$");
            }
            Event::SoftBreak => out.push(' '),
            Event::HardBreak => out.push('\n'),
            Event::Start(Tag::Item) => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("- ");
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::Table | TagEnd::BlockQuote(_)) => {
                out.push_str("\n\n")
            }
            Event::End(TagEnd::TableCell) => out.push('\t'),
            Event::End(TagEnd::TableRow | TagEnd::TableHead) => out.push('\n'),
            Event::End(TagEnd::List(_)) => out.push('\n'),
            Event::Rule => out.push_str("\n\n"),
            _ => {}
        }
    }
    // Tidy the joins: no run of blank lines, no trailing space.
    let mut tidy = String::new();
    let mut blank = 0;
    for line in out.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank += 1;
            continue;
        }
        if !tidy.is_empty() {
            tidy.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        tidy.push_str(line);
        blank = 0;
    }
    tidy
}

/// The first paragraph's plain text, for a tooltip.
pub fn first_paragraph(md: &str) -> String {
    plain(md).split("\n\n").next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plain text keeps the words and drops the markup; HTML is text.
    #[test]
    fn plain_text_drops_the_markup() {
        let md = "The **classic**: `z -> z^2 + c`, see [the docs](https://example.com).\n\n- one\n- *two*\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n<b>raw</b>";
        let p = plain(md);
        assert_eq!(first_paragraph(md), "The classic: z -> z^2 + c, see the docs.");
        assert!(p.contains("- one\n- two"), "{p:?}");
        assert!(p.contains("a\tb"), "{p:?}");
        assert!(p.contains("<b>raw</b>"), "HTML reads as text: {p:?}");
        assert_eq!(plain("plain words"), "plain words");
    }

    /// Pandoc's marks inside words, which pulldown-cmark leaves as text,
    /// are found; code is never touched.
    #[test]
    fn pandoc_scripts_inside_words() {
        let tags = |md: &str| -> String {
            parse(md)
                .into_iter()
                .map(|e| match e {
                    Event::Start(Tag::Superscript) => "<sup>".to_string(),
                    Event::End(TagEnd::Superscript) => "</sup>".to_string(),
                    Event::Start(Tag::Subscript) => "<sub>".to_string(),
                    Event::End(TagEnd::Subscript) => "</sub>".to_string(),
                    Event::Start(Tag::Strikethrough) => "<s>".to_string(),
                    Event::End(TagEnd::Strikethrough) => "</s>".to_string(),
                    Event::Text(t) => t.to_string(),
                    Event::Code(t) => format!("`{t}`"),
                    _ => String::new(),
                })
                .collect()
        };
        assert_eq!(tags("H~2~O, E=mc^2^, 2^10^"), "H<sub>2</sub>O, E=mc<sup>2</sup>, 2<sup>10</sup>");
        assert_eq!(tags("x ^2^ and ~~old~~"), "x <sup>2</sup> and <s>old</s>");
        assert_eq!(tags("`a^b^` stays"), "`a^b^` stays");
        assert_eq!(tags("```\nH~2~O\n```"), "H~2~O\n");
        // ffapi's cases (`superscript_and_subscript_are_read_as_pandoc_does`).
        assert_eq!(tags("a ~ b and ~a b~"), "a ~ b and ~a b~", "a space between the marks: text");
        assert_eq!(tags("2^^3 and ~~x"), "2^^3 and ~~x", "nothing between: text");
        assert_eq!(tags("π~é~"), "π<sub>é</sub>", "any characters");
    }

    /// Pandoc's superscript and subscript and two-tilde strikethrough drop
    /// their marks; math keeps its dollars (ffapi's `plain` cases).
    #[test]
    fn the_extensions_read_as_their_text() {
        assert_eq!(plain("H~2~O and x^2^, ~~gone~~"), "H2O and x2, gone");
        // A space ends the chance of a closing mark: formulas stay as written.
        assert_eq!(plain("z -> z^2 + c, a~b c~d"), "z -> z^2 + c, a~b c~d");
        assert_eq!(plain("an unmatched ~~ pair"), "an unmatched ~~ pair");
        assert_eq!(plain(r"Area $\pi r^2$, see below."), r"Area $\pi r^2$, see below.");
        assert_eq!(plain("$$\nx = 1\n$$"), "$$\nx = 1\n$$");
    }
}
