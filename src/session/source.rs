//! `set_source`: a script being edited, put into the config a session
//! draws (docs/archive/projects/live-previews-2.md, 2.5). The Rhai editor's
//! preview starts a session on an item's preview config and hands it the
//! source at each edit; this replaces the script of that kind the config
//! runs, as the app's Use does (`ui/rhai_editor.rs`), on the session's
//! copy alone:
//!
//! - an escape formula, field or solid takes the formula's place, a
//!   colouring (or a field's) the colouring's, the parameters kept by name;
//! - a simulation model or colouring takes the base layer's place, and
//!   every layer's that ran the one it replaces;
//! - a variation moves every transform from an earlier version of it (by
//!   its id, `variations::custom::rekey`), or from the built-in its twin
//!   is a copy of, to this version, its weights and parameters kept;
//! - an effect moves every instance of an earlier version, or of the
//!   built-in its twin is a copy of, to this version.
//!
//! A script registers under a key derived from its text, so each edit is
//! a new name and nothing stale is drawn. A variation or an effect needs
//! an id of its own (a UUID) to have versions: one without (a copy of a
//! built-in's twin) is given one, the same at every edit of the session,
//! and the caller is told so it can write it into its copy.

use crate::config::escape::{CustomDialect, CustomSource};
use crate::config::FractalConfig;
use crate::lang::EntryKind;
use crate::scene::transforms::RenderMode;

/// A config with the source in it, and the id given to it, if one was.
pub struct Swapped {
    pub config: FractalConfig,
    pub minted: Option<String>,
}

fn mode_noun(mode: RenderMode) -> &'static str {
    match mode {
        RenderMode::TwoD => "2D flame",
        RenderMode::ThreeD => "3D flame",
        RenderMode::Escape => "escape-time picture",
        RenderMode::Simulation => "simulation",
    }
}

/// `source` of `kind` in place of the script of its kind `cfg` runs.
/// `minted` is the id this session gave a source of this kind before.
pub fn swap(cfg: &FractalConfig, kind: EntryKind, source: &str, minted: Option<&str>) -> Result<Swapped, String> {
    let mut next = cfg.clone();
    let wrong_mode = |wants: &str| format!("{wants} draws in {}; this session draws a {}", wants_where(kind), mode_noun(cfg.render_mode));
    match kind {
        EntryKind::Formula | EntryKind::Field | EntryKind::Solid | EntryKind::Coloring | EntryKind::FieldColoring => {
            if cfg.render_mode != RenderMode::Escape {
                return Err(wrong_mode(kind_noun(kind)));
            }
            let colouring = matches!(kind, EntryKind::Coloring | EntryKind::FieldColoring);
            let old = if colouring { &cfg.escape.custom_coloring } else { &cfg.escape.custom_formula };
            let entry = crate::lang::rhai::title(source).or_else(|| old.as_ref().map(|o| o.entry.clone())).unwrap_or_else(|| "edited".into());
            let src = crate::lang::rhai::with_called_variations(kind, CustomSource { dialect: CustomDialect::Rhai, entry, source: source.to_string(), variations: Vec::new() });
            let name = crate::escape::custom::name_of(kind, &src);
            if colouring {
                next.escape.coloring = name;
                next.escape.custom_coloring = Some(src);
            } else {
                next.escape.formula = name;
                next.escape.custom_formula = Some(src);
            }
            Ok(Swapped { config: next, minted: None })
        }
        EntryKind::SimModel | EntryKind::SimColoring => {
            if cfg.render_mode != RenderMode::Simulation {
                return Err(wrong_mode(kind_noun(kind)));
            }
            let name = crate::sim::custom::name_of(source);
            let src = CustomSource { dialect: CustomDialect::Rhai, entry: name.clone(), source: source.to_string(), variations: Vec::new() };
            let sim = &mut next.sim;
            if kind == EntryKind::SimModel {
                let old = std::mem::replace(&mut sim.model, name.clone());
                sim.custom_model = Some(src.clone());
                for layer in sim.layers.iter_mut().filter(|l| l.model == old) {
                    layer.model = name.clone();
                    layer.custom_model = Some(src.clone());
                }
            } else {
                let old = std::mem::replace(&mut sim.coloring, name.clone());
                sim.custom_coloring = Some(src.clone());
                for layer in sim.color_layers.iter_mut().filter(|l| l.coloring == old) {
                    layer.coloring = name.clone();
                    layer.custom_coloring = Some(src.clone());
                }
            }
            Ok(Swapped { config: next, minted: None })
        }
        EntryKind::Transform => swap_variation(next, source, minted),
        EntryKind::Effect => swap_effect(next, source, minted),
    }
}

fn kind_noun(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Formula => "an escape formula",
        EntryKind::Field => "a field",
        EntryKind::Solid => "a solid",
        EntryKind::Coloring => "a colouring",
        EntryKind::FieldColoring => "a field colouring",
        EntryKind::SimModel => "a simulation model",
        EntryKind::SimColoring => "a simulation colouring",
        EntryKind::Transform => "a variation",
        EntryKind::Effect => "an effect",
    }
}

fn wants_where(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::SimModel | EntryKind::SimColoring => "a simulation",
        _ => "an escape-time picture",
    }
}

/// The source with an id of its own: as it is, or with the session's (or
/// a new) id written into it, and the id given.
fn own_id(source: &str, needs: bool, minted: Option<&str>) -> (String, Option<String>) {
    if !needs {
        return (source.to_string(), None);
    }
    let id = minted.map(str::to_string).unwrap_or_else(crate::scripted::mint_id);
    (crate::lang::rhai::with_own_id(source, &id), Some(id))
}

/// The name a source calls itself when it is not an id of its own -- a
/// built-in twin's `INFO.id` or `INFO.name` -- which is what the config's
/// instances of that built-in are named.
fn builtin_name(source: &str) -> Option<String> {
    crate::lang::rhai::info_string(source, "id")
        .filter(|id| !crate::scripted::is_uuid(id))
        .or_else(|| crate::lang::rhai::variation_name(source))
}

fn swap_variation(mut next: FractalConfig, source: &str, minted: Option<&str>) -> Result<Swapped, String> {
    use crate::variations::custom;
    // A variation twin calls itself `rhai_<built-in>`.
    let before = builtin_name(source).map(|n| n.strip_prefix("rhai_").map(str::to_string).unwrap_or(n));
    let (source, given) = own_id(source, custom::needs_id(source), minted);
    let src = custom::carried(&source).ok_or_else(|| custom::no_key("a variation names itself: `const INFO = #{ name: \"...\" }`", &source))?;
    let key = src.entry.clone();
    let id = crate::scripted::key_id(&key).unwrap_or_default();
    let mut moved = custom::rekey(&mut next, &id, &key);
    // A built-in's twin: the transforms that run the built-in.
    if !moved {
        if let Some(builtin) = before.as_deref().filter(|b| crate::variations::global_registry().get(b).is_some()) {
            let flame = &mut next.flame;
            for t in flame.transforms.iter_mut().chain(flame.linked_transforms.iter_mut()).chain(flame.final_transforms.iter_mut()) {
                moved |= t.rename_variation(builtin, &key);
            }
            if next.escape.lens == builtin {
                next.escape.lens = key.clone();
                moved = true;
            }
            for t in next.escape.transforms.iter_mut().filter(|t| t.variation == builtin) {
                t.variation = key.clone();
                moved = true;
            }
        }
    }
    let names = |c: &FractalConfig, entry: &str| custom::used_by(&c.flame, entry) || c.escape.lens == entry || c.escape.transforms.iter().any(|t| t.variation == entry);
    if !moved && !names(&next, &key) {
        return Err("nothing this session draws runs this variation (an earlier version of it, or the built-in it is a copy of)".into());
    }
    // The flame carries what it runs: this version, and the others its
    // transforms still name.
    let mut list: Vec<CustomSource> =
        next.flame.custom_variations.iter().filter(|s| crate::scripted::key_id(&s.entry).as_deref() != Some(id.as_str()) && names(&next, &s.entry)).cloned().collect();
    list.push(src);
    next.flame.custom_variations = list;
    Ok(Swapped { config: next, minted: given })
}

fn swap_effect(mut next: FractalConfig, source: &str, minted: Option<&str>) -> Result<Swapped, String> {
    use crate::effects::custom::{carried, id_of};
    let needs = !crate::lang::rhai::info_string(source, "id").is_some_and(|id| crate::scripted::is_uuid(&id));
    let before = builtin_name(source);
    let (source, given) = own_id(source, needs, minted);
    let src = carried(&source).ok_or("an effect names itself: `const INFO = #{ id: \"...\" }`")?;
    let key = src.entry.clone();
    let id = id_of(&key);
    let mut runs = false;
    for e in next.color_effects.iter_mut().chain(next.density_effects.iter_mut()) {
        if id_of(&e.effect_type) == id || before.as_deref() == Some(e.effect_type.as_str()) {
            e.effect_type = key.clone();
            runs = true;
        }
    }
    if !runs {
        return Err("nothing this session draws runs this effect (an earlier version of it, or the built-in it is a copy of)".into());
    }
    let chains = |c: &FractalConfig, entry: &str| c.color_effects.iter().chain(&c.density_effects).any(|e| e.effect_type == entry);
    let mut list: Vec<CustomSource> = next.custom_effects.iter().filter(|s| id_of(&s.entry) != id && chains(&next, &s.entry)).cloned().collect();
    list.push(src);
    next.custom_effects = list;
    Ok(Swapped { config: next, minted: given })
}
