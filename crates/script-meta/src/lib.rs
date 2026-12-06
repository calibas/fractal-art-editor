//! What a Rhai script says about itself, read from its source without a
//! script engine (docs/projects/script-metadata.md).
//!
//! A `.rhai` file is the whole script: its handle, title, description,
//! credit and kind are in it -- a GPU script's `INFO` map and the
//! functions it defines, a CPU script's `script("Name", "kind", [flags])`
//! call, `INFO` and header comment -- so a local script needs nothing
//! beside it and a shared file carries everything. The fractal app reads
//! them through this crate, and the API reads them through the same
//! crate when a script is uploaded.
//!
//! **No script language runs here, not even a parser.** A small reader
//! that knows only Rhai's strings, comments and brackets, the `INFO`
//! literal, the top-level `fn` declarations and a `script(...)` call; it
//! never recurses, nests to a fixed depth, and refuses what it cannot
//! read. Parameters are not metadata here: a GPU script's are found by
//! compiling it and a generator's by running it, which the uploading
//! client does.

pub mod doc;
mod edit;
mod lex;
mod scan;

pub use edit::{set_info, InfoValue};

/// The largest source read, in bytes (the API's own cap is 256 KiB).
pub const MAX_SOURCE: usize = 1 << 20;

/// The longest handle (`INFO.name`).
pub const MAX_NAME: usize = 48;

/// Whether `name` is a script's handle (`INFO.name`): lowercase letters,
/// digits and `_`, starting with a letter, at most [`MAX_NAME`] -- the
/// rule a variation's name always had, every kind's now (it is the name
/// a variation is called by, and the one a script is published under).
pub fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(format!("`{name}` is not a script name: lowercase letters, digits and `_`, starting with a letter, at most {MAX_NAME}"))
    }
}

/// Why a source could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Larger than [`MAX_SOURCE`].
    TooLong,
    /// A string, character or comment left open, from the line given.
    Unterminated { what: &'static str, line: usize },
    /// Brackets that do not pair, at the line given.
    Unbalanced { line: usize },
    /// Brackets nested deeper than the reader goes, at the line given.
    TooDeep { line: usize },
    /// An `INFO` edit (`set_info`) that would not read back as asked.
    Unwritable,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::TooLong => write!(f, "the source is longer than {MAX_SOURCE} bytes"),
            Problem::Unterminated { what, line } => write!(f, "line {line}: a {what} is left open"),
            Problem::Unbalanced { line } => write!(f, "line {line}: brackets that do not pair"),
            Problem::TooDeep { line } => write!(f, "line {line}: brackets nested too deep"),
            Problem::Unwritable => write!(f, "the INFO field could not be written so that it reads back"),
        }
    }
}

impl std::error::Error for Problem {}

/// A literal value: a constant, a list or map of them, or `Other` for an
/// expression (`complex(0.0, 0.0)`, `"a" + "b"`), which is not metadata.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    /// A number as written.
    Num(String),
    Bool(bool),
    List(Vec<Value>),
    /// Its entries in the order written.
    Map(Vec<(String, Value)>),
    Other,
}

impl Value {
    /// A map's entry `key`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// A label as written: one text for every language, or a text per locale
/// (`#{ en: "Spiral", ja: "螺旋" }`). `("", text)` is the plain form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Label(pub Vec<(String, String)>);

impl Label {
    /// A string, or a map of strings; `None` for anything else.
    pub fn of(v: &Value) -> Option<Label> {
        match v {
            Value::Str(s) if s.is_empty() => Some(Label::default()),
            Value::Str(s) => Some(Label(vec![(String::new(), s.clone())])),
            Value::Map(entries) => {
                let mut out = Vec::new();
                for (k, x) in entries {
                    out.push((k.clone(), x.as_str()?.to_string()));
                }
                Some(Label(out))
            }
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|(_, t)| t.is_empty())
    }

    /// The text for `locale`: that locale, its language, the plain text,
    /// English, then the first written (the app's `scripted::Label`).
    pub fn resolve_in(&self, locale: &str) -> String {
        let language = |l: &str| l.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
        let wanted = language(locale);
        let find = |pred: &dyn Fn(&str) -> bool| self.0.iter().find(|(l, _)| pred(l)).map(|(_, t)| t.clone());
        find(&|l| l.eq_ignore_ascii_case(locale))
            .or_else(|| find(&|l| !l.is_empty() && language(l) == wanted))
            .or_else(|| find(&|l| l.is_empty()))
            .or_else(|| find(&|l| language(l) == "en"))
            .or_else(|| self.0.first().map(|(_, t)| t.clone()))
            .unwrap_or_default()
    }
}

/// What a script is, by its source. The wire spellings are the API's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Generator,
    Modifier,
    Library,
    Formula,
    Coloring,
    Solid,
    Field,
    FieldColoring,
    Variation,
    Effect,
    SimModel,
    SimColoring,
    Track,
}

impl Kind {
    pub fn wire(self) -> &'static str {
        match self {
            Kind::Generator => "generator",
            Kind::Modifier => "modifier",
            Kind::Library => "library",
            Kind::Formula => "formula",
            Kind::Coloring => "coloring",
            Kind::Solid => "solid",
            Kind::Field => "field",
            Kind::FieldColoring => "field_coloring",
            Kind::Variation => "variation",
            Kind::Effect => "effect",
            Kind::SimModel => "sim_model",
            Kind::SimColoring => "sim_coloring",
            Kind::Track => "track",
        }
    }

    /// Run on the CPU (the script module), without an `INFO` id.
    pub fn is_cpu(self) -> bool {
        matches!(self, Kind::Generator | Kind::Modifier | Kind::Library)
    }

    /// A `script()` call's kind, as the script module reads it.
    pub fn of_script_call(kind: &str) -> Option<Kind> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "generator" | "generate" | "gen" => Some(Kind::Generator),
            "modifier" | "modify" | "mod" => Some(Kind::Modifier),
            "library" | "lib" => Some(Kind::Library),
            _ => None,
        }
    }

    /// A GPU script's kind by the functions it defines (the app's
    /// `lang::rhai::kind_of`, which calls this): a track by `TARGETS` and
    /// `fn value`, first -- a stateful one has `start` and `step` as a
    /// formula does.
    pub fn of_functions(functions: &[String], has_targets: bool) -> Option<Kind> {
        let has = |n: &str| functions.iter().any(|f| f == n);
        if has_targets && has("value") {
            return Some(Kind::Track);
        }
        Kind::of_entry_functions(functions)
    }

    /// A GPU entry's kind by its functions, a track not considered.
    pub fn of_entry_functions(functions: &[String]) -> Option<Kind> {
        let has = |n: &str| functions.iter().any(|f| f == n);
        if has("effect") {
            Some(Kind::Effect)
        } else if has("cell_color") {
            Some(Kind::SimColoring)
        } else if has("cell_step") {
            Some(Kind::SimModel)
        } else if has("variation") || has("variation3") {
            Some(Kind::Variation)
        } else if has("term") {
            Some(Kind::Field)
        } else if has("shade") {
            Some(Kind::FieldColoring)
        } else if has("distance") {
            Some(Kind::Solid)
        } else if has("finish") {
            Some(Kind::Coloring)
        } else if has("escaped") || has("step") {
            Some(Kind::Formula)
        } else {
            None
        }
    }
}

/// What a script says about itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    /// By its `script()` call (CPU), else its functions; `None` when
    /// neither says.
    pub kind: Option<Kind>,
    /// `INFO.id`.
    pub id: Option<String>,
    /// `INFO.name`: the handle.
    pub name: Option<String>,
    /// `INFO.title`, else a CPU script's `script("Name")`.
    pub title: Option<Label>,
    /// `INFO.description`, else the prose it opens with: a GPU script's
    /// `///` block, a CPU script's header comment (summary and body).
    pub description: Option<Label>,
    /// `INFO.authors` (a list) or `INFO.author`, else a GPU script's doc
    /// block `# Authors`.
    pub authors: Vec<String>,
    /// `INFO.category`.
    pub category: Option<String>,
    /// A CPU script's `script()` call's name, as written.
    pub script_name: Option<String>,
    /// A CPU script's `script()` flags, as written.
    pub flags: Vec<String>,
    /// The whole `INFO` map, for what else a reader wants of it.
    pub info: Option<Value>,
    /// The functions defined at the top level, by name.
    pub functions: Vec<String>,
    /// Whether it has a top-level `TARGETS` constant (a track's).
    pub has_targets: bool,
}

/// Read what `source` says about itself.
pub fn read(source: &str) -> Result<Meta, Problem> {
    if source.len() > MAX_SOURCE {
        return Err(Problem::TooLong);
    }
    let tokens = lex::tokens(source)?;
    let top = scan::top_level(&tokens)?;
    let info = top.info;
    let field = |k: &str| info.as_ref().and_then(|i| i.get(k));
    let string = |k: &str| field(k).and_then(Value::as_str).map(str::to_string);

    let cpu = top.script.as_ref().and_then(|(_, kind, _)| Kind::of_script_call(kind));
    let kind = cpu.or_else(|| Kind::of_functions(&top.functions, top.has_targets));

    let mut title = field("title").and_then(Label::of).filter(|l| !l.is_empty());
    if title.is_none() {
        if let Some((name, _, _)) = &top.script {
            title = Label::of(&Value::Str(name.clone())).filter(|l| !l.is_empty());
        }
    }

    let mut description = field("description").and_then(Label::of).filter(|l| !l.is_empty());
    let mut authors: Vec<String> = match (field("authors"), field("author")) {
        (Some(Value::List(items)), _) => items.iter().filter_map(Value::as_str).filter(|a| !a.is_empty()).map(str::to_string).collect(),
        (_, Some(Value::Str(a))) if !a.is_empty() => vec![a.clone()],
        _ => Vec::new(),
    };
    if kind.is_some_and(Kind::is_cpu) {
        if description.is_none() {
            let text = doc::header(source).markdown();
            description = Label::of(&Value::Str(text)).filter(|l| !l.is_empty());
        }
    } else if let Some(block) = doc::leading_block(source) {
        if description.is_none() && !block.description.is_empty() {
            description = Some(Label(vec![(String::new(), block.description)]));
        }
        if authors.is_empty() {
            authors = block.authors;
        }
    }

    let flags = top
        .script
        .as_ref()
        .and_then(|(_, _, rest)| match rest.first() {
            Some(Value::List(items)) => Some(items.iter().filter_map(Value::as_str).map(str::to_string).collect()),
            _ => None,
        })
        .unwrap_or_default();

    Ok(Meta {
        kind,
        id: string("id"),
        name: string("name"),
        title,
        description,
        authors,
        category: string("category"),
        script_name: top.script.as_ref().filter(|_| cpu.is_some()).map(|(name, _, _)| name.clone()),
        flags,
        info,
        functions: top.functions,
        has_targets: top.has_targets,
    })
}

#[cfg(test)]
mod tests;
