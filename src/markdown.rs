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

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// The extensions descriptions may use beyond CommonMark.
pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_SUPERSCRIPT
        | Options::ENABLE_SUBSCRIPT
        | Options::ENABLE_MATH
}

/// The parsed events of `md`, with Pandoc's superscript and subscript
/// found inside words too ([`pandoc_scripts`]).
pub fn parse(md: &str) -> Vec<Event<'_>> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut code_blocks = 0u32;
    for event in Parser::new_ext(md, options()) {
        match event {
            Event::Text(t) if code_blocks == 0 => text.push_str(&t),
            other => {
                pandoc_scripts(&std::mem::take(&mut text), &mut out);
                match &other {
                    Event::Start(Tag::CodeBlock(_)) => code_blocks += 1,
                    Event::End(TagEnd::CodeBlock) => code_blocks = code_blocks.saturating_sub(1),
                    _ => {}
                }
                out.push(other);
            }
        }
    }
    pandoc_scripts(&text, &mut out);
    out
}

/// A run of text as events, its Pandoc superscripts (`x^2^`) and
/// subscripts (`H~2~O`) marked. pulldown-cmark parses them only where the
/// marks stand apart from the words around them (`x ^2^`); Pandoc, the
/// browser app and the server read them inside words as well, which is
/// how they are written. Pandoc's rule: the mark, then text with no space
/// in it, then the same mark. A doubled `~~` is never a subscript's: it
/// is strikethrough's, unmatched. (The text is the parser's, its escapes
/// already resolved, so an escaped `\^` between two others still counts.)
fn pandoc_scripts<'a>(text: &str, out: &mut Vec<Event<'a>>) {
    if text.is_empty() {
        return;
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut plain_from = 0;
    let mut i = 0;
    while i < chars.len() {
        let (at, c) = chars[i];
        let doubled = |k: usize| c == '~' && (chars.get(k + 1).is_some_and(|x| x.1 == '~') || (k > 0 && chars[k - 1].1 == '~'));
        if (c == '^' || c == '~') && !doubled(i) {
            // The closing mark: the next `c`, with no space before it.
            let close = chars[i + 1..].iter().position(|&(_, x)| x == c || x.is_whitespace()).map(|p| i + 1 + p);
            if let Some(j) = close.filter(|&j| j > i + 1 && chars[j].1 == c && !doubled(j)) {
                if plain_from < at {
                    out.push(Event::Text(text[plain_from..at].to_string().into()));
                }
                let (tag, end) = if c == '^' { (Tag::Superscript, TagEnd::Superscript) } else { (Tag::Subscript, TagEnd::Subscript) };
                out.push(Event::Start(tag));
                out.push(Event::Text(text[at + 1..chars[j].0].to_string().into()));
                out.push(Event::End(end));
                plain_from = chars[j].0 + 1;
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    if plain_from < text.len() {
        out.push(Event::Text(text[plain_from..].to_string().into()));
    }
}

/// The text of `md` without its markup: blocks a blank line apart, list
/// items a line each, table cells a tab apart.
pub fn plain(md: &str) -> String {
    let mut out = String::new();
    for event in parse(md) {
        match event {
            Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) | Event::InlineMath(t) => out.push_str(&t),
            Event::DisplayMath(t) => {
                out.push_str("\n\n");
                out.push_str(t.trim());
                out.push_str("\n\n");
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
    }

    /// Pandoc's superscript and subscript, two-tilde strikethrough and
    /// math: their text without the marks.
    #[test]
    fn the_extensions_read_as_their_text() {
        assert_eq!(plain("H~2~O and x^2^, ~~gone~~"), "H2O and x2, gone");
        // A space ends the chance of a closing mark: formulas stay as written.
        assert_eq!(plain("z -> z^2 + c, a~b c~d"), "z -> z^2 + c, a~b c~d");
        assert_eq!(plain("an unmatched ~~ pair"), "an unmatched ~~ pair");
        assert_eq!(plain("area $\\pi r^2$ here"), "area \\pi r^2 here");
        assert_eq!(plain("before\n\n$$\ne^{i\\pi} = -1\n$$\n\nafter"), "before\n\ne^{i\\pi} = -1\n\nafter");
    }
}
