//! What a script's finished config says about its parameters: one that
//! nothing has, and a whole number given a fraction. Both did nothing, or
//! something else than asked, without a word
//! (docs/main/SCRIPTING-GUIDE.md, *Warnings*).
//!
//! Read off the finished config rather than at each call: a script may
//! set a parameter before it picks what owns it.

use crate::config::{params_of, word, ConfigManager, ConfigPath, ConfigValue, EditingTarget, FractalConfig};
use crate::params::ParamKind;
use crate::scene::transforms::RenderMode;

/// Warnings about the parameters a script left in `cfg`, which it started
/// from `base`: what `base` already held is not the script's.
pub(crate) fn parameters(base: &FractalConfig, cfg: &FractalConfig) -> Vec<String> {
    let mut out = Vec::new();
    let value = |c: &FractalConfig, path: &ConfigPath| match ConfigManager::get_value_from_config(c, path, EditingTarget::Main) {
        Ok(ConfigValue::Float(f)) => Some(f),
        _ => None,
    };
    for e in params_of::param_entries(cfg) {
        if !matches!(e.def.kind, ParamKind::Int { .. }) {
            continue;
        }
        let Some(v) = value(cfg, &e.path) else { continue };
        if v.fract() != 0.0 && value(base, &e.path) != Some(v) {
            out.push(format!("parameter `{}` ({}) is a whole number, and the script set it to {v}", e.def.name, e.group));
        }
    }
    // A simulation takes any name (`escape.param` refuses one the formula
    // does not have).
    if cfg.render_mode == RenderMode::Simulation {
        let s = &cfg.sim;
        // One of the user's own goes by a key made of its source.
        let named = |what: &str, name: &str| if name.starts_with("custom-") { format!("the {what}") } else { format!("`{name}`") };
        let mut held: Vec<(ConfigPath, String)> = Vec::new();
        if s.layers.is_empty() {
            held.extend(s.model_params.keys().map(|p| (ConfigPath::SimModelParam { param: p.clone() }, named("model", &s.model))));
        }
        for (layer, l) in s.layers.iter().enumerate() {
            held.extend(l.model_params.keys().map(|p| (ConfigPath::SimLayerParam { layer, param: p.clone() }, named("model", &l.model))));
        }
        if s.color_layers.is_empty() {
            held.extend(s.coloring_params.keys().map(|p| (ConfigPath::SimColoringParam { param: p.clone() }, named("coloring", &s.coloring))));
        }
        for (index, l) in s.color_layers.iter().enumerate() {
            held.extend(l.coloring_params.keys().map(|p| (ConfigPath::SimColorLayerParam { index, param: p.clone() }, named("coloring", &l.coloring))));
        }
        for (path, owner) in held {
            if value(base, &path).is_none_or(|v| value(cfg, &path) != Some(v)) {
                if let Some(has) = missing(cfg, &path) {
                    out.push(format!("{owner} has no parameter `{}`, so setting it does nothing ({has})", path.param_name().unwrap_or_default()));
                }
            }
        }
    }
    out
}

/// What is wrong with an animation's tracks for the config it plays on:
/// a hand-written `.anim` was played with a misspelt track left out, and
/// nothing said.
pub(crate) fn tracks(cfg: &FractalConfig, animation: &crate::animation::Animation) -> Vec<String> {
    use crate::animation::TrackSource;
    cfg.ensure_sources();
    let named = animation.tracks.iter().filter(|t| {
        // A script's targets are its own, and a subflame's another flame's.
        matches!(t.source, TrackSource::Keyframes { .. } | TrackSource::Signal { .. }) && matches!(t.flame_target, EditingTarget::Main)
    });
    named.filter_map(|t| track(cfg, &t.target)).collect()
}

/// What is wrong with a track on `target` for `cfg`, if its name is no
/// setting, or a parameter nothing has: it moves nothing.
pub(crate) fn track(cfg: &FractalConfig, target: &str) -> Option<String> {
    let Some(path) = ConfigPath::from_string_key(target) else {
        return Some(format!("the track `{target}` names no setting, so it moves nothing"));
    };
    let has = missing(cfg, &path)?;
    Some(format!("the track `{target}` names a parameter the picture does not have, so it moves nothing ({has})"))
}

/// Where `path` names a parameter that nothing in `cfg` has: what there is
/// instead ("it has: a, b"). `None` for one there is, and for a path that
/// is not a parameter's.
fn missing(cfg: &FractalConfig, path: &ConfigPath) -> Option<String> {
    let name = path.param_name()?;
    // A transform's variation may be a Rhai one the config carries, known
    // to no registry yet.
    let on_transform = match path {
        ConfigPath::TransformVariationParam { index, variation, .. } => Some((cfg.flame.transforms.get(*index), variation)),
        ConfigPath::LinkedTransformVariationParam { index, variation, .. } => Some((cfg.flame.linked_transforms.get(*index), variation)),
        ConfigPath::FinalTransformVariationParam { index, variation, .. } => Some((cfg.flame.final_transforms.get(*index), variation)),
        _ => None,
    };
    if let Some((transform, variation)) = on_transform {
        if !transform.is_some_and(|t| t.variations.contains_key(variation)) {
            return Some(format!("the transform has no variation `{variation}`"));
        }
        let defs = super::api::variation_defs(cfg, variation).ok()?;
        let found = defs.iter().any(|d| d.name == name) || crate::params::word_param(&defs, name).is_some();
        return (!found).then(|| it_has(defs.iter().map(|d| d.name.to_string())));
    }
    if params_of::param_def(cfg, path).is_some() || word::at(cfg, path).is_some() {
        return None;
    }
    // A complex parameter in polar form (`EscapeConfig::formula_param`).
    if matches!(path, ConfigPath::EscapeFormulaParam { .. }) {
        let base = name.strip_suffix(".r").or_else(|| name.strip_suffix(".angle"));
        let re = base.and_then(|b| path.with_param(&format!("{b}.re")));
        if re.is_some_and(|p| params_of::param_def(cfg, &p).is_some()) {
            return None;
        }
    }
    let beside = |e: &params_of::ParamEntry| e.path.param_name().and_then(|n| path.with_param(n)).is_some_and(|p| p == e.path);
    Some(it_has(params_of::param_entries(cfg).iter().filter(|e| beside(e)).map(|e| e.def.name.to_string())))
}

fn it_has(names: impl Iterator<Item = String>) -> String {
    let names: Vec<String> = names.collect();
    format!("it has: {}", if names.is_empty() { "none".to_string() } else { names.join(", ") })
}
