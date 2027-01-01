//! docs/main/FORMULA-LANGUAGE.md against the compiler: its examples
//! compile, and it names every function and every context field there is.

use super::{rhai, EntryKind};
use std::collections::BTreeSet;

const PAGE: &str = include_str!("../../docs/main/FORMULA-LANGUAGE.md");

/// The page's ```rhai blocks.
fn examples() -> Vec<String> {
    let page = PAGE.replace("\r\n", "\n");
    page.split("```rhai\n").skip(1).map(|b| b.split("```").next().unwrap_or("").to_string()).collect()
}

/// **Every example compiles as the kind it shows**, one of each kind among
/// them, and the scene script runs.
#[test]
fn every_example_compiles() {
    let mut kinds = Vec::new();
    for src in examples() {
        if src.starts_with("script(") {
            let out = crate::script::ScriptHost::new()
                .run(&src, &crate::config::FractalConfig::default(), 1, Default::default())
                .unwrap_or_else(|e| panic!("{}\n{src}", e.message));
            assert_eq!(out.warnings, Vec::<String>::new(), "{src}");
            continue;
        }
        let kind = rhai::kind_of(&src).unwrap_or_else(|| panic!("no kind:\n{src}"));
        let compiled = match kind {
            EntryKind::Formula => rhai::program(&src).map(drop),
            EntryKind::Coloring => rhai::coloring(&src).map(drop),
            EntryKind::Transform => rhai::transformation_any(&src).map(drop),
            EntryKind::Solid => rhai::solid(&src).map(drop),
            EntryKind::Field => rhai::field(&src).map(drop),
            EntryKind::FieldColoring => rhai::field_coloring(&src).map(drop),
            EntryKind::Effect => rhai::effect(&src).map(drop),
            EntryKind::SimColoring => rhai::sim_coloring(&src).map(drop),
            EntryKind::SimModel => rhai::sim_model(&src, rhai::SimFn::Step(0)).and_then(|_| rhai::sim_model(&src, rhai::SimFn::Seed)).map(drop),
        };
        if let Err(d) = compiled {
            panic!("{}\n{src}", d.iter().map(|x| x.render(&src)).collect::<Vec<_>>().join("\n"));
        }
        kinds.push(format!("{kind:?}"));
    }
    kinds.sort();
    kinds.dedup();
    assert_eq!(kinds, ["Coloring", "Effect", "Field", "FieldColoring", "Formula", "SimColoring", "SimModel", "Solid", "Transform"]);
}

/// **Every function and context field is on the page**: the built-ins by
/// their Rhai names, the calls the lowering takes by name, and the fields
/// its messages list for each kind.
#[test]
fn every_function_and_context_field_is_listed() {
    let mut names = BTreeSet::new();
    for (uf, _) in super::builtins::BUILTINS.iter().filter(|(n, _)| !n.starts_with("__")) {
        // The table's names are Ultra Fractal's where the two differ.
        names.insert(match *uf {
            "cotan" => "cot",
            "cotanh" => "coth",
            "real" => "re",
            "imag" => "im",
            "cabs" => "abs",
            "f32" => "to_f32",
            n => n,
        });
    }
    let source = [include_str!("rhai.rs"), include_str!("rhai/vec.rs")];
    for src in source {
        for line in src.lines().map(str::trim) {
            // `("min" | "max", 2) =>`, a call by its name and arguments.
            if let Some(arm) = line.strip_prefix("(\"").and_then(|_| line.split_once(", ")).filter(|(_, r)| r.starts_with(|c: char| c.is_ascii_digit())) {
                names.extend(arm.0.split('"').skip(1).step_by(2));
            }
            // "a solid's context has `dpos(field, k)`, ...; not `{o}`"
            if line.contains("context has `") || line.contains("`memory_count`, `periodic`") || line.contains("`field_min`, `field_max`, `kernel_radius`") {
                let list = line.split("context has ").last().unwrap_or(line).split("; not").next().unwrap_or("");
                names.extend(list.split('`').skip(1).step_by(2).map(|n| n.split('(').next().unwrap_or(n)));
            }
        }
    }
    names.extend(rhai::context_fields());
    names.extend(["pow", "atan2", "mix", "rotate_left", "rotate_right", "norm_sqr", "fold", "ln", "ceiling", "u32", "to_float", "to_int", "array", "len", "rand", "rand_u32", "vary", "emit", "emit_offset", "suppress_main"]);
    // Operators are in their own table; a single letter is a coefficient's.
    let missing: Vec<&str> = names
        .into_iter()
        .filter(|n| n.len() > 1 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .filter(|n| !["`", ".", "("].iter().any(|open| ["`", "("].iter().any(|close| PAGE.contains(&format!("{open}{n}{close}")))))
        .collect();
    assert_eq!(missing, Vec::<&str>::new(), "not in docs/main/FORMULA-LANGUAGE.md");
}
