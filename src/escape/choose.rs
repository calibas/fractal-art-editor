//! Choosing an escape formula or colouring as the Escape panel's picker
//! chooses one: the three formula families and their colourings, the
//! parameters that start over, a field landing on its preset, a solid on
//! its colouring and the 3D look. A script's `escape.formula(...)` and the
//! gallery renderer's live session (`set("Escape.Formula", ...)`) both
//! pick through here, so a script, a session and a click agree.

use crate::config::FractalConfig;
use super::FormulaDef;
use crate::scene::transforms::RenderMode;

/// The formula families, as the Escape panel's formula picker offers
/// them: an escape-time formula (mode A), a field (mode B) or a distance
/// set -- a solid or the Flame Attractor (mode D) -- each with its own
/// colourings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Iterated,
    Field,
    Solid,
}

impl Family {
    /// The family in words, for a message.
    pub fn noun(self) -> &'static str {
        match self {
            Family::Iterated => "an escape-time formula",
            Family::Field => "a field",
            Family::Solid => "a distance set (a solid or the Flame Attractor)",
        }
    }

    /// The family's colourings, by name (the built-ins).
    pub fn colorings(self) -> Vec<&'static str> {
        match self {
            Family::Iterated => super::COLORINGS.iter().map(|c| c.name).collect(),
            Family::Field => super::fields::FIELD_COLORINGS.iter().map(|c| c.name).collect(),
            Family::Solid => super::ifs::IFS_COLORINGS.iter().map(|c| c.name).collect(),
        }
    }
}

/// Every formula of all three families, by name.
pub fn formulas() -> Vec<&'static str> {
    super::FORMULAS
        .iter()
        .map(|f| f.name)
        .chain(super::fields::FIELDS.iter().map(|f| f.name))
        .chain(super::ifs::IFS_DEFS.iter().map(|d| d.name))
        .collect()
}

/// The family of the formula `name`, if any registry holds it.
pub fn formula_family(name: &str) -> Option<Family> {
    if super::fields::get_field(name).is_some() {
        Some(Family::Field)
    } else if super::ifs::get_ifs(name).is_some() {
        Some(Family::Solid)
    } else if super::find_formula(name).is_some() {
        Some(Family::Iterated)
    } else {
        None
    }
}

/// The family the colouring `name` colours, if any registry holds it.
pub fn coloring_family(name: &str) -> Option<Family> {
    if super::fields::find_field_coloring(name).is_some() {
        Some(Family::Field)
    } else if super::ifs::IFS_COLORINGS.iter().any(|c| c.name == name) {
        Some(Family::Solid)
    } else if super::find_coloring(name).is_some() {
        Some(Family::Iterated)
    } else {
        None
    }
}

/// Why the colouring `name`, of `family`, cannot colour the config's
/// formula: one of another family would render as that family's default.
/// `None` when it can.
pub fn family_mismatch(cfg: &FractalConfig, name: &str, family: Family) -> Option<String> {
    match formula_family(&cfg.escape.formula) {
        Some(f) if f != family => Some(format!(
            "`{name}` colours {}, and the formula `{}` is {} - see escape.colorings()",
            family.noun(),
            cfg.escape.formula,
            f.noun()
        )),
        _ => None,
    }
}

/// Switch the config to escape rendering if it is not already. A flame
/// carries Log-calibrated tone mapping, which renders Linear escape output
/// invisibly: the tone map an escape picture needs (`entry_tone_mapping`),
/// not the Mode menu's swap of every engine's settings.
pub fn enter(cfg: &mut FractalConfig) {
    if cfg.render_mode != RenderMode::Escape {
        if let Some((exposure, gamma)) = crate::config::defaults::entry_tone_mapping(cfg, RenderMode::Escape) {
            cfg.tonemap_mode = crate::scene::tonemap::ToneMapMode::Linear;
            cfg.exposure = exposure;
            cfg.gamma = gamma;
        }
        cfg.render_mode = RenderMode::Escape;
    }
}

/// What picking the Rhai formula `source` sets beside it, from its
/// `INFO`: its starting view (`center`, `magn`, `maxiter`; "view settings
/// that become the entry's preset", which a built-in's first preset is)
/// and the colouring a fresh pick takes (`coloring`) at the values it
/// names (`coloring_params`) -- a formula whose orbits never escape draws
/// black in the default colouring. Nothing for a source that is not a
/// formula or does not compile.
pub fn info_changes(source: &str) -> Vec<(crate::config::ConfigPath, crate::config::ConfigValue)> {
    let Ok(program) = crate::lang::rhai::program(source) else { return Vec::new() };
    let mut changes = view_changes(&program.view);
    changes.extend(bailout_changes(&program));
    changes.extend(coloring_changes(source));
    changes
}

/// A formula's own `bailout` default, as the panel's Bailout. A float or
/// complex parameter named `bailout` IS the panel's bailout (UF's
/// convention: the smooth colourings and the formula escape at one
/// radius), so the panel's value is what the formula reads; without this
/// the formula's default was silently ignored and the panel's 1e4 used
/// (output/formula-sessions-feedback.md, item 4). Applied where a pick
/// applies the formula's view. Nothing for a formula without one.
pub fn bailout_changes(program: &crate::lang::ir::Program) -> Vec<(crate::config::ConfigPath, crate::config::ConfigValue)> {
    program
        .params
        .iter()
        .find(|p| p.name == "bailout")
        .map(|p| p.default.0)
        .filter(|b| b.is_finite() && *b > 0.0)
        .map(|b| (crate::config::ConfigPath::EscapeBailout, crate::config::ConfigValue::Float(b as f32)))
        .into_iter()
        .collect()
}

/// [`bailout_changes`] for a compiled formula, by its registered
/// parameters: a program's `bailout` (or `bailout.re`).
fn bailout_default(formula: &FormulaDef) -> Option<f32> {
    if !formula.has_feature(super::FormulaFeature::Program) {
        return None;
    }
    formula
        .parameters
        .iter()
        .find(|p| p.name == "bailout" || p.name == "bailout.re")
        .map(|p| p.slot_default())
        .filter(|b| b.is_finite() && *b > 0.0)
}

/// A formula's own view (its `INFO`, or a UF entry's `default:`) as
/// changes: the centre, the iterations, and the magnification as the app
/// defines it -- `4 / span`, what a running formula reads as `ctx.magn`
/// (UF's `#magn`) -- so a plane `4 / magn` high, `2^zoom = magn`.
pub fn view_changes(view: &crate::lang::ir::ViewSettings) -> Vec<(crate::config::ConfigPath, crate::config::ConfigValue)> {
    use crate::config::{ConfigPath, ConfigValue};
    let mut changes = Vec::new();
    if let Some((re, im)) = view.center.filter(|(re, im)| re.is_finite() && im.is_finite()) {
        changes.push((ConfigPath::EscapeCenterRe, ConfigValue::String(format!("{re}"))));
        changes.push((ConfigPath::EscapeCenterIm, ConfigValue::String(format!("{im}"))));
    }
    if let Some(magn) = view.magn.filter(|m| m.is_finite() && *m > 0.0) {
        changes.push((ConfigPath::EscapeZoomLog2, ConfigValue::Double(magn.log2())));
    }
    if let Some(n) = view.maxiter {
        changes.push((ConfigPath::EscapeMaxIter, ConfigValue::UInt(n)));
    }
    changes
}

/// The colouring a Rhai formula's `INFO` names for a fresh pick
/// (`coloring`) at its values (`coloring_params`), as changes; none when
/// it names none.
pub fn coloring_changes(source: &str) -> Vec<(crate::config::ConfigPath, crate::config::ConfigValue)> {
    use crate::config::{ConfigPath, ConfigValue};
    let mut changes = Vec::new();
    if let Some(coloring) = crate::lang::rhai::info_string(source, "coloring").filter(|c| super::find_coloring(c).is_some()) {
        changes.push((ConfigPath::EscapeColoring, ConfigValue::String(coloring)));
        if let Some(serde_json::Value::Object(params)) = crate::lang::rhai::info_json(source, "coloring_params") {
            for (param, v) in params {
                let v = v.as_f64().or_else(|| v.as_bool().map(|b| if b { 1.0 } else { 0.0 }));
                if let Some(v) = v {
                    changes.push((ConfigPath::EscapeColoringParam { param }, ConfigValue::Float(v as f32)));
                }
            }
        }
    }
    changes
}

/// The colouring set as a fresh pick in the panel sets it: its parameters
/// start over, and an escape-time colouring of an escape-time formula
/// takes what the pick takes (debanded averages, the bailout it is best
/// drawn at).
pub fn pick_coloring(cfg: &mut FractalConfig, name: &str) {
    if cfg.escape.coloring != name {
        cfg.escape.coloring_params.clear();
        let def = super::find_coloring(name);
        let formula = super::find_formula(&cfg.escape.formula).filter(|_| formula_family(&cfg.escape.formula) == Some(Family::Iterated));
        if let (Some(def), Some(formula)) = (def, formula) {
            for (param, v) in def.pick_params {
                cfg.escape.coloring_params.insert(param.to_string(), *v);
            }
            let fparams = super::packed_formula_params(formula, &cfg.escape.formula_params);
            let biomorph_off = cfg.escape.biomorph == crate::config::escape::BiomorphMode::Off;
            if let Some(b) = super::suggested_bailout(formula, &fparams, def, biomorph_off) {
                cfg.escape.bailout = b;
            }
        }
    }
    cfg.escape.coloring = name.to_string();
}

/// Choose the formula `name` (a built-in, or the source `custom` compiled
/// under it), entering escape rendering. Its parameters start over on a
/// new name. On a new family it lands where the panel's choice does: a
/// field on its default preset (the view, the term count, the parameters
/// and its colouring), a solid and an escape-time formula with their
/// family's default colouring, a solid with the 3D look. Within a family
/// nothing else moves: the caller sets the view it wants.
pub fn choose_formula(cfg: &mut FractalConfig, name: &str, custom: Option<crate::config::escape::CustomSource>) {
    let before = cfg.clone();
    let was = formula_family(&cfg.escape.formula);
    enter(cfg);
    let renamed = cfg.escape.formula != name;
    if renamed {
        // Parameters belong to the formula that declared them.
        cfg.escape.formula_params.clear();
        // A formula's own `bailout` is the panel's: it starts at the
        // formula's default (`bailout_changes`).
        if let Some(b) = super::find_formula(name).and_then(bailout_default) {
            cfg.escape.bailout = b;
        }
    }
    cfg.escape.formula = name.to_string();
    if custom.is_some() {
        cfg.escape.custom_formula = custom;
    }
    let now = formula_family(name);
    if now == was {
        return;
    }
    let apply = |cfg: &mut FractalConfig, changes: Vec<(crate::config::ConfigPath, crate::config::ConfigValue)>| {
        for (path, value) in changes {
            let _ = crate::config::apply(cfg, crate::config::EditingTarget::Main, &path, value);
        }
    };
    match now {
        Some(Family::Field) => match super::fields::get_field(name) {
            Some(field) => match super::field_default_preset(field) {
                Some(preset) => apply(cfg, super::field_preset_changes(field, preset)),
                None => pick_coloring(cfg, field.default_coloring),
            },
            None => {}
        },
        Some(Family::Solid) => {
            if let Some(def) = super::ifs::get_ifs(name) {
                pick_coloring(cfg, def.default_coloring);
            }
        }
        Some(Family::Iterated) => pick_coloring(cfg, &crate::config::escape::EscapeConfig::default().coloring),
        None => {}
    }
    let look = crate::config::mode::look_3d(&before, cfg);
    apply(cfg, look);
}

#[cfg(test)]
mod tests {
    use crate::config::{ConfigPath, ConfigValue};

    /// A formula's `INFO` names the colouring a fresh pick takes, and its
    /// starting view: the orbit examples, which never escape, are drawn
    /// through Orbit Trap rather than black.
    #[test]
    fn a_formulas_info_names_its_colouring_and_view() {
        let hopalong = include_str!("../../assets/formulas/orbits-hopalong.rhai");
        let changes = super::info_changes(hopalong);
        let has = |p: &ConfigPath, v: &ConfigValue| changes.iter().any(|(a, b)| a == p && b == v);
        assert!(has(&ConfigPath::EscapeColoring, &ConfigValue::String("orbit_trap".into())), "{changes:?}");
        assert!(has(&ConfigPath::EscapeColoringParam { param: "scale".into() }, &ConfigValue::Float(5.0)), "{changes:?}");
        assert!(has(&ConfigPath::EscapeCenterRe, &ConfigValue::String("0.5".into())), "{changes:?}");
        assert!(has(&ConfigPath::EscapeMaxIter, &ConfigValue::UInt(200)), "{changes:?}");
        assert!(has(&ConfigPath::EscapeZoomLog2, &ConfigValue::Double(0.0)), "magn 1: {changes:?}");
        // Every orbit example's names a colouring that has the parameters it sets.
        for (file, source) in crate::storage::formula_store::EXAMPLES.iter().filter(|(f, _)| f.starts_with("orbits-")) {
            for (path, _) in super::info_changes(source) {
                if let ConfigPath::EscapeColoringParam { param } = path {
                    let coloring = crate::lang::rhai::info_string(source, "coloring").unwrap();
                    let def = super::super::find_coloring(&coloring).unwrap();
                    assert!(def.parameters.iter().any(|p| p.name == param), "{file}: {coloring} has no `{param}`");
                }
            }
        }
        // A colouring that is not one is refused where the source is checked.
        let bad = hopalong.replace("coloring: \"orbit_trap\"", "coloring: \"no_such_coloring\"");
        assert!(crate::lang::rhai::program(&bad).is_err());
    }

    /// A formula's `bailout` parameter is the panel's Bailout, so picking
    /// it starts the panel at the formula's default -- from the Catalog
    /// (`info_changes`) and from a script (`choose_formula`) alike --
    /// rather than leaving the panel's 1e4 in force unseen.
    #[test]
    fn a_formulas_bailout_default_sets_the_panels() {
        const BIG: &str = "const PARAMS = #{ bailout: #{ value: 1.0e8, min: 4.0 } };\nconst INFO = #{ title: \"Big Bailout\" };\n\
                           fn start(pixel, p) { #{ z: complex(0.0, 0.0), c: pixel } }\n\
                           fn step(s, p) { s.z = s.z * s.z + s.c; s }\n\
                           fn escaped(s, p) { s.z.norm_sqr() > p.bailout }\n";
        let changes = super::info_changes(BIG);
        assert!(changes.contains(&(ConfigPath::EscapeBailout, ConfigValue::Float(1.0e8))), "{changes:?}");
        // A formula without one leaves the panel alone.
        let none = super::info_changes(&BIG.replace("bailout: #{ value: 1.0e8, min: 4.0 }", "k: 1.0").replace("p.bailout", "4.0"));
        assert!(!none.iter().any(|(p, _)| *p == ConfigPath::EscapeBailout), "{none:?}");

        let src = crate::config::escape::CustomSource { dialect: crate::config::escape::CustomDialect::Rhai, entry: "Big Bailout".into(), source: BIG.into(), variations: Vec::new() };
        let (_, name, src) = crate::escape::custom::prepare_in_place(crate::lang::EntryKind::Formula, src).expect("compiles");
        let mut cfg = crate::config::FractalConfig::default();
        assert_ne!(cfg.escape.bailout, 1.0e8);
        super::choose_formula(&mut cfg, &name, Some(src));
        assert_eq!(cfg.escape.bailout, 1.0e8);
    }
}
