//! The prose a source opens with: a GPU script's `///` doc block (a
//! variation definition's shape: prose, then `# Authors` and its `- name`
//! lines), and a CPU script's header comment (a title line, a summary,
//! the rest). Plain text functions, moved here from the app
//! (`variations::docs`, `script::parse_doc`), which calls them.

/// A `///` doc block: its prose (Markdown, hard-wrapped lines joined back
/// into paragraphs) and the authors its `# Authors` section lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocBlock {
    pub description: String,
    pub authors: Vec<String>,
}

/// The `///` block the source opens with, after any blank lines. `None`
/// when it opens with none.
pub fn leading_block(src: &str) -> Option<DocBlock> {
    let lines: Vec<&str> = src.lines().skip_while(|l| l.trim().is_empty()).take_while(|l| l.trim_start().starts_with("///")).collect();
    (!lines.is_empty()).then(|| doc_block(&lines))
}

/// A run of `///` lines read as a doc block.
pub fn doc_block(doc_lines: &[&str]) -> DocBlock {
    let mut description: Vec<&str> = Vec::new();
    let mut authors = Vec::new();
    let mut in_authors = false;

    for raw in doc_lines {
        let text = raw.trim_start();
        // `/// text` and a bare `///` are the only two forms in the
        // tree; strip one space so indented markdown keeps its shape.
        let text = text.strip_prefix("///").unwrap_or(text);
        let text = text.strip_prefix(' ').unwrap_or(text);

        if text.starts_with('#') && text.trim_start_matches('#').trim() == "Authors" {
            in_authors = true;
            continue;
        }

        if in_authors {
            if let Some(a) = text.trim().strip_prefix("- ") {
                let a = a.trim();
                if !a.is_empty() {
                    authors.push(a.to_string());
                }
            }
        } else {
            description.push(text);
        }
    }

    // Trailing blank lines are the separator before `# Authors`, not
    // part of the prose.
    while description.last().is_some_and(|l| l.trim().is_empty()) {
        description.pop();
    }
    while description.first().is_some_and(|l| l.trim().is_empty()) {
        description.remove(0);
    }
    DocBlock { description: reflow(&description), authors }
}

/// Join hard-wrapped lines back into paragraphs: in Markdown a single
/// newline inside a paragraph is a space, so a renderer flows them anyway,
/// and the plain text then matches what it renders. A list item starts a
/// new line.
pub fn reflow(lines: &[&str]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in lines {
        let text = line.trim();
        if text.is_empty() {
            out.push(String::new());
            open = false;
        } else if !open || is_list_item(text) {
            out.push(text.to_string());
            open = true;
        } else {
            let last = out.last_mut().expect("open implies a line to extend");
            last.push(' ');
            last.push_str(text);
        }
    }
    out.join("\n")
}

/// `- item`, `* item` or `3. item` -- a line that begins a new block
/// rather than continuing the previous one.
pub fn is_list_item(text: &str) -> bool {
    if text.starts_with("- ") || text.starts_with("* ") {
        return true;
    }
    match text.split_once(". ") {
        Some((n, _)) => !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

/// A CPU script's header comment, read as prose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeaderDoc {
    /// The title line these blocks conventionally open with, if there is
    /// one: dropped from the prose, as it repeats the script's name.
    pub title: String,
    /// The first real paragraph.
    pub summary: String,
    /// Everything after it.
    pub body: String,
}

impl HeaderDoc {
    pub fn is_empty(&self) -> bool {
        self.summary.is_empty() && self.body.is_empty()
    }

    /// The summary and the body as one Markdown text, what a published
    /// script's description is.
    pub fn markdown(&self) -> String {
        match (self.summary.is_empty(), self.body.is_empty()) {
            (_, true) => self.summary.clone(),
            (true, false) => self.body.clone(),
            (false, false) => format!("{}\n\n{}", self.summary, self.body),
        }
    }
}

/// The run of `//` lines at the top of the file, stopping at the first
/// line of code, so a comment inside the script is never mistaken for its
/// description.
pub fn header(source: &str) -> HeaderDoc {
    let mut lines: Vec<String> = Vec::new();
    for raw in source.lines() {
        let trimmed = raw.trim_start();
        if trimmed.is_empty() {
            // A blank line before any comment is just leading space; one
            // between comment lines is a paragraph break.
            if !lines.is_empty() {
                lines.push(String::new());
            }
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("//") else {
            break; // The first real statement: the header is over.
        };
        // Accept `///` too, so a block pasted from Rust reads the same.
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        lines.push(rest.strip_prefix(' ').unwrap_or(rest).trim_end().to_string());
    }

    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }

    let para_end = |from: usize| -> usize { lines[from..].iter().position(|l| l.is_empty()).map(|i| from + i).unwrap_or(lines.len()) };

    let mut at = 0;
    let first_end = para_end(at);

    // These blocks open with the script's name on its own line: taken as
    // a title, the next paragraph the summary. The tell is a lone line
    // with no sentence-ending punctuation.
    let mut title = String::new();
    if first_end == at + 1 && first_end < lines.len() {
        let candidate = &lines[at];
        if !candidate.ends_with(['.', '!', '?', ':', ',']) && !line_is_heading(candidate) {
            title = candidate.clone();
            at = first_end + 1;
        }
    }

    let summary_end = para_end(at);
    let summary = lines[at..summary_end].join(" ").trim().to_string();
    let body = lines.get(summary_end + 1..).unwrap_or(&[]).join("\n").trim_end().to_string();

    HeaderDoc { title, summary, body }
}

/// Whether a header line reads as a section heading: `# Heading`, or a
/// bare capitalised line like `HOW IT WORKS`. Indented lines never are
/// (table content).
pub fn line_is_heading(line: &str) -> bool {
    if line.starts_with("# ") {
        return true;
    }
    if line.starts_with(char::is_whitespace) || line.trim().len() < 3 {
        return false;
    }
    // A heading may carry a parenthetical aside in ordinary case, so judge
    // the part before it.
    let head = line.split('(').next().unwrap_or(line).trim();
    let letters: Vec<char> = head.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 3 && letters.iter().all(|c| c.is_uppercase())
}
