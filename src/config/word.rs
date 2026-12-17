//! **32-bit parameters by their bare name**, on every parameter path
//! (docs/archive/projects/exact-u32-parameters.md). A script's `u32(...)` or
//! `i32(...)` parameter is two halves in its owner's map (`params::Half`;
//! `name.hi` / `name.lo`, a variation's `name_hi` / `name_lo`), which every
//! path stores, packs and draws as two numbers. Here its bare name is the
//! whole value: [`at`] finds the word a path names in the definitions of
//! what owns the path -- the formula, a colouring, a variation, an effect,
//! a simulation's model or colouring -- and `config::apply` turns a write
//! of it into its two halves' writes, `get_value` composes a read.

use super::{ConfigPath, ConfigValue, FractalConfig};
use crate::params::{word_param, ParamDef, WordParam};

impl ConfigPath {
    /// The parameter a parameter path names (a formula's, a colouring's,
    /// a variation's, an effect's, a simulation's); `None` for any other.
    pub fn param_name(&self) -> Option<&str> {
        use ConfigPath as P;
        match self {
            P::EscapeFormulaParam { param }
            | P::EscapeColoringParam { param }
            | P::EscapeLayerParam { param }
            | P::EscapeLensParam { param }
            | P::EscapeSolidDistanceParam { param }
            | P::EscapeTransformParam { param, .. }
            | P::TransformVariationParam { param, .. }
            | P::LinkedTransformVariationParam { param, .. }
            | P::FinalTransformVariationParam { param, .. }
            | P::DensityEffectParam { param, .. }
            | P::ColorEffectParam { param, .. }
            | P::SimModelParam { param }
            | P::SimLayerParam { param, .. }
            | P::SimColoringParam { param }
            | P::SimColorLayerParam { param, .. } => Some(param),
            _ => None,
        }
    }

    /// The same path naming parameter `name` instead.
    pub fn with_param(&self, name: &str) -> Option<ConfigPath> {
        let mut p = self.clone();
        use ConfigPath as P;
        match &mut p {
            P::EscapeFormulaParam { param }
            | P::EscapeColoringParam { param }
            | P::EscapeLayerParam { param }
            | P::EscapeLensParam { param }
            | P::EscapeSolidDistanceParam { param }
            | P::EscapeTransformParam { param, .. }
            | P::TransformVariationParam { param, .. }
            | P::LinkedTransformVariationParam { param, .. }
            | P::FinalTransformVariationParam { param, .. }
            | P::DensityEffectParam { param, .. }
            | P::ColorEffectParam { param, .. }
            | P::SimModelParam { param }
            | P::SimLayerParam { param, .. }
            | P::SimColoringParam { param }
            | P::SimColorLayerParam { param, .. } => *param = name.to_string(),
            _ => return None,
        }
        Some(p)
    }
}

/// The 32-bit parameter `path` names by its bare name, looked up in what
/// owns the path; `None` where it names none (any other parameter, a half,
/// any other path).
pub fn at(config: &FractalConfig, path: &ConfigPath) -> Option<WordParam> {
    use crate::escape::ParamOf;
    use ConfigPath as P;
    let name = path.param_name()?;
    let from = |defs: &[ParamDef]| word_param(defs, name);
    let escape = |of: ParamOf| crate::escape::owner_params(&config.escape, of).and_then(|(_, ps)| from(ps));
    let variation = |v: &str| crate::variations::global_registry().get(v).and_then(|info| word_param(&info.parameters, name));
    let effect = |ty: &str| crate::effects::global_effect_registry().get(ty).and_then(|e| word_param(&e.parameters, name));
    match path {
        P::EscapeFormulaParam { .. } => escape(ParamOf::Formula),
        P::EscapeColoringParam { .. } => escape(ParamOf::Coloring),
        P::EscapeLayerParam { .. } => crate::escape::layer_of(&config.escape).and_then(|l| from(l.parameters)),
        P::EscapeLensParam { .. } => variation(&config.escape.lens),
        P::EscapeTransformParam { index, .. } => config.escape.transforms.get(*index).and_then(|t| variation(&t.variation)),
        P::TransformVariationParam { variation: v, .. } | P::LinkedTransformVariationParam { variation: v, .. } | P::FinalTransformVariationParam { variation: v, .. } => {
            variation(v)
        }
        P::DensityEffectParam { index, .. } => config.density_effects.get(*index).and_then(|e| effect(&e.effect_type)),
        P::ColorEffectParam { index, .. } => config.color_effects.get(*index).and_then(|e| effect(&e.effect_type)),
        P::SimModelParam { .. } => from(crate::sim::model_or_default(&config.sim.model).parameters),
        P::SimLayerParam { layer, .. } => config.sim.layers.get(*layer).and_then(|l| from(crate::sim::model_or_default(&l.model).parameters)),
        P::SimColoringParam { .. } => from(crate::sim::coloring_or_default(&config.sim.coloring).parameters),
        P::SimColorLayerParam { index, .. } => {
            config.sim.color_layers.get(*index).and_then(|l| from(crate::sim::coloring_or_default(&l.coloring).parameters))
        }
        _ => None,
    }
}

/// A 32-bit parameter's word, as a value gives one: a u32 or an int (an
/// `i32`'s may be negative: its bits), a whole float in range, or text
/// (hex, or decimal). `None` for anything else.
pub fn value_of(v: &ConfigValue, signed: bool) -> Option<u32> {
    let whole = |f: f64| f.fract() == 0.0;
    match v {
        ConfigValue::UInt(u) => Some(*u),
        ConfigValue::UInt64(u) => u32::try_from(*u).ok(),
        ConfigValue::Int(i) if signed => Some(*i as u32),
        ConfigValue::Int(i) => u32::try_from(*i).ok(),
        ConfigValue::Float(f) => {
            let f = f64::from(*f);
            match signed {
                true if whole(f) && f >= f64::from(i32::MIN) && f <= f64::from(i32::MAX) => Some(f as i32 as u32),
                false if whole(f) && f >= 0.0 && f <= f64::from(u32::MAX) => Some(f as u32),
                _ => None,
            }
        }
        ConfigValue::String(s) => crate::params::parse_word_as(s, signed),
        _ => None,
    }
}

/// A word as `get_value` gives it: a `UInt`, an `i32`'s an `Int`.
pub fn config_value(word: u32, signed: bool) -> ConfigValue {
    if signed {
        ConfigValue::Int(word as i32)
    } else {
        ConfigValue::UInt(word)
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{ConfigManager, ConfigPath, ConfigValue, FractalConfig};
    use crate::params::{word_param, ParamDef};

    /// A `u32` and an `i32`, written into a kind's `PARAMS` (or a new one).
    fn with_words(src: &str) -> String {
        const WORDS: &str = "    u: #{ value: u32(0x9abcdef0), caption: \"U\" },\n    s: #{ value: i32(-123456789), caption: \"S\" },\n";
        if src.contains("const PARAMS = #{\n") {
            src.replacen("const PARAMS = #{\n", &format!("const PARAMS = #{{\n{WORDS}"), 1)
        } else {
            format!("const PARAMS = #{{\n{WORDS}}};\n{src}")
        }
    }

    fn check(kind: &str, defs: &[ParamDef]) {
        let u = word_param(defs, "u").unwrap_or_else(|| panic!("{kind}: no u32 among {:?}", defs.iter().map(|d| &d.name).collect::<Vec<_>>()));
        assert_eq!((u.default, u.signed), (0x9abc_def0, false), "{kind}");
        let s = word_param(defs, "s").unwrap_or_else(|| panic!("{kind}: no i32"));
        assert_eq!((s.default as i32, s.signed), (-123_456_789, true), "{kind}");
    }

    /// **Every GPU kind takes a `u32` and an `i32` parameter**
    /// (exact-u32-parameters.md): a simulation's colouring and model, an
    /// effect and a variation (whose halves are `name_hi` / `name_lo`, its
    /// keys holding a dot already) each give the two halves of each, the
    /// variation's on the wire as `u32_hi` ... `i32_lo`.
    #[test]
    fn every_kind_takes_a_32_bit_parameter() {
        let c = crate::sim::custom::compile(&with_words(include_str!("../../assets/sim/occupancy.rhai")), "rhai_words_coloring_test").unwrap();
        check("a simulation's colouring", c.parameters);
        let m = crate::sim::custom::compile_model(&with_words(include_str!("../../assets/sim/cyclic_ca.rhai")), "rhai_words_model_test").unwrap();
        check("a simulation's model", m.parameters);
        // The effect and the variation read both words, so their shaders
        // compose them (an unread parameter is not read at all).
        let effect_src = with_words(include_str!("../../assets/effects/vignette.rhai")).replace("amount: p.intensity }", "amount: p.intensity + 1e-30 * (p.u ^ u32(p.s)).to_float() }");
        let variation_src = with_words(include_str!("../../assets/variations/twins/acosh.rhai")).replace("complex(sign_flip * two_over_pi * log_re", "complex(1e-30 * (p.u ^ u32(p.s)).to_float() + sign_flip * two_over_pi * log_re");
        let e = crate::effects::custom::compile(&effect_src, crate::provenance::Provenance::Builtin).unwrap();
        check("an effect", &e.parameters);
        let v = crate::variations::custom::compile(&variation_src).unwrap();
        let wire: Vec<(String, String)> = v.parameters.iter().map(|p| (p.name.clone(), serde_json::to_value(&p.param_type).unwrap().as_str().unwrap_or("").to_string())).collect();
        assert_eq!(wire[..4], [("u_hi".into(), "u32_hi".into()), ("u_lo".into(), "u32_lo".into()), ("s_hi".into(), "i32_hi".into()), ("s_lo".into(), "i32_lo".into())]);
        let defs: Vec<ParamDef> = v.parameters.iter().map(|p| crate::params::from_api(p, (-10.0, 10.0))).collect();
        assert!(word_param(&defs, "u").is_some_and(|w| !w.signed) && word_param(&defs, "s").is_some_and(|w| w.signed), "a variation's, through the wire");

        // Each composes the words in its own shader, which naga accepts
        // (a simulation's are validated as they compile, above): the
        // effect's (a built-in's skips that) and the variation's, both
        // reading the slots through their own functions.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let crate::effects::EffectSource::Owned(wgsl) = &e.source else { panic!("an effect compiled from Rhai owns its WGSL") };
            assert!(wgsl.contains("<< 16u) | u32(") && wgsl.contains("bitcast<i32>((u32("), "the effect's");
            // Whole, with the chain's own functions, as the built-ins are
            // validated (`every_built_in_effect_validates`).
            let full = crate::renderer::effect_chain::effect_wgsl(&e.source);
            let module = wgpu::naga::front::wgsl::parse_str(&full).unwrap_or_else(|x| panic!("{}", x.emit_to_string(&full)));
            wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all()).validate(&module).unwrap();
            let program = crate::lang::rhai::transformation(&variation_src).unwrap();
            let w = crate::lang::wgsl::variation(Some(&program), None, "words_test").unwrap();
            assert!(w.wgsl_3d.contains("<< 16u) | u32(") && w.wgsl_3d.contains("bitcast<i32>((u32("), "the variation's");
            crate::lang::wgsl::validate_variation(&w).unwrap();
        }
    }

    /// **A simulation's words by their bare names, through the config**:
    /// the model's `i32` set to a negative and read back as one, its halves
    /// in the map; the colouring's `u32` likewise; undoable.
    #[test]
    fn a_simulations_words_set_whole_through_the_config() {
        use crate::config::escape::{CustomDialect, CustomSource};
        let model = with_words(include_str!("../../assets/sim/cyclic_ca.rhai"));
        let coloring = with_words(include_str!("../../assets/sim/occupancy.rhai"));
        let src = |s: &str| CustomSource { dialect: CustomDialect::Rhai, entry: crate::lang::rhai::title(s).unwrap_or_default(), source: s.into(), variations: Vec::new() };
        let mut config = FractalConfig { render_mode: crate::scene::transforms::RenderMode::Simulation, ..FractalConfig::default() };
        config.sim.model = crate::sim::custom::name_of(&model);
        config.sim.custom_model = Some(src(&model));
        config.sim.coloring = crate::sim::custom::name_of(&coloring);
        config.sim.custom_coloring = Some(src(&coloring));
        crate::sim::custom::ensure(&config.sim);
        let mut mgr = ConfigManager::new(config);
        let s = ConfigPath::SimModelParam { param: "s".into() };
        assert_eq!(mgr.get_value(&s).unwrap(), ConfigValue::Int(-123_456_789), "the default");
        mgr.update_param(s.clone(), ConfigValue::Int(i32::MIN)).unwrap();
        assert_eq!(mgr.get_value(&s).unwrap(), ConfigValue::Int(i32::MIN));
        let p = &mgr.active_config().sim.model_params;
        assert_eq!((p.get("s.hi"), p.get("s.lo")), (Some(&32768.0), Some(&0.0)));
        mgr.update_param(s.clone(), ConfigValue::String("-1".into())).unwrap();
        assert_eq!(mgr.get_value(&s).unwrap(), ConfigValue::Int(-1));
        assert!(mgr.update_param(s.clone(), ConfigValue::String("2147483648".into())).is_err(), "past an i32");
        let u = ConfigPath::SimColoringParam { param: "u".into() };
        mgr.update_param(u.clone(), ConfigValue::UInt(0xffff_ffff)).unwrap();
        assert_eq!(mgr.get_value(&u).unwrap(), ConfigValue::UInt(0xffff_ffff));
        mgr.undo().unwrap();
        assert_eq!(mgr.get_value(&u).unwrap(), ConfigValue::UInt(0x9abc_def0), "undone");
    }

    /// **A track's `u32` / `i32` is one exact integer**: a track's values
    /// are f64 and reach the script as Rhai's ints, so no halves -- an int
    /// parameter over the type's range, its default exact.
    #[test]
    fn a_tracks_words_are_exact_integers() {
        let track = "const PARAMS = #{ u: #{ value: u32(0xffffffff) }, s: #{ value: i32(-2147483648) } };\n\
                     const INFO = #{ title: \"Words\" };\nconst TARGETS = #{ zoom: \"add\" };\nfn value(t, p, ctx) { #{ zoom: 0.0 } }\n";
        let d = crate::animation::script::declare(track).unwrap();
        let kinds: Vec<(String, crate::params::ParamKind)> = d.params.iter().map(|p| (p.name.to_string(), p.kind.clone())).collect();
        assert!(matches!(&kinds[..], [(s, crate::params::ParamKind::Int { default: -2147483648, min: -2147483648, max: 2147483647, .. }), (u, crate::params::ParamKind::Int { default: 4294967295, min: 0, max: 4294967295, .. })] if s == "s" && u == "u"), "{kinds:?}");
        assert!(crate::animation::script::declare(&track.replace("u32(0xffffffff)", "u32(-1)")).is_err(), "out of range");
    }
}
