//! A config's parameters by path: the [`ParamDef`] a parameter path names
//! (its type, range, default and choices), and every parameter path a
//! config has. One place for what each kind keeps in its own registry --
//! the escape formula and colouring (`escape::owner_params`), the
//! colouring layer, the lens and escape transformations (variations), a
//! simulation's models and colourings (per layer), the effects, a flame's
//! variations -- for the gallery renderer's live session (`describe`,
//! `keys`).

use super::{ConfigPath, FractalConfig};
use crate::params::ParamDef;
use crate::scene::transforms::RenderMode;

fn find(params: &[ParamDef], name: &str) -> Option<ParamDef> {
    params.iter().find(|p| p.name == name).cloned()
}

fn variation_param(variation: &str, name: &str) -> Option<ParamDef> {
    crate::variations::global_registry().get(variation).and_then(|v| v.get_param(name).cloned())
}

fn variation_params(variation: &str) -> Vec<ParamDef> {
    crate::variations::global_registry().get(variation).map(|v| v.parameters.clone()).unwrap_or_default()
}

fn effect_params(effect: &crate::effects::EffectInstance) -> Vec<ParamDef> {
    crate::effects::global_effect_registry().get(&effect.effect_type).map(|e| e.parameters.clone()).unwrap_or_default()
}

/// The parameter definition `path` names in `cfg`: `None` for a path that
/// is not a parameter, or one the config's owner does not declare.
pub fn param_def(cfg: &FractalConfig, path: &ConfigPath) -> Option<ParamDef> {
    use crate::escape::ParamOf;
    let flame_var = |list: &[crate::scene::transforms::Transform], index: usize, variation: &str, param: &str| {
        list.get(index).filter(|t| t.variations.contains_key(variation)).and_then(|_| variation_param(variation, param))
    };
    match path {
        ConfigPath::EscapeFormulaParam { param } => crate::escape::owner_params(&cfg.escape, ParamOf::Formula).and_then(|(_, ps)| find(ps, param)),
        ConfigPath::EscapeColoringParam { param } => crate::escape::owner_params(&cfg.escape, ParamOf::Coloring).and_then(|(_, ps)| find(ps, param)),
        ConfigPath::EscapeLayerParam { param } => crate::escape::layer_of(&cfg.escape).and_then(|l| find(l.parameters, param)),
        ConfigPath::EscapeLensParam { param } => variation_param(&cfg.escape.lens, param),
        ConfigPath::EscapeSolidDistanceParam { param } => crate::escape::trap::def(param).cloned(),
        ConfigPath::EscapeTransformParam { index, param } => cfg.escape.transforms.get(*index).and_then(|t| variation_param(&t.variation, param)),
        ConfigPath::SimModelParam { param } => find(crate::sim::model_or_default(&cfg.sim.model).parameters, param),
        ConfigPath::SimLayerParam { layer, param } => cfg.sim.layers.get(*layer).and_then(|l| find(crate::sim::model_or_default(&l.model).parameters, param)),
        ConfigPath::SimColoringParam { param } => find(crate::sim::coloring_or_default(&cfg.sim.coloring).parameters, param),
        ConfigPath::SimColorLayerParam { index, param } => {
            cfg.sim.color_layers.get(*index).and_then(|l| find(crate::sim::coloring_or_default(&l.coloring).parameters, param))
        }
        ConfigPath::ColorEffectParam { index, param } => cfg.color_effects.get(*index).and_then(|e| find(&effect_params(e), param)),
        ConfigPath::DensityEffectParam { index, param } => cfg.density_effects.get(*index).and_then(|e| find(&effect_params(e), param)),
        ConfigPath::TransformVariationParam { index, variation, param } => flame_var(&cfg.flame.transforms, *index, variation, param),
        ConfigPath::LinkedTransformVariationParam { index, variation, param } => flame_var(&cfg.flame.linked_transforms, *index, variation, param),
        ConfigPath::FinalTransformVariationParam { index, variation, param } => flame_var(&cfg.flame.final_transforms, *index, variation, param),
        _ => None,
    }
}

/// One parameter of a config: its path and the group a control panel
/// lays it out under (`"formula"`, `"coloring"`, `"layer 0"`, `"transform
/// 2: julia"`, `"color effect 0: bloom"` ...).
#[derive(Debug, Clone, PartialEq)]
pub struct ParamEntry {
    pub path: ConfigPath,
    pub group: String,
    pub def: ParamDef,
    /// What the parameter is of: its kind (the API's: `formula`, `field`,
    /// `solid`, `coloring`, `variation`, `sim_model`, `sim_coloring`,
    /// `effect`) and the name the config gives it.
    pub owner: (&'static str, String),
}

/// Every parameter `cfg` has, in the order its panels show them: the
/// engine's own (an escape formula, colouring, layer, lens and
/// transformations; a simulation's models and colourings, per layer when
/// it has layers; a flame's variations, transform by transform), then the
/// effects.
pub fn param_entries(cfg: &FractalConfig) -> Vec<ParamEntry> {
    use crate::escape::ParamOf;
    let mut out = Vec::new();
    let mut push = |path: ConfigPath, group: String, def: ParamDef, owner: (&'static str, &str)| out.push(ParamEntry { path, group, def, owner: (owner.0, owner.1.to_string()) });
    match cfg.render_mode {
        RenderMode::Escape => {
            let e = &cfg.escape;
            let formula_kind = match crate::escape::choose::formula_family(&e.formula) {
                Some(crate::escape::choose::Family::Field) => "field",
                Some(crate::escape::choose::Family::Solid) => "solid",
                _ => "formula",
            };
            if let Some((_, ps)) = crate::escape::owner_params(e, ParamOf::Formula) {
                for p in ps {
                    push(ConfigPath::EscapeFormulaParam { param: p.name.to_string() }, "formula".into(), p.clone(), (formula_kind, &e.formula));
                }
            }
            if let Some((_, ps)) = crate::escape::owner_params(e, ParamOf::Coloring) {
                for p in ps {
                    push(ConfigPath::EscapeColoringParam { param: p.name.to_string() }, "coloring".into(), p.clone(), ("coloring", &e.coloring));
                }
            }
            if !e.layer.coloring.is_empty() {
                if let Some(l) = crate::escape::layer_of(e) {
                    for p in l.parameters {
                        push(ConfigPath::EscapeLayerParam { param: p.name.to_string() }, "layer".into(), p.clone(), ("coloring", &e.layer.coloring));
                    }
                }
            }
            if !e.lens.is_empty() {
                for p in variation_params(&e.lens) {
                    push(ConfigPath::EscapeLensParam { param: p.name.to_string() }, "lens".into(), p, ("variation", &e.lens));
                }
            }
            for (index, t) in e.transforms.iter().enumerate() {
                for p in variation_params(&t.variation) {
                    push(ConfigPath::EscapeTransformParam { index, param: p.name.to_string() }, format!("transformation {index}: {}", t.variation), p, ("variation", &t.variation));
                }
            }
        }
        RenderMode::Simulation => {
            let s = &cfg.sim;
            if s.layers.is_empty() {
                for p in crate::sim::model_or_default(&s.model).parameters {
                    push(ConfigPath::SimModelParam { param: p.name.to_string() }, "model".into(), p.clone(), ("sim_model", &s.model));
                }
            } else {
                for (layer, l) in s.layers.iter().enumerate() {
                    for p in crate::sim::model_or_default(&l.model).parameters {
                        push(ConfigPath::SimLayerParam { layer, param: p.name.to_string() }, format!("layer {layer}: {}", l.model), p.clone(), ("sim_model", &l.model));
                    }
                }
            }
            if s.color_layers.is_empty() {
                for p in crate::sim::coloring_or_default(&s.coloring).parameters {
                    push(ConfigPath::SimColoringParam { param: p.name.to_string() }, "coloring".into(), p.clone(), ("sim_coloring", &s.coloring));
                }
            } else {
                for (index, l) in s.color_layers.iter().enumerate() {
                    for p in crate::sim::coloring_or_default(&l.coloring).parameters {
                        push(ConfigPath::SimColorLayerParam { index, param: p.name.to_string() }, format!("color layer {index}: {}", l.coloring), p.clone(), ("sim_coloring", &l.coloring));
                    }
                }
            }
        }
        RenderMode::TwoD | RenderMode::ThreeD => {
            type MakePath = fn(usize, String, String) -> ConfigPath;
            let lists: [(&str, &[crate::scene::transforms::Transform], MakePath); 3] = [
                ("transform", &cfg.flame.transforms, |index, variation, param| ConfigPath::TransformVariationParam { index, variation, param }),
                ("linked transform", &cfg.flame.linked_transforms, |index, variation, param| ConfigPath::LinkedTransformVariationParam { index, variation, param }),
                ("final transform", &cfg.flame.final_transforms, |index, variation, param| ConfigPath::FinalTransformVariationParam { index, variation, param }),
            ];
            for (what, list, make) in lists {
                for (index, t) in list.iter().enumerate() {
                    // In the panel's order -- never the map's.
                    let names = t.ordered_variation_names(&crate::variations::global_registry());
                    for v in &names {
                        for p in variation_params(v) {
                            push(make(index, v.clone(), p.name.to_string()), format!("{what} {index}: {v}"), p, ("variation", v));
                        }
                    }
                }
            }
        }
    }
    for (index, e) in cfg.color_effects.iter().enumerate() {
        for p in effect_params(e) {
            push(ConfigPath::ColorEffectParam { index, param: p.name.to_string() }, format!("color effect {index}: {}", e.effect_type), p, ("effect", &e.effect_type));
        }
    }
    for (index, e) in cfg.density_effects.iter().enumerate() {
        for p in effect_params(e) {
            push(ConfigPath::DensityEffectParam { index, param: p.name.to_string() }, format!("density effect {index}: {}", e.effect_type), p, ("effect", &e.effect_type));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every parameter a config lists names its own definition, for each
    /// engine: an escape formula and colouring, a simulation, a flame's
    /// variations.
    #[test]
    fn every_listed_parameter_names_its_definition() {
        let presets = crate::resources::presets::load_embedded_presets().expect("presets");
        for mode in [RenderMode::Escape, RenderMode::Simulation, RenderMode::TwoD] {
            let cfg = presets.iter().find(|c| c.render_mode == mode).expect("a preset of each engine");
            let entries = param_entries(cfg);
            assert!(!entries.is_empty(), "{mode:?} lists parameters");
            for e in &entries {
                assert_eq!(param_def(cfg, &e.path).as_ref(), Some(&e.def), "{}", e.path.to_string_key());
                // Its key reads back as the same path: what the session's
                // `set` and `describe` take.
                assert_eq!(ConfigPath::from_string_key(&e.path.to_string_key()).as_ref(), Some(&e.path), "{}", e.path.to_string_key());
            }
        }
        let cfg = FractalConfig::default();
        assert_eq!(param_def(&cfg, &ConfigPath::Zoom), None, "not a parameter");
        assert_eq!(param_def(&cfg, &ConfigPath::EscapeFormulaParam { param: "no_such".into() }), None);
    }
}
