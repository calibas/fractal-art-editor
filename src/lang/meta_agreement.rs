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

/// Every kind takes a handle (`INFO.name`) and a list of authors -- a CPU
/// script an `INFO` map of its own -- written by `set_info` (what a page's
/// fields do) into one shipped source of each kind: it still checks clean,
/// and its report's `meta` says what was written.
#[test]
fn every_kind_takes_a_handle_and_authors() {
    use crate::storage::library::{check, meta_json, set_info_json, Kind};
    let mut seen: Vec<script_meta::Kind> = Vec::new();
    for (file, src) in shipped() {
        let Some(kind) = script_meta::read(&src).ok().and_then(|m| m.kind) else { continue };
        if seen.contains(&kind) || ::rhai::Engine::new_raw().compile(&src).is_err() {
            continue;
        }
        let expected = Kind::from_wire(kind.wire()).expect("a published kind");
        if !check(&src, Some(expected)).errors.is_empty() {
            continue; // one that checks clean as shipped
        }
        seen.push(kind);
        let edited = set_info_json(&src, "name", "\"handle_test\"").unwrap_or_else(|e| panic!("{file}: {e}"));
        let edited = set_info_json(&edited, "authors", "[\"Ana\", \"Bo\"]").unwrap_or_else(|e| panic!("{file}: {e}"));
        let report = check(&edited, Some(expected));
        assert!(report.errors.is_empty(), "{file} ({}) with a handle and authors: {:?}", kind.wire(), report.errors);
        let meta = meta_json(&edited).expect("it reads");
        assert_eq!((meta["name"].as_str(), meta["authors"].clone()), (Some("handle_test"), serde_json::json!(["Ana", "Bo"])), "{file}");
        assert_eq!(report.to_json()["meta"]["kind"], kind.wire(), "{file}: the report carries what it says");
    }
    let kinds: Vec<&str> = seen.iter().map(|k| k.wire()).collect();
    for k in ["generator", "modifier", "formula", "coloring", "solid", "field", "field_coloring", "variation", "effect", "sim_model", "sim_coloring"] {
        assert!(kinds.contains(&k), "no shipped {k} checked: {kinds:?}");
    }
    // A handle that is not one is refused, by the field and by the check.
    assert!(set_info_json("fn step(s, p, ctx) { s }", "name", "\"Bad Name\"").is_err());
    assert!(set_info_json("fn step(s, p, ctx) { s }", "maxiter", "\"1\"").is_err(), "not a field a page edits");
}

/// Publish sends what the script says about itself: its handle, title,
/// description and every author, for a GPU entry and a CPU script alike.
#[test]
fn publish_sends_what_the_script_says() {
    let src = "/// Turns the plane.\nconst INFO = #{ id: \"5b0f8c1e-2d3a-4b5c-8d9e-0f1a2b3c4d5e\", name: \"turn_test\", title: \"Turn\", authors: [\"Ana\", \"Bo\"] };\nfn variation(z, p) { z }\n";
    let req = crate::api::entries::create_request("some-file.rhai", src, None, None).expect("a request");
    assert_eq!((req.name.as_str(), req.display_name.as_str()), ("turn_test", "Turn"), "the handle is the script's, not the file's");
    assert_eq!((req.authors.clone(), req.description.as_deref()), (vec!["Ana".to_string(), "Bo".to_string()], Some("Turns the plane.")));
    // Without INFO.name, the file's stem, as before.
    let plain = src.replace("name: \"turn_test\", ", "");
    assert_eq!(crate::api::entries::create_request("some-file.rhai", &plain, None, None).unwrap().name, "some-file");

    let cpu = "// Spin\n//\n// Turns things.\nconst INFO = #{ name: \"spin_test\", authors: [\"Cy\"] };\nscript(\"Spin\", \"modifier\");\n";
    let req = crate::api::sync::script_to_create_request("spin-file", cpu, None, None).expect("a CPU request");
    assert_eq!((req.name.as_str(), req.display_name.as_str(), req.authors.clone()), ("spin_test", "Spin", vec!["Cy".to_string()]));
    assert_eq!(req.description.as_deref(), Some("Turns things."));
}
