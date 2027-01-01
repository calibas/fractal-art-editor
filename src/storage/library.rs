//! One library over the user's two stores (docs/archive/projects/rhai-plugins.md,
//! P3): the CPU scripts (`scripts/`, [`crate::script::store`]) and the
//! GPU formulas, colourings, variations, solids and effects
//! (`formulas/`, [`crate::storage::formula_store`]), with what ships of
//! each. The two folders stay -- UF files live in `formulas/` -- and each
//! store keeps its own file rules; what is one is what a person reads of
//! an entry, its link record ([`crate::storage::links`]) and the scan.

use crate::storage::links::Link;

/// Which store an entry is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Store {
    /// The CPU scripts: generators, modifiers, libraries.
    Scripts,
    /// The GPU language's files: Rhai, UF, Fractint.
    Formulas,
}

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Generator,
    Modifier,
    ScriptLibrary,
    Formula,
    Coloring,
    Variation,
    Solid,
    Effect,
    /// A simulation's colouring (P4).
    SimColoring,
    /// A simulation's model (P4).
    SimModel,
    /// A mode B field, and a field's colouring
    /// (docs/archive/projects/rhai-solids-fields.md).
    Field,
    FieldColoring,
    /// An animation track (docs/archive/projects/rhai-tracks.md).
    Track,
    /// An Ultra Fractal or Fractint file: many entries, of its kind.
    UfFormulas,
    UfColorings,
    Fractint,
    /// A file whose kind could not be read (it does not parse).
    Unknown,
}

impl Kind {
    /// A GPU Rhai entry that can be a plug-in (`storage::links::Link::plugin`).
    pub fn can_be_plugin(self) -> bool {
        matches!(self, Kind::Variation | Kind::Effect | Kind::Formula | Kind::Coloring | Kind::Solid | Kind::SimColoring | Kind::SimModel | Kind::Field | Kind::FieldColoring | Kind::Track)
    }
}

impl Kind {
    /// What the server's scripts resource calls it (ffapi's `script_kind`,
    /// the app's spellings: docs/archive/projects/rhai-scripts-online.md, decision
    /// 1). `None` for what is not published: a UF or Fractint file, one
    /// whose kind could not be read.
    pub fn wire(self) -> Option<&'static str> {
        Some(match self {
            Kind::Generator => "generator",
            Kind::Modifier => "modifier",
            Kind::ScriptLibrary => "library",
            Kind::Formula => "formula",
            Kind::Coloring => "coloring",
            Kind::Variation => "variation",
            Kind::Solid => "solid",
            Kind::Effect => "effect",
            Kind::SimColoring => "sim_coloring",
            Kind::SimModel => "sim_model",
            Kind::Field => "field",
            Kind::FieldColoring => "field_coloring",
            Kind::Track => "track",
            Kind::UfFormulas | Kind::UfColorings | Kind::Fractint | Kind::Unknown => return None,
        })
    }

    /// The kind the server names `wire`; `None` for one this build does
    /// not know (a newer server's).
    pub fn from_wire(wire: &str) -> Option<Kind> {
        ALL_PUBLISHED.iter().copied().find(|k| k.wire() == Some(wire))
    }

    /// A kind the formula library holds: one Rhai entry, published under
    /// its own `INFO.id`. The rest are the CPU scripts.
    pub fn is_entry(self) -> bool {
        self.can_be_plugin()
    }
}

/// Every kind the scripts resource stores, in the order a kind filter
/// offers them.
pub const ALL_PUBLISHED: &[Kind] = &[
    Kind::Generator,
    Kind::Modifier,
    Kind::ScriptLibrary,
    Kind::Formula,
    Kind::Coloring,
    Kind::Solid,
    Kind::Field,
    Kind::FieldColoring,
    Kind::Variation,
    Kind::Effect,
    Kind::SimModel,
    Kind::SimColoring,
    Kind::Track,
];

/// What a Rhai file of the formula store holds, by its functions
/// ([`crate::lang::rhai::kind_of`]), a track by its shape.
pub fn rhai_kind(source: &str) -> Kind {
    use crate::lang::{rhai, EntryKind};
    // A track first: a stateful one has `start` and `step` as a formula
    // does, but only a track declares `TARGETS` and a `value` function.
    if crate::animation::script::looks_like_track(source) {
        return Kind::Track;
    }
    match rhai::kind_of(source) {
        Some(EntryKind::Formula) => Kind::Formula,
        Some(EntryKind::Coloring) => Kind::Coloring,
        Some(EntryKind::Transform) => Kind::Variation,
        Some(EntryKind::Solid) => Kind::Solid,
        Some(EntryKind::Effect) => Kind::Effect,
        Some(EntryKind::SimColoring) => Kind::SimColoring,
        Some(EntryKind::SimModel) => Kind::SimModel,
        Some(EntryKind::Field) => Kind::Field,
        Some(EntryKind::FieldColoring) => Kind::FieldColoring,
        None => Kind::Unknown,
    }
}

/// Where an entry came from (design rule 7's namespaces, D6): the one
/// origin model every kind shares.
pub use crate::provenance::Origin;

/// One file of the library, as a person reads it.
#[derive(Debug, Clone)]
pub struct Entry {
    pub store: Store,
    /// Its file name in the store (a script's stem with `.rhai`), or a
    /// shipped one's name.
    pub file: String,
    pub kind: Kind,
    /// In the current language; the file's name when it declares none.
    pub title: String,
    pub description: String,
    pub author: String,
    /// `INFO.id`, when it has one.
    pub id: Option<String>,
    /// The first 8 hex of the source's SHA-256 (`scripted::version_of`).
    pub version: String,
    pub origin: Origin,
    pub link: Link,
    pub source: String,
}

/// Every entry of both stores, the shipped ones first, each group by
/// title.
pub fn scan() -> Vec<Entry> {
    let mut out = Vec::new();
    for (name, source) in crate::script::library::EMBEDDED {
        out.push(script_entry(name, source, Origin::Builtin, Link::default()));
    }
    for (name, source) in crate::storage::formula_store::EXAMPLES {
        out.push(formula_entry(name, source, Origin::Builtin, Link::default()));
    }
    for (name, source) in crate::effects::custom::BUILTIN_TWINS {
        out.push(formula_entry(&format!("{name}.rhai"), source, Origin::Builtin, Link::default()));
    }
    for (name, source) in crate::sim::custom::SHIPPED.iter().chain(crate::sim::custom::SHIPPED_MODELS) {
        out.push(formula_entry(&format!("sim-{name}.rhai"), source, Origin::Builtin, Link::default()));
    }
    let script_links = crate::script::store::load_links();
    for (stem, source) in crate::script::store::list() {
        let link = script_links.get(&stem).cloned().unwrap_or_default();
        out.push(script_entry(&format!("{stem}.rhai"), &source, origin_of_link(&link), link));
    }
    let formula_links = crate::storage::formula_store::links();
    for file in crate::storage::formula_store::list() {
        let Some(source) = crate::storage::formula_store::load(&file) else { continue };
        let link = formula_links.get(&file).cloned().unwrap_or_default();
        out.push(formula_entry(&file, &source, origin_of_link(&link), link));
    }
    out.sort_by_key(|e| (e.origin != Origin::Builtin, e.store == Store::Formulas, e.title.to_lowercase()));
    out
}

/// What a list shows after an entry's title -- the Scripts panel's and
/// the Formula Editor's alike (P3, step 4): the origin's mark
/// ([`Origin::mark`]).
pub fn marks(origin: Origin) -> String {
    origin.mark().to_string()
}

/// A stored file's origin, from its link.
pub fn origin_of_link(link: &Link) -> Origin {
    if link.from_others {
        Origin::Api
    } else {
        Origin::Local
    }
}

fn version(source: &str) -> String {
    crate::scripted::version_of(source)[..8].to_string()
}

fn stem(file: &str) -> String {
    file.rsplit_once('.').map_or(file, |(s, _)| s).to_string()
}

/// A CPU script, read from its `script("Name", "kind")` declaration by
/// parsing alone: running each script to learn it costs ~5 ms
/// (`script::library::discover`), which a scan of the library must not.
fn script_entry(file: &str, source: &str, origin: Origin, link: Link) -> Entry {
    let (name, kind) = crate::script::library::declared(source).unwrap_or_else(|| (String::new(), crate::script::ScriptKind::Generator));
    let kind = match kind {
        crate::script::ScriptKind::Generator => Kind::Generator,
        crate::script::ScriptKind::Modifier => Kind::Modifier,
        crate::script::ScriptKind::Library => Kind::ScriptLibrary,
    };
    // What it says about itself (`script_meta`, the API's reader): an
    // `INFO` of its own wins over its `script()` call.
    let said = script_meta::read(source).ok().unwrap_or_default();
    let info = |k: &str| said.info.as_ref().and_then(|i| i.get(k)).and_then(script_meta::Label::of).map(|l| crate::scripted::Label::locales(l.0).resolve()).filter(|t| !t.is_empty());
    Entry {
        store: Store::Scripts,
        file: file.to_string(),
        kind,
        title: info("title").unwrap_or(if name.is_empty() { stem(file) } else { name }),
        // `INFO.description`, else the header comment's first paragraph,
        // as the Scripts panel shows it (`script::parse_doc`).
        description: info("description").unwrap_or_else(|| crate::script::parse_doc(source).summary),
        author: said.authors.join(", "),
        id: None,
        version: version(source),
        origin,
        link,
        source: source.to_string(),
    }
}

/// A shipped Rhai file the stores do not list (a built-in's escape twin,
/// `escape::twins`), read as a formula store file is.
pub fn shipped_entry(file: &str, source: &str) -> Entry {
    formula_entry(file, source, Origin::Builtin, Link::default())
}

/// A formula store file: a Rhai one read for its kind and `INFO`, a UF or
/// Fractint one by its extension.
fn formula_entry(file: &str, source: &str, origin: Origin, link: Link) -> Entry {
    use crate::storage::formula_store::{is_coloring_file, is_fractint, is_rhai};
    let mut e = Entry {
        store: Store::Formulas,
        file: file.to_string(),
        kind: Kind::Unknown,
        title: stem(file),
        description: String::new(),
        author: String::new(),
        id: None,
        version: version(source),
        origin,
        link,
        source: source.to_string(),
    };
    if !is_rhai(file) {
        e.kind = if is_fractint(file) {
            Kind::Fractint
        } else if is_coloring_file(file) {
            Kind::UfColorings
        } else {
            Kind::UfFormulas
        };
        return e;
    }
    use crate::lang::rhai;
    e.kind = rhai_kind(source);
    if let Some(labels) = rhai::source_labels(source) {
        let title = labels.title.resolve();
        if !title.is_empty() {
            e.title = title;
        }
        e.description = labels.description.resolve();
        e.author = labels.author;
    }
    e.id = rhai::info_string(source, "id");
    e
}

// ============================================================================
// Compiled files (docs/archive/projects/one-list.md; once the plug-ins, P3 step 2)
// ============================================================================

/// A GPU Rhai file of the formula store -- a shipped example or a file of
/// the user's -- compiled: registered in its kind's registry, its source as
/// a config carries it. Every usable file is compiled when a list first
/// needs it (L1: there is no plug-in flag; any file of a pickable kind is
/// offered), once per version.
#[derive(Debug, Clone)]
pub struct Plugin {
    pub kind: Kind,
    /// Its file in the formula store (a shipped example's name, when
    /// `shipped`).
    pub file: String,
    /// A shipped example, not a file of the user's.
    pub shipped: bool,
    pub title: String,
    /// What it registered as, which a config names: a variation's or an
    /// effect's key, an escape slot's name.
    pub key: String,
    /// Its source as a config carries it, under `key`: choosing it from a
    /// list puts this in the config, as the Formula Editor's Use does.
    pub carried: crate::config::escape::CustomSource,
}

fn registered() -> &'static std::sync::RwLock<Vec<Plugin>> {
    static P: std::sync::OnceLock<std::sync::RwLock<Vec<Plugin>>> = std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

/// What each `(shipped, file, version)` compiled to, a failure included,
/// so neither is repeated every frame.
type CompileCache = std::collections::HashMap<(bool, String, String), Result<Plugin, String>>;

fn compiled_cache() -> &'static std::sync::Mutex<CompileCache> {
    static C: std::sync::OnceLock<std::sync::Mutex<CompileCache>> = std::sync::OnceLock::new();
    C.get_or_init(Default::default)
}

/// The files compiled this session, in the order they compiled.
pub fn plugins() -> Vec<Plugin> {
    registered().read().map(|p| p.clone()).unwrap_or_default()
}

/// The files of a kind compiled this session.
pub fn plugins_of(kind: Kind) -> Vec<Plugin> {
    plugins().into_iter().filter(|p| p.kind == kind).collect()
}

/// Whether `key` was registered by compiling a file (what a list offers as
/// that file, not as the registry's own entry).
pub fn is_file_key(key: &str) -> bool {
    registered().read().is_ok_and(|all| all.iter().any(|p| p.key == key))
}

/// A file compiled: from the cache by `(shipped, file, version)`, or
/// compiled now from `source()` and kept, a failure too. A file that
/// needs an id of its own to register (an effect, a variation without a
/// name) gets one derived from its name -- the same every session --
/// without the file being rewritten.
/// What [`compile_file`] made of a file at a version, if it was asked
/// already: never compiles (so it never takes a registry's lock).
pub fn compiled_cached(file: &str, shipped: bool, version: &str) -> Option<Result<Plugin, String>> {
    let key = (shipped, file.to_string(), version.to_string());
    compiled_cache().lock().ok()?.get(&key).cloned()
}

pub fn compile_file(file: &str, shipped: bool, version: &str, source: impl FnOnce() -> Option<String>) -> Result<Plugin, String> {
    let key = (shipped, file.to_string(), version.to_string());
    if let Some(done) = compiled_cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        return done;
    }
    let result = source().ok_or_else(|| format!("`{file}` could not be read")).and_then(|text| {
        let needs_id = match rhai_kind(&text) {
            Kind::Variation => crate::variations::custom::needs_id(&text),
            Kind::Effect => crate::api::entries::needs_id(&text),
            _ => false,
        };
        let text = if needs_id {
            let owner = if shipped { "shipped" } else { "own" };
            crate::lang::rhai::with_own_id(&text, &crate::scripted::derived_id(&format!("{owner}:{file}")))
        } else {
            text
        };
        let mut plugin = prepare_plugin(file, &text)?;
        plugin.shipped = shipped;
        Ok(plugin)
    });
    if let Ok(plugin) = &result {
        if let Ok(mut all) = registered().write() {
            all.retain(|p| !(p.file == plugin.file && p.shipped == plugin.shipped));
            all.push(plugin.clone());
        }
    }
    if let Ok(mut cache) = compiled_cache().lock() {
        cache.insert(key, result.clone());
    }
    result
}

/// What a file makes -- registered in its kind's registry, its source as a
/// config carries it -- without keeping it: the Catalog's preview of a file
/// goes through [`compile_file`] instead, which keeps it.
pub fn prepare_plugin(file: &str, source: &str) -> Result<Plugin, String> {
    let entry = formula_entry(file, source, Origin::Local, Link::default());
    if !entry.kind.can_be_plugin() {
        return Err("only a Rhai variation, effect, formula, coloring, solid or track can be used from a list".to_string());
    }
    let (key, carried) = register_kind(entry.kind, &entry.title, source)?;
    Ok(Plugin { kind: entry.kind, file: file.to_string(), shipped: false, title: entry.title, key, carried })
}

/// Forget what a file of the user's compiled to (it was renamed, edited or
/// deleted). What it registered stays registered until the app restarts --
/// a config may already be using it -- but the lists no longer offer it.
pub fn forget(file: &str) {
    if let Ok(mut all) = registered().write() {
        all.retain(|p| !(p.file == file && !p.shipped));
    }
    if let Ok(mut cache) = compiled_cache().lock() {
        cache.retain(|(shipped, f, _), _| *shipped || f != file);
    }
}

/// A Rhai file's parameters as its kind takes them -- what the app draws
/// for it once it is used -- read without registering anything: a GPU
/// kind's from its compiled program (`ir::Program::param_defs`, a complex
/// parameter split in two as the kind splits it: `c.re`, `c.im`; a
/// variation's `c_re`), a track's `PARAMS`, a CPU script's declarations
/// (collected, not run). What a published script carries as `parameters`
/// (`params::api_json` each; `curated::manifest`, the Scripts panel's
/// upload). A library declares none.
pub fn param_defs(kind: Kind, source: &str) -> Result<Vec<crate::params::ParamDef>, String> {
    use crate::lang::EntryKind;
    let entry = match kind {
        Kind::Generator | Kind::Modifier => return crate::script::headless::param_defs(source),
        Kind::Track => return crate::animation::script::declare(source).map(|d| d.params),
        Kind::Formula => EntryKind::Formula,
        Kind::Coloring => EntryKind::Coloring,
        Kind::Variation => EntryKind::Transform,
        Kind::Solid => EntryKind::Solid,
        Kind::Effect => EntryKind::Effect,
        Kind::SimColoring => EntryKind::SimColoring,
        Kind::SimModel => EntryKind::SimModel,
        Kind::Field => EntryKind::Field,
        Kind::FieldColoring => EntryKind::FieldColoring,
        Kind::ScriptLibrary | Kind::UfFormulas | Kind::UfColorings | Kind::Fractint | Kind::Unknown => return Ok(Vec::new()),
    };
    let src = crate::config::escape::CustomSource {
        dialect: crate::config::escape::CustomDialect::Rhai,
        entry: String::new(),
        source: source.to_string(),
        variations: Vec::new(),
    };
    let program = crate::escape::custom::check_entry(entry, &src).map_err(|d| {
        d.iter()
            .find(|x| x.severity == crate::lang::Severity::Error)
            .map(|x| x.render(source))
            .unwrap_or_else(|| "it does not compile".to_string())
    })?;
    program_params(kind, &program, source)
}

/// A GPU kind's parameters from its checked program, as [`param_defs`]
/// reads them.
fn program_params(kind: Kind, program: &crate::lang::ir::Program, source: &str) -> Result<Vec<crate::params::ParamDef>, String> {
    use crate::lang::ir::ComplexParams;
    match kind {
        Kind::Variation => crate::variations::custom::param_defs(program, source),
        Kind::Effect | Kind::SimModel | Kind::SimColoring => program.param_defs(ComplexParams::Refuse("its parameters are real")),
        _ => program.param_defs(ComplexParams::Split(".")),
    }
}

/// [`param_defs`] as the API spells a script's `parameters`: each in the
/// variations' and effects' shape (`params::api_json`), with a text's or
/// a colour's default as itself (a string, `[r, g, b]`), which the
/// float-only shape cannot hold.
pub fn api_parameters(kind: Kind, source: &str) -> Result<Vec<serde_json::Value>, String> {
    Ok(param_defs(kind, source)?.iter().map(api_parameter).collect())
}

/// One parameter of [`api_parameters`].
pub fn api_parameter(d: &crate::params::ParamDef) -> serde_json::Value {
    use crate::params::ParamKind;
    let mut v = crate::params::api_json(d);
    match &d.kind {
        ParamKind::Text { default, .. } => v["default_value"] = default.to_string().into(),
        ParamKind::Color { default } => v["default_value"] = serde_json::json!(default),
        _ => {}
    }
    v
}

/// One thing a [`check`] found wrong, where in the source when it is
/// known (1-based), and at which stage: `"kind"` (the source is another
/// kind than the one asked for), `"check"` (the language: parsing, names,
/// types), `"build"` (the kind's own compile: a variation's, an effect's
/// or a simulation's module, a solid's walk, a colouring that colours
/// nothing).
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
    pub stage: &'static str,
}

impl Problem {
    fn at(source: &str, d: &crate::lang::Diag, stage: &'static str) -> Self {
        let (line, column) = crate::lang::line_col(source, d.span.start);
        Problem { line: Some(line), column: Some(column), message: d.message.clone(), stage }
    }

    /// From a message the compilers render as `line:col: error: text`, or
    /// a plain one.
    fn rendered(message: &str, stage: &'static str) -> Self {
        let parsed = (|| {
            let (line, rest) = message.split_once(':')?;
            let (column, rest) = rest.split_once(':')?;
            let text = rest.trim_start().strip_prefix("error:").unwrap_or(rest).trim_start();
            Some((line.trim().parse().ok()?, column.trim().parse().ok()?, text.to_string()))
        })();
        match parsed {
            Some((line, column, text)) => Problem { line: Some(line), column: Some(column), message: text, stage },
            None => Problem { line: None, column: None, message: message.to_string(), stage },
        }
    }

    /// As the Formula Editor lists it: `line:col: error: text`, or the
    /// text alone without a position.
    pub fn render(&self) -> String {
        let what = if self.stage == "lint" { "warning" } else { "error" };
        match (self.line, self.column) {
            (Some(l), Some(c)) => format!("{l}:{c}: {what}: {}", self.message),
            _ => self.message.clone(),
        }
    }
}

/// What [`check`] found: the source's kind (as asked for, else as read),
/// its title, its problems, and -- when there are none -- its parameters
/// as a published script carries them ([`api_parameters`]).
#[derive(Debug, Clone)]
pub struct Checked {
    pub kind: Kind,
    pub title: Option<String>,
    pub errors: Vec<Problem>,
    /// What compiles but may not mean what it says: operators mixed
    /// without parentheses whose Rhai precedence is not C's
    /// (`lang::rhai::operator_mixes`), a loop past the cap on its turns
    /// (`lang::long_loops`). Never a reason to refuse.
    pub warnings: Vec<Problem>,
    pub parameters: Vec<serde_json::Value>,
    /// An effect's stage, `density` or `color` ([`effect_category`]),
    /// which the API stores with the script; `None` for another kind.
    pub category: Option<&'static str>,
    /// What the source says about itself ([`meta_json`]); `None` when the
    /// metadata reader cannot read it.
    pub meta: Option<serde_json::Value>,
}

/// An effect source's stage as the API spells it: `density` when its
/// `INFO.category` says so, else `color` -- as the app registers it
/// (`effects::custom::compile`).
pub fn effect_category(source: &str) -> &'static str {
    if crate::lang::rhai::info_string(source, "category").as_deref() == Some("density") {
        "density"
    } else {
        "color"
    }
}

impl Checked {
    /// The report as JSON, the gallery modules' `compile()`:
    /// `{ ok, kind, title, errors: [{ line, column, message, stage }],
    /// warnings: [{ line, column, message, stage }], parameters: [...],
    /// category?, meta? }` -- `category`
    /// an effect's, to send with it when it is saved; `meta` what the
    /// source says about itself ([`meta_json`]), what a page shows and
    /// edits (`set_info_json`) and the API reads from the source itself.
    pub fn to_json(&self) -> serde_json::Value {
        let mut v = serde_json::json!({
            "ok": self.errors.is_empty(),
            "kind": self.kind.wire(),
            "title": self.title,
            "errors": self.errors.iter().map(|p| serde_json::json!({
                "line": p.line, "column": p.column, "message": p.message, "stage": p.stage,
            })).collect::<Vec<_>>(),
            "warnings": self.warnings.iter().map(|p| serde_json::json!({
                "line": p.line, "column": p.column, "message": p.message, "stage": p.stage,
            })).collect::<Vec<_>>(),
            "parameters": self.parameters,
        });
        if let Some(c) = self.category {
            v["category"] = c.into();
        }
        if let Some(m) = &self.meta {
            v["meta"] = m.clone();
        }
        v
    }
}

/// What `source` says about itself, read by the metadata reader the API
/// reads uploads with (`script_meta`; docs/projects/script-metadata.md):
/// `{ kind, id, name, title, description, authors, category, flags }`, a
/// label a string or `{ locale: text }`, what it does not say `null` (or
/// empty). `None` when the reader cannot read it.
pub fn meta_json(source: &str) -> Option<serde_json::Value> {
    let m = script_meta::read(source).ok()?;
    let label = |l: &Option<script_meta::Label>| match l {
        None => serde_json::Value::Null,
        Some(l) if l.0.len() == 1 && l.0[0].0.is_empty() => serde_json::Value::String(l.0[0].1.clone()),
        Some(l) => serde_json::Value::Object(l.0.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect()),
    };
    Some(serde_json::json!({
        "kind": m.kind.map(script_meta::Kind::wire),
        "id": m.id,
        "name": m.name,
        "title": label(&m.title),
        "description": label(&m.description),
        "authors": m.authors,
        "category": m.category,
        "flags": m.flags,
    }))
}

/// The `INFO` fields a page edits ([`set_info_json`]).
pub const EDITABLE_INFO: &[&str] = &["name", "title", "description", "authors", "author", "id", "category"];

/// `source` with `INFO.<key>` set to `value` (JSON: a string; a list of
/// strings; an object of locale to string; `null` to remove it), the rest
/// as written (`script_meta::set_info`) -- the gallery modules'
/// `set_info`, for a page's fields that edit the script itself (D4). A
/// handle (`name`) is checked as one.
pub fn set_info_json(source: &str, key: &str, value: &str) -> Result<String, String> {
    use script_meta::InfoValue;
    if !EDITABLE_INFO.contains(&key) {
        return Err(format!("`{key}` is not an INFO field a page edits: {}", EDITABLE_INFO.join(", ")));
    }
    let json: serde_json::Value = serde_json::from_str(value).map_err(|e| format!("the value is not JSON: {e}"))?;
    let strings = |items: &[serde_json::Value]| items.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<String>>>();
    let v = match &json {
        serde_json::Value::Null => None,
        serde_json::Value::String(s) => Some(InfoValue::Str(s.clone())),
        serde_json::Value::Array(items) => Some(InfoValue::List(strings(items).ok_or("a list's items are strings")?)),
        serde_json::Value::Object(map) => Some(InfoValue::Locales(
            map.iter().map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect::<Option<Vec<_>>>().ok_or("a label's texts are strings")?,
        )),
        _ => return Err("the value is a string, a list of strings, an object of locale to string, or null".into()),
    };
    if let (Some(InfoValue::Str(name)), "name") = (&v, key) {
        script_meta::check_name(name)?;
    }
    script_meta::set_info(source, key, v.as_ref()).map_err(|e| e.to_string())
}

/// The CPU scripts' half of a check: a generator's or modifier's
/// parameters collected (not run), a track run once as the editor checks
/// it; its title, when it has one, and its parameters. A check is handed
/// it by a caller that carries the script host ([`script_check`]);
/// without it (`None`) a check needs none of that code -- the renderer
/// module's, which would otherwise carry the script host and the track
/// runner for kinds it never draws.
pub type ScriptCheck = fn(Kind, &str) -> Result<(Option<String>, Vec<crate::params::ParamDef>), String>;

/// [`ScriptCheck`] by the script host and the track runner.
pub fn script_check(kind: Kind, source: &str) -> Result<(Option<String>, Vec<crate::params::ParamDef>), String> {
    match kind {
        Kind::Track => crate::animation::script::try_run(source).map(|d| (Some(d.title), d.params)),
        Kind::Generator | Kind::Modifier => crate::script::headless::param_defs(source).map(|p| (None, p)),
        _ => Ok((None, Vec::new())),
    }
}

/// Check a Rhai source as the Formula Editor checks it before Use: the
/// language, then what its kind builds -- everything short of rendering
/// -- and, when there is nothing wrong, its parameters. `expected` is the
/// kind it is to be (a script's published kind); `None` reads it from the
/// source. Registers nothing, so it can run on every keystroke. A shader
/// the compiler produced that a GPU refuses is not found here (the web
/// build has no WGSL validator): a render reports that.
pub fn check(source: &str, expected: Option<Kind>) -> Checked {
    check_with(source, expected, Some(script_check), true)
}

/// [`check`] without the parameters: what the Formula Editor lists as it
/// is typed in.
pub fn check_only(source: &str, expected: Option<Kind>) -> Checked {
    check_with(source, expected, Some(script_check), false)
}

/// [`check`] for a page, the script module's `compile(kind, source)`:
/// `kind` a published kind's name (`"formula"`, `"field_coloring"`,
/// `"generator"` ... as the API spells them), or empty to read it from
/// the source. The report as JSON ([`Checked::to_json`]); a kind this
/// build does not know is a report too, not an error.
pub fn compile_json(kind: &str, source: &str) -> String {
    compile_json_with(kind, source, Some(script_check))
}

/// [`compile_json`] for the GPU kinds alone, the renderer module's: a
/// generator, modifier or track is the script module's to check, and
/// leaving them out keeps the script host out of the renderer.
pub fn compile_json_gpu(kind: &str, source: &str) -> String {
    compile_json_with(kind, source, None)
}

fn compile_json_with(kind: &str, source: &str, scripts: Option<ScriptCheck>) -> String {
    let expected = match kind.trim() {
        "" => None,
        wire => match Kind::from_wire(wire) {
            Some(k) => Some(k),
            None => {
                let known: Vec<&str> = ALL_PUBLISHED.iter().filter_map(|k| k.wire()).collect();
                return serde_json::json!({
                    "ok": false,
                    "kind": serde_json::Value::Null,
                    "title": serde_json::Value::Null,
                    "errors": [{ "line": null, "column": null, "stage": "kind",
                        "message": format!("no kind `{wire}`: {}", known.join(", ")) }],
                    "warnings": [],
                    "parameters": [],
                })
                .to_string();
            }
        },
    };
    check_with(source, expected, scripts, true).to_json().to_string()
}

/// What the formula language compiles a kind as; `None` for a script of
/// the scene's, a library and a UF file.
fn compiled_as(kind: Kind) -> Option<crate::lang::EntryKind> {
    use crate::lang::EntryKind;
    Some(match kind {
        Kind::Formula => EntryKind::Formula,
        Kind::Coloring => EntryKind::Coloring,
        Kind::Variation => EntryKind::Transform,
        Kind::Solid => EntryKind::Solid,
        Kind::Effect => EntryKind::Effect,
        Kind::SimColoring => EntryKind::SimColoring,
        Kind::SimModel => EntryKind::SimModel,
        Kind::Field => EntryKind::Field,
        Kind::FieldColoring => EntryKind::FieldColoring,
        _ => return None,
    })
}

/// A source's program, in the kind it is compiled as.
fn program_of(entry: crate::lang::EntryKind, source: &str) -> Result<crate::lang::ir::Program, Vec<crate::lang::Diag>> {
    let src = crate::config::escape::CustomSource {
        dialect: crate::config::escape::CustomDialect::Rhai,
        entry: String::new(),
        source: source.to_string(),
        variations: Vec::new(),
    };
    crate::escape::custom::check_entry(entry, &src)
}

/// The loops of a source that ask for more turns than a loop gets
/// (`lang::long_loops`): `program`'s, and those of the other functions of
/// a simulation model and of a multi-pass effect, each a program of its
/// own.
fn long_loops(entry: crate::lang::EntryKind, source: &str, program: &crate::lang::ir::Program) -> Vec<Problem> {
    use crate::lang::{rhai, EntryKind};
    let mut found = program.warnings.clone();
    let mut more = |p: Result<crate::lang::ir::Program, Vec<crate::lang::Diag>>| {
        for d in p.map(|p| p.warnings).unwrap_or_default() {
            if !found.iter().any(|f| f.span == d.span) {
                found.push(d);
            }
        }
    };
    match entry {
        EntryKind::SimModel => {
            let steps = (1..rhai::sim_model_passes(source)).map(rhai::SimFn::Step);
            let agents = (0..rhai::sim_agent_passes(source)).map(rhai::SimFn::Agent);
            for f in [rhai::SimFn::Seed, rhai::SimFn::AgentSeed].into_iter().chain(steps).chain(agents) {
                if rhai::has_function(source, &f.function()) {
                    more(rhai::sim_model(source, f));
                }
            }
        }
        EntryKind::Effect => {
            let passes = rhai::info_json(source, "passes");
            let runs = passes.as_ref().and_then(|p| p.as_array()).into_iter().flatten().filter_map(|p| p.get("run")?.as_str());
            for name in runs.filter(|n| *n != "effect") {
                more(rhai::effect_pass(source, name));
            }
        }
        _ => {}
    }
    found.iter().map(|d| Problem::at(source, d, "lint")).collect()
}

/// What the Rhai a config carries will not do as it is written (its
/// [`long_loops`]), named by its title: said by `generate` and `export`,
/// where no editor shows the warnings of [`check`]. `base` is the config a
/// script started from, whose sources are not the script's.
pub fn config_warnings(config: &crate::config::FractalConfig, base: Option<&crate::config::FractalConfig>) -> Vec<String> {
    use crate::curated::trust;
    let mut sources = trust::sources_in_config(config);
    if sources.is_empty() {
        return Vec::new();
    }
    let held = base.map(trust::sources_in_config).unwrap_or_default();
    sources.retain(|s| !held.contains(s));
    let mut out = Vec::new();
    for s in &sources {
        let Some(entry) = compiled_as(rhai_kind(s)) else { continue };
        let Ok(program) = program_of(entry, s) else { continue };
        out.extend(long_loops(entry, s, &program).iter().map(|p| match p.line {
            Some(line) => format!("`{}`, line {line}: {}", program.name, p.message),
            None => format!("`{}`: {}", program.name, p.message),
        }));
    }
    out
}

/// [`check`], with the CPU scripts' half given or not ([`ScriptCheck`]),
/// and the parameters read or not.
pub fn check_with(source: &str, expected: Option<Kind>, scripts: Option<ScriptCheck>, with_params: bool) -> Checked {
    let read = rhai_kind(source);
    let kind = expected.unwrap_or(read);
    let mut errors = Vec::new();
    let mut parameters = Vec::new();
    let mut title = crate::lang::rhai::title(source);
    let meta = meta_json(source);
    let refuse = |kind: Kind, title: Option<String>, message: String| Checked {
        kind,
        title,
        errors: vec![Problem { line: None, column: None, message, stage: "kind" }],
        warnings: Vec::new(),
        parameters: Vec::new(),
        category: None,
        meta: meta.clone(),
    };
    if read.is_entry() && read != kind {
        let wire = |k: Kind| k.wire().unwrap_or("unknown");
        return refuse(kind, title, format!("this source is a {} by its functions, not a {}", wire(read), wire(kind)));
    }
    let entry = match kind {
        Kind::Formula | Kind::Coloring | Kind::Variation | Kind::Solid | Kind::Effect | Kind::SimColoring | Kind::SimModel | Kind::Field | Kind::FieldColoring => compiled_as(kind),
        Kind::Generator | Kind::Modifier | Kind::Track | Kind::ScriptLibrary => None,
        Kind::UfFormulas | Kind::UfColorings | Kind::Fractint | Kind::Unknown => {
            return refuse(
                kind,
                title,
                "not a Rhai entry this build knows: a formula has `fn step`, a coloring `fn finish`, a variation `fn variation` ...".to_string(),
            );
        }
    };
    let mut warnings: Vec<Problem> = crate::lang::rhai::operator_mixes(source).iter().map(|d| Problem::at(source, d, "lint")).collect();
    if let Some(entry) = entry {
        match program_of(entry, source) {
            Err(diags) => {
                errors.extend(diags.iter().filter(|d| d.severity == crate::lang::Severity::Error).map(|d| Problem::at(source, d, "check")));
            }
            Ok(program) => {
                warnings.extend(long_loops(entry, source, &program));
                title = Some(program.name.clone());
                let built: Result<(), String> = match kind {
                    // A colouring that sets no index draws nothing.
                    Kind::Coloring if !crate::lang::wgsl::colours_anything(&program) => Err(t!("formula_editor.colours_nothing").to_string()),
                    // A transformation becomes a variation, under the id
                    // Use gives it when it needs one.
                    Kind::Variation => {
                        let with_id = if crate::variations::custom::needs_id(source) {
                            crate::lang::rhai::with_own_id(source, &crate::scripted::mint_id())
                        } else {
                            source.to_string()
                        };
                        crate::variations::custom::compile(&with_id).map(|_| ())
                    }
                    Kind::Effect => {
                        let with_id = crate::lang::rhai::with_own_id(source, &crate::scripted::mint_id());
                        crate::effects::custom::compile(&with_id, crate::provenance::Provenance::Local).map(|_| ())
                    }
                    Kind::SimColoring => crate::sim::custom::compile(source, "custom-check").map(|_| ()),
                    Kind::SimModel => crate::sim::custom::compile_model(source, "custom-check").map(|_| ()),
                    Kind::Solid => crate::escape::custom::solid_error(&program, source).map_or(Ok(()), Err),
                    _ => Ok(()),
                };
                if let Err(e) = built {
                    errors.push(Problem::rendered(&e, "build"));
                }
                if with_params && errors.is_empty() {
                    match program_params(kind, &program, source) {
                        Ok(p) => parameters = p.iter().map(api_parameter).collect(),
                        Err(e) => errors.push(Problem::rendered(&e, "build")),
                    }
                }
            }
        }
    } else if kind != Kind::ScriptLibrary {
        // A library declares nothing and runs nothing on its own.
        let Some(scripts) = scripts else {
            return refuse(
                kind,
                title,
                "a generator, modifier or track is checked by the script module's compile(); this one carries the renderer alone".to_string(),
            );
        };
        match scripts(kind, source) {
            Ok((own_title, params)) => {
                if own_title.is_some() {
                    title = own_title;
                }
                if with_params {
                    parameters = params.iter().map(api_parameter).collect();
                }
            }
            Err(e) => errors.push(Problem::rendered(&e, "check")),
        }
    }
    let category = (kind == Kind::Effect).then(|| effect_category(source));
    // A CPU script's title is what it says (`INFO.title`, else its
    // `script("Name")` call): its check reports none.
    if title.is_none() {
        title = script_meta::read(source).ok().and_then(|m| m.title).map(|t| t.resolve_in(&crate::i18n::current_locale())).filter(|t| !t.is_empty());
    }
    Checked { kind, title, errors, warnings, parameters, category, meta }
}

fn register_kind(kind: Kind, title: &str, source: &str) -> Result<(String, crate::config::escape::CustomSource), String> {
    match kind {
        Kind::Variation => {
            let key = crate::variations::custom::register(source)?;
            let mut carried = crate::variations::custom::carried(source).ok_or("it does not name itself")?;
            carried.entry = key.clone();
            Ok((key, carried))
        }
        Kind::Effect => {
            let key = crate::effects::custom::register(source, crate::provenance::Provenance::Local)?;
            let mut carried = crate::effects::custom::carried(source).ok_or("it has no id")?;
            carried.entry = key.clone();
            Ok((key, carried))
        }
        Kind::Formula | Kind::Coloring | Kind::Solid | Kind::Field | Kind::FieldColoring => {
            use crate::config::escape::{CustomDialect, CustomSource};
            use crate::escape::custom;
            use crate::lang::EntryKind;
            let ek = match kind {
                Kind::Formula => EntryKind::Formula,
                Kind::Coloring => EntryKind::Coloring,
                Kind::Field => EntryKind::Field,
                Kind::FieldColoring => EntryKind::FieldColoring,
                _ => EntryKind::Solid,
            };
            let src = custom::with_called_variations(ek, CustomSource { dialect: CustomDialect::Rhai, entry: title.to_string(), source: source.to_string(), variations: Vec::new() });
            let name = custom::name_of(ek, &src);
            custom::compile_as(ek, &src, &name).map_err(|d| d.first().map(|x| x.render(source)).unwrap_or_else(|| "it does not compile".to_string()))?;
            Ok((name, src))
        }
        Kind::SimColoring => {
            let name = crate::sim::custom::register(source)?;
            Ok((name, crate::sim::custom::carried(source)))
        }
        Kind::SimModel => {
            let name = crate::sim::custom::register_model(source)?;
            Ok((name, crate::sim::custom::carried(source)))
        }
        // Nothing to register: the track editor offers it, and adding it
        // puts its source in the animation. Its key is its id, else its
        // title.
        Kind::Track => {
            let declared = crate::animation::script::declare(source)?;
            let key = crate::lang::rhai::info_string(source, "id").unwrap_or_else(|| declared.title.clone());
            use crate::config::escape::{CustomDialect, CustomSource};
            Ok((key, CustomSource { dialect: CustomDialect::Rhai, entry: title.to_string(), source: source.to_string(), variations: Vec::new() }))
        }
        _ => Err("not a kind of plug-in".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A mix of operators is a warning in the report, never an error**
    /// (engine-work-plan.md, C3): the formula compiles, `ok` stays true,
    /// and the warning says where, as the compile report's `warnings`
    /// (the editor and the gallery module's `compile()` alike).
    #[test]
    fn an_operator_mix_is_a_warning() {
        let src = "fn start(pixel, p) { #{ z: pixel, h: 3 } }
fn step(s, p) {
    s.h = s.h + 7 ^ 5;
    s
}
";
        let report: serde_json::Value = serde_json::from_str(&compile_json_gpu("formula", src)).expect("json");
        assert_eq!(report["ok"], true, "{report}");
        let warnings = report["warnings"].as_array().expect("warnings");
        assert_eq!(warnings.len(), 1, "{report}");
        assert_eq!(warnings[0]["line"], 3);
        assert_eq!(warnings[0]["stage"], "lint");
        assert!(warnings[0]["message"].as_str().unwrap().contains("s.h + 7 ^ 5"), "{report}");
        let clean = src.replace("s.h + 7 ^ 5", "s.h + (7 ^ 5)");
        let report: serde_json::Value = serde_json::from_str(&compile_json_gpu("formula", &clean)).expect("json");
        assert_eq!(report["warnings"].as_array().map(Vec::len), Some(0), "{report}");
    }

    /// **A loop past the cap is a warning too**, in the report and for a
    /// config that carries the source, in every function of a kind with
    /// several.
    #[test]
    fn a_loop_past_the_cap_is_a_warning() {
        let src = "const INFO = #{ title: \"Sum\" };
fn start(pixel, p) { #{ z: pixel } }
fn step(s, p) {
    for i in 0..12000 { s.z += 0.001; }
    s
}
";
        let c = check_only(src, None);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
        assert_eq!((c.warnings[0].line, c.warnings[0].stage), (Some(4), "lint"));
        let mut config = crate::config::FractalConfig::default();
        config.escape.custom_formula = Some(crate::config::escape::CustomSource {
            dialect: crate::config::escape::CustomDialect::Rhai,
            entry: "s".into(),
            source: src.into(),
            variations: Vec::new(),
        });
        let said = config_warnings(&config, None);
        assert!(said.len() == 1 && said[0].starts_with("`Sum`, line 4: this loop is written to run 12000 times"), "{said:?}");
        assert!(config_warnings(&config, Some(&config)).is_empty(), "the base's are not the script's");

        let model = "fn cell_step(c, p, ctx) { c }
fn cell_step2(c, p, ctx) {
    let t = 0.0;
    for i in 0..5000 { t += 0.001; }
    vec4(t, c.y, c.z, c.w)
}
";
        let c = check_only(model, None);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert_eq!(c.warnings.iter().map(|w| w.line).collect::<Vec<_>>(), [Some(4)], "{:?}", c.warnings);
    }

    /// The shipped entries are all there, each read: the script starters
    /// by their declarations, the formula examples and the effects by
    /// their kinds and titles.
    /// An animation track reads as one (docs/archive/projects/rhai-tracks.md), and
    /// can be a plug-in, keyed by its id.
    #[test]
    fn a_track_is_a_track() {
        let src = "const INFO = #{ title: \"Turn\", id: \"5b0f8c1e-2d3a-4b5c-8d9e-0f1a2b3c4d5e\" };
const TARGETS = #{ rotation: \"set\" };
fn value(t, p, ctx) { #{ rotation: t } }";
        let e = formula_entry("turn.rhai", src, Origin::Local, Link::default());
        assert_eq!((e.kind, e.title.as_str()), (Kind::Track, "Turn"));
        assert!(Kind::Track.can_be_plugin());
        let (key, carried) = register_kind(Kind::Track, "Turn", src).expect("registers");
        assert_eq!(key, "5b0f8c1e-2d3a-4b5c-8d9e-0f1a2b3c4d5e");
        assert_eq!(carried.source, src);
    }

    /// A stateful track has `start` and `step`, as a formula does: it was
    /// read as a formula (the shipped Springy Zoom and Smoothed Jitter).
    #[test]
    fn a_stateful_track_is_a_track_not_a_formula() {
        for (file, source) in crate::storage::formula_store::EXAMPLES {
            if file.starts_with("track-") {
                assert_eq!(rhai_kind(source), Kind::Track, "{file}");
            }
        }
    }

    #[test]
    fn the_scan_reads_every_shipped_entry() {
        let all = scan();
        let shipped: Vec<&Entry> = all.iter().filter(|e| e.origin == Origin::Builtin).collect();
        let scripts = shipped.iter().filter(|e| e.store == Store::Scripts).count();
        assert_eq!(scripts, crate::script::library::EMBEDDED.len());
        assert!(shipped.iter().filter(|e| e.store == Store::Scripts).all(|e| e.kind != Kind::Unknown && !e.title.is_empty()));
        let basic = shipped.iter().find(|e| e.file == "basic_random.rhai").expect("a starter");
        assert_eq!((basic.kind, basic.title.as_str()), (Kind::Generator, "Basic Random"));
        let vignette = shipped.iter().find(|e| e.file == "vignette.rhai" && e.kind == Kind::Effect).expect("the effect");
        assert_eq!((vignette.title.as_str(), vignette.id.as_deref()), ("Vignette", Some("vignette")));
        assert_eq!(vignette.version.len(), 8);
        assert!(shipped.iter().any(|e| e.kind == Kind::Formula), "the formula examples");
    }

    /// Both lists mark an entry alike: whose it is.
    #[test]
    fn the_marks_say_whose_it_is() {
        assert_eq!(marks(Origin::Builtin), "");
        assert_eq!(marks(Origin::Local), " *");
        assert_eq!(marks(Origin::Api), " ↓");
    }

    /// A formula store file's link: set, read back, cleared by deleting the
    /// file, so a name reused later inherits nothing. Against the real
    /// store, as the script store's tests are, and cleaned up.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_formula_files_link_goes_with_it() {
        use crate::storage::formula_store as store;
        let file = store::save("__library link test__.rhai", "fn variation(z, p) { z }\n").expect("save");
        let cloud = Some("link-test-cloud".to_string());
        store::set_link(&file, Link { cloud_id: cloud.clone(), ..Default::default() }).expect("link");
        assert!(store::link_of(&file).is_some_and(|l| l.cloud_id == cloud));
        assert!(scan().iter().any(|e| e.file == file && e.origin == Origin::Local && e.link.cloud_id == cloud), "the scan reads it");
        store::delete(&file).expect("delete");
        assert!(store::link_of(&file).is_none(), "deleting the file forgets its link");
        // An empty link is no entry at all.
        let file = store::save("__library link test__.rhai", "x").expect("save");
        store::set_link(&file, Link::default()).expect("link");
        assert!(!store::links().contains_key(&file));
        store::delete(&file).expect("delete");
    }

    /// An effect file compiles under its key, its source carried under it,
    /// and is offered; the second ask is the cache's (the source is not read
    /// again); forgetting stops the offer; a file of no list's kind is
    /// refused (docs/archive/projects/one-list.md).
    #[test]
    fn an_effect_file_compiles_once_and_is_offered() {
        let src = "const INFO = #{ title: \"Tint test\", id: \"1d2e3f4a-5b6c-4d7e-8f9a-0b1c2d3e4f5a\" };\nfn effect(c, p) { c }\n";
        let p = compile_file("__tint test__.rhai", false, "v1", || Some(src.to_string())).expect("compiles");
        assert_eq!(p.kind, Kind::Effect);
        assert!(crate::effects::global_effect_registry().get(&p.key).is_some_and(|i| i.provenance == crate::provenance::Provenance::Local));
        assert_eq!(p.carried.entry, p.key);
        assert!(plugins_of(Kind::Effect).iter().any(|q| q.file == p.file));
        assert!(is_file_key(&p.key));
        let again = compile_file("__tint test__.rhai", false, "v1", || None).expect("from the cache");
        assert_eq!(again.key, p.key);
        forget(&p.file);
        assert!(!plugins_of(Kind::Effect).iter().any(|q| q.file == p.file));
        crate::effects::global_effect_registry_mut().remove_by_name(&p.key);
        assert!(compile_file("__lib__.rhai", false, "v1", || Some("script(\"x\", \"generator\");\n".to_string())).is_err());
    }

    /// An effect file with no id of its own compiles under one derived
    /// from its name -- the same every time -- and the file is not
    /// rewritten (it was, by the plug-in flag).
    #[test]
    fn a_file_without_an_id_compiles_under_a_derived_one() {
        let src = "const INFO = #{ title: \"No id test\" };\nfn effect(c, p) { c }\n";
        let a = compile_file("__no id test__.rhai", false, "a", || Some(src.to_string())).expect("compiles");
        forget("__no id test__.rhai");
        let b = compile_file("__no id test__.rhai", false, "b", || Some(src.to_string())).expect("compiles again");
        assert_eq!(a.key, b.key, "the same id: derived from the name");
        forget("__no id test__.rhai");
        crate::effects::global_effect_registry_mut().remove_by_name(&a.key);
    }

    /// A formula and a colouring plug-in register in the escape engine's
    /// registry under their slot names, which a config names.
    #[test]
    fn an_escape_plugin_registers_in_its_slot() {
        let formula = "const INFO = #{ title: \"Plug test\" };\nfn start(pixel, p) { #{ z: complex(0.0, 0.0), c: pixel } }\n\
                       fn step(s, p) { s.z = s.z * s.z + s.c; s }\nfn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n";
        let p = compile_file("__plug test__.rhai", false, "v1", || Some(formula.to_string())).expect("compiles");
        assert_eq!((p.kind, p.title.as_str()), (Kind::Formula, "Plug test"));
        assert!(p.key.starts_with(crate::escape::custom::PREFIX));
        assert!(crate::escape::custom::formula(&p.key).is_some(), "registered under its slot name");
        assert_eq!(p.carried.source, formula);
        forget(&p.file);
    }

    /// A variation plug-in registers under its key. Writes the global
    /// variation registry: run alone (VARIATIONS.md, Testing).
    #[test]
    #[ignore = "writes the global variation registry: run alone"]
    fn a_variation_plugin_registers_under_its_key() {
        let src = "const INFO = #{ title: \"Plug var\", name: \"rhai_plug_test\" };\nfn variation(z, p) { z * 0.5 }\n";
        let p = compile_file("__plug var__.rhai", false, "v1", || Some(src.to_string())).expect("compiles");
        assert_eq!(p.kind, Kind::Variation);
        assert!(crate::scripted::is_key(&p.key));
        assert!(crate::variations::global_registry().has(&p.key));
        forget(&p.file);
        crate::variations::global_registry_mut().remove_by_name(&p.key);
    }

    /// `INFO.description` and `INFO.author` reach the entry, a
    /// description in the current language.
    #[test]
    fn a_formula_entry_reads_its_info() {
        let src = "const INFO = #{ title: \"Spiral\", description: #{ en: \"A spiral\", ja: \"螺旋\" }, author: \"Ada\" };\n\
                   fn variation(z, p) { z }\n";
        let e = formula_entry("spiral.rhai", src, Origin::Local, Link::default());
        assert_eq!((e.kind, e.title.as_str(), e.description.as_str(), e.author.as_str()), (Kind::Variation, "Spiral", "A spiral", "Ada"));
        assert!(crate::lang::rhai::transformation_any(src).is_ok(), "the checker accepts both");
        let uf = formula_entry("traps.ucl", "x {\n}\n", Origin::Api, Link::default());
        assert_eq!(uf.kind, Kind::UfColorings);
    }

    /// A source that opens with a def's doc block -- a twin of a built-in
    /// does -- has its prose and authors from it: the description in one
    /// paragraph as the API keeps it, the authors joined.
    #[test]
    fn a_doc_block_reaches_the_entry() {
        let src = "/// Voronoi cells, picked in a noise-distorted\n/// square lattice.\n///\n/// # Authors\n/// - slobo777\n/// - Andreas Maschke\n\
                   const INFO = #{ title: \"Crackle\", name: \"rhai_crackle\" };\nfn variation(z, p) { z }\n";
        let e = formula_entry("crackle.rhai", src, Origin::Local, Link::default());
        assert_eq!(e.description, "Voronoi cells, picked in a noise-distorted square lattice.");
        assert_eq!(e.author, "slobo777, Andreas Maschke");
        assert!(crate::lang::rhai::transformation_any(src).is_ok(), "the block is a comment to Rhai");
    }

    /// The browser's `compile()`: a twin checks clean, with the parameters
    /// a published script carries -- Phoenix's and Smooth's, which the
    /// script module's `collect_params` refused (GPU dialects).
    #[test]
    fn a_twin_checks_clean_with_its_parameters() {
        for (kind, source) in [(Kind::Formula, crate::escape::twins::source("phoenix").unwrap()), (Kind::Coloring, crate::escape::twins::coloring_source("smooth").unwrap())] {
            let c = check(source, Some(kind));
            assert!(c.errors.is_empty(), "{:?}", c.errors);
            assert_eq!(c.kind, kind);
            assert!(!c.parameters.is_empty(), "{kind:?} has parameters");
            assert_eq!(c.parameters, api_parameters(kind, source).unwrap());
            // Read from the source when no kind is asked for.
            assert_eq!(check(source, None).kind, kind);
        }
        let field = crate::escape::twins::FIELD_COLORING_TWINS[0].1;
        let c = check(field, None);
        assert_eq!((c.kind, c.errors.len()), (Kind::FieldColoring, 0), "{:?}", c.errors);
        let generator = crate::script::library::EMBEDDED[0].1;
        let c = check(generator, Some(Kind::Generator));
        assert!(c.errors.is_empty(), "{:?}", c.errors);
    }

    /// A mistake comes back where it is, at its stage; another kind than
    /// the one asked for is refused before anything compiles; an unknown
    /// kind is a report.
    #[test]
    fn a_mistake_comes_back_where_it_is() {
        let broken = "fn start(pixel, p) { #{ z: complex(0.0, 0.0), c: pixel } }\nfn step(s, p) {\n    s.z = s.z * s.z + nonsense;\n    s\n}\nfn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n";
        let c = check(broken, Some(Kind::Formula));
        let first = c.errors.first().expect("an error");
        assert_eq!((first.line, first.stage), (Some(3), "check"), "{first:?}");
        assert!(c.parameters.is_empty());

        let phoenix = crate::escape::twins::source("phoenix").unwrap();
        let c = check(phoenix, Some(Kind::Coloring));
        assert_eq!(c.errors[0].stage, "kind", "{:?}", c.errors);

        let json: serde_json::Value = serde_json::from_str(&compile_json("palette", phoenix)).unwrap();
        assert_eq!((json["ok"].as_bool(), json["errors"][0]["stage"].as_str()), (Some(false), Some("kind")));
        let json: serde_json::Value = serde_json::from_str(&compile_json("", broken)).unwrap();
        assert_eq!(json["kind"], "formula");
        assert_eq!(json["errors"][0]["line"], 3);
        // The renderer's check leaves the CPU scripts to the script module.
        let generator = crate::script::library::EMBEDDED[0].1;
        let json: serde_json::Value = serde_json::from_str(&compile_json_gpu("generator", generator)).unwrap();
        assert_eq!(json["errors"][0]["stage"], "kind", "{json}");
        let json: serde_json::Value = serde_json::from_str(&compile_json("generator", generator)).unwrap();
        assert_eq!(json["ok"], true, "{json}");
    }

    /// `compile()` reports an effect's stage, which the API stores with
    /// it: `density` when its INFO says so, else `color`; another kind has
    /// none.
    #[test]
    fn an_effects_category_is_reported() {
        let twin = |n: &str| crate::effects::custom::BUILTIN_TWINS.iter().find(|(k, _)| *k == n).map(|(_, s)| *s).unwrap();
        let json = |kind: &str, src: &str| serde_json::from_str::<serde_json::Value>(&compile_json_gpu(kind, src)).unwrap();
        assert_eq!(json("effect", twin("density_blur"))["category"], "density");
        assert_eq!(json("effect", twin("vignette"))["category"], "color");
        assert!(json("formula", crate::escape::twins::source("phoenix").unwrap()).get("category").is_none());
    }

    /// A rendered compiler message keeps its position.
    #[test]
    fn a_rendered_message_keeps_its_position() {
        let p = Problem::rendered("12:5: error: no such name", "build");
        assert_eq!((p.line, p.column, p.message.as_str()), (Some(12), Some(5), "no such name"));
        assert_eq!(p.render(), "12:5: error: no such name");
        let plain = Problem::rendered("an effect has `fn effect(c, p)`", "build");
        assert_eq!((plain.line, plain.render().as_str()), (None, "an effect has `fn effect(c, p)`"));
    }
}
