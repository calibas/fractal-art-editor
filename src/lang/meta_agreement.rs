//! The metadata reader (`script_meta`, which runs no script engine and is
//! what the API reads uploads with) against Rhai's own parse tree, over
//! every source the app ships: the same kind, functions, id, name,
//! category, title, description and authors, or the reader and the engine
//! have drifted apart (docs/projects/script-metadata.md).

use crate::lang::rhai;

/// Every `.rhai` file under `assets/`: the twins of every built-in, the
/// examples, the effects, the simulations, the shipped CPU scripts.
fn shipped() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut out = Vec::new();
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|x| x == "rhai") {
                let text = std::fs::read_to_string(&path).expect("a shipped source reads");
                out.push((path.strip_prefix(&root).unwrap().display().to_string(), text));
            }
        }
    }
    out.sort();
    out
}

/// What the engine says a source is: a CPU script by its `script()`
/// call, else the formula store's reading (a track, a GPU kind).
fn engine_kind(source: &str) -> Option<&'static str> {
    if let Some((_, kind)) = crate::script::library::declared(source) {
        return Some(match kind {
            crate::script::ScriptKind::Generator => "generator",
            crate::script::ScriptKind::Modifier => "modifier",
            crate::script::ScriptKind::Library => "library",
        });
    }
    crate::storage::library::rhai_kind(source).wire()
}

#[test]
fn the_reader_agrees_with_the_engine_on_every_shipped_source() {
    let sources = shipped();
    assert!(sources.len() > 500, "found {} shipped sources", sources.len());
    let mut wrong: Vec<String> = Vec::new();
    let mut read = 0;
    for (file, src) in &sources {
        // Only what Rhai parses: the engine says nothing of the rest.
        let Ok(ast) = ::rhai::Engine::new_raw().compile(src) else { continue };
        let meta = match script_meta::read(src) {
            Ok(m) => m,
            Err(e) => {
                wrong.push(format!("{file}: the reader refused a source Rhai parses: {e}"));
                continue;
            }
        };
        read += 1;
        let mut differ = |what: &str, ours: String, engine: String| {
            if ours != engine {
                wrong.push(format!("{file}: {what}: reader {ours:?}, engine {engine:?}"));
            }
        };
        differ("kind", format!("{:?}", meta.kind.map(script_meta::Kind::wire)), format!("{:?}", engine_kind(src)));
        // A closure (`|x| ...`) is an anonymous function in the parse tree,
        // `anon$<hash>`: never a name a kind is known by.
        let engine_fns: Vec<String> = ast.iter_fn_def().map(|f| f.name.to_string()).filter(|n| !n.starts_with("anon$")).collect();
        let mut ours = meta.functions.clone();
        let mut theirs = engine_fns;
        ours.sort();
        theirs.sort();
        differ("functions", format!("{ours:?}"), format!("{theirs:?}"));
        for key in ["id", "name", "category"] {
            let theirs = rhai::info_string(src, key);
            let ours = match key {
                "id" => meta.id.clone(),
                "name" => meta.name.clone(),
                _ => meta.category.clone(),
            };
            differ(key, format!("{ours:?}"), format!("{theirs:?}"));
        }
        let cpu = meta.kind.is_some_and(script_meta::Kind::is_cpu);
        if cpu {
            let name = crate::script::library::declared(src).map(|(n, _)| n);
            let ours_title = meta.title.as_ref().map(|t| t.resolve_in("en"));
            // An INFO title of its own wins over the call's name; none in
            // the shipped scripts yet.
            differ("title", format!("{ours_title:?}"), format!("{:?}", name.filter(|n| !n.is_empty())));
            let doc = crate::script::parse_doc(src);
            let theirs = match (doc.summary.is_empty(), doc.body.is_empty()) {
                (_, true) => doc.summary.clone(),
                (true, false) => doc.body.clone(),
                (false, false) => format!("{}\n\n{}", doc.summary, doc.body),
            };
            let ours = meta.description.as_ref().map(|d| d.resolve_in("en")).unwrap_or_default();
            differ("description", ours, theirs);
        } else if let Some(labels) = rhai::source_labels(src) {
            for locale in ["en", "ja", "zh-CN", "es"] {
                let ours = meta.title.as_ref().map(|t| t.resolve_in(locale)).unwrap_or_default();
                differ(&format!("title ({locale})"), ours, labels.title.resolve_in(locale));
                let ours = meta.description.as_ref().map(|d| d.resolve_in(locale)).unwrap_or_default();
                differ(&format!("description ({locale})"), ours, labels.description.resolve_in(locale));
            }
            differ("authors", meta.authors.join(", "), labels.author.clone());
        }
    }
    assert!(read > 500, "the reader read {read} sources");
    assert!(wrong.is_empty(), "{} disagreements:\n{}", wrong.len(), wrong.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
