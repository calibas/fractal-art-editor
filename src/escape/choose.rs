//! Choosing an escape formula or colouring as the Escape panel's picker
//! chooses one: the three formula families and their colourings, the
//! parameters that start over, a field landing on its preset, a solid on
//! its colouring and the 3D look. A script's `escape.formula(...)` and the
//! gallery renderer's live session (`set("Escape.Formula", ...)`) both
//! pick through here, so a script, a session and a click agree.

use crate::config::FractalConfig;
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
    if cfg.escape.formula != name {
        // Parameters belong to the formula that declared them.
        cfg.escape.formula_params.clear();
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
