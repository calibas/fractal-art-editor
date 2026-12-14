//! A live session's config and its edits, without a GPU: `set`, `get`,
//! `describe`, `keys`, gestures, the config as JSON. Every edit goes
//! through the one setter (`config::apply`, by way of `config::by_name`),
//! bumps the generation and records what the next frame must do
//! ([`Change`]); an edit leaving the config undrawable is refused and
//! changes nothing.

use super::controls;
use crate::config::{by_name, params_of, ConfigManager, ConfigPath, ConfigValue, EditingTarget, FractalConfig, UpdateType};
use crate::scene::transforms::RenderMode;
use serde_json::{json, Value};

/// What the edits since the last frame ask of the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// Nothing: the picture stands.
    #[default]
    None,
    /// The tail again on the picture as it is: a tone-map or effect edit
    /// (a flame's lighting too) keeps its samples.
    Retone,
    /// A flame seen from elsewhere (zoom, pan, rotation, the 3D camera):
    /// the samples start over, the flame as loaded. Other engines restart.
    View,
    /// A new picture.
    Restart,
}

impl Change {
    fn of(update: UpdateType, mode: RenderMode) -> Change {
        match update {
            UpdateType::None => Change::None,
            UpdateType::ToneMappingOnly => Change::Retone,
            // A flame's solid lighting is its shade pass alone; an escape
            // solid's lighting is in its picture.
            UpdateType::ShadingOnly if matches!(mode, RenderMode::TwoD | RenderMode::ThreeD) => Change::Retone,
            UpdateType::ViewOnly if matches!(mode, RenderMode::TwoD | RenderMode::ThreeD) => Change::View,
            _ => Change::Restart,
        }
    }
}

/// What an edit changed: each key it wrote (a track name where it has
/// one) with its value now, and whether the config's list of keys moved
/// (a formula picked, a model changed: the controls to rebuild).
#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    pub changed: Vec<(String, Value)>,
    pub keys_changed: bool,
    /// An animation's track writes a key it changed: the edit is in the
    /// base, and the track's value is what the frames show.
    pub overridden: bool,
}

impl Edited {
    /// `{ changed: [{ key, value }], keys_changed, overridden? }`.
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "changed": self.changed.iter().map(|(k, v)| json!({ "key": k, "value": v })).collect::<Vec<_>>(),
            "keys_changed": self.keys_changed,
        });
        if self.overridden {
            v["overridden"] = true.into();
        }
        v
    }
}

/// A session's config, its generation (one more for every edit that
/// changed anything) and what the next frame must do.
#[derive(Clone, Debug)]
pub struct Doc {
    config: FractalConfig,
    generation: u64,
    pending: Change,
    /// The ids `set_source` gave sources of each kind (a copy of a
    /// built-in's twin has none of its own), kept so each edit is a
    /// version of one script.
    minted: Vec<(crate::lang::EntryKind, String)>,
    /// An animation over the config, at a time (`set_animation`): the
    /// config above is its base.
    timeline: Option<super::timeline::Timeline>,
    /// The kind of the last source `set_source` took (its wire name): a
    /// source that does not parse is checked as that kind.
    source_kind: Option<&'static str>,
}

/// The names a config gives that it cannot draw, as one message.
fn undrawable(config: &FractalConfig) -> Option<String> {
    let unknown = crate::renderer::render::unknown_names(config);
    (!unknown.is_empty()).then(|| format!("this config cannot be drawn: no {}", unknown.join(", no ")))
}

/// A float as JSON with the digits it has: an f32's shortest form, not
/// its widening (0.1, not 0.10000000149).
fn float_json(f: f32) -> Value {
    f.to_string().parse::<f64>().map(Value::from).unwrap_or(Value::Null)
}

/// A setter's value as JSON.
fn value_json(v: &ConfigValue) -> Value {
    match v {
        ConfigValue::Unit => Value::Null,
        ConfigValue::Float(f) => float_json(*f),
        ConfigValue::Double(d) => json!(d),
        ConfigValue::Int(i) => json!(i),
        ConfigValue::UInt(u) => json!(u),
        ConfigValue::UInt64(u) => json!(u),
        ConfigValue::Bool(b) => json!(b),
        ConfigValue::String(s) => json!(s),
        ConfigValue::StringList(l) => json!(l),
        ConfigValue::Vec2(x, y) => json!([x, y]),
        ConfigValue::ColorRgb(c) => json!(c.iter().map(|f| float_json(*f)).collect::<Vec<_>>()),
        ConfigValue::ToneMapMode(m) => serde_json::to_value(m).unwrap_or(Value::Null),
        ConfigValue::HighlightMode(m) => serde_json::to_value(m).unwrap_or(Value::Null),
        ConfigValue::ColorMode(m) => serde_json::to_value(m).unwrap_or(Value::Null),
        ConfigValue::PathMapStyle(m) => serde_json::to_value(m).unwrap_or(Value::Null),
        ConfigValue::RenderMode(m) => serde_json::to_value(m).unwrap_or(Value::Null),
        ConfigValue::ToneCurve(c) => serde_json::to_value(c).unwrap_or(Value::Null),
        ConfigValue::Palette(p) => serde_json::to_value(p).unwrap_or(Value::Null),
        ConfigValue::SqueezeMode(m) => serde_json::to_value(m).unwrap_or(Value::Null),
    }
}

/// A parameter's value as JSON: a number, a whole number, a bool, a
/// choice's index, a text, a colour.
fn param_value_json(v: &crate::params::Value) -> Value {
    use crate::params::Value as P;
    match v {
        P::Float(f) => json!(f),
        P::Int(i) => json!(i),
        P::Bool(b) => json!(b),
        P::Choice(i) => json!(i),
        P::Text(t) => json!(t),
        P::Color(c) => json!(c),
    }
}

/// Whether `path` names a parameter (a value in a parameter map), which
/// its owner declares or does not.
fn is_param_path(path: &ConfigPath) -> bool {
    matches!(
        path,
        ConfigPath::EscapeFormulaParam { .. }
            | ConfigPath::EscapeColoringParam { .. }
            | ConfigPath::EscapeLayerParam { .. }
            | ConfigPath::EscapeLensParam { .. }
            | ConfigPath::EscapeSolidDistanceParam { .. }
            | ConfigPath::EscapeTransformParam { .. }
            | ConfigPath::SimModelParam { .. }
            | ConfigPath::SimLayerParam { .. }
            | ConfigPath::SimColoringParam { .. }
            | ConfigPath::SimColorLayerParam { .. }
            | ConfigPath::ColorEffectParam { .. }
            | ConfigPath::DensityEffectParam { .. }
            | ConfigPath::TransformVariationParam { .. }
            | ConfigPath::LinkedTransformVariationParam { .. }
            | ConfigPath::FinalTransformVariationParam { .. }
    )
}

/// The parameter paths a config has, to tell whether an edit moved them.
fn param_paths(config: &FractalConfig) -> (RenderMode, Vec<ConfigPath>) {
    (config.render_mode, params_of::param_entries(config).into_iter().map(|e| e.path).collect())
}

impl Doc {
    /// A session's document for `config`, refused if it names what this
    /// build cannot draw (as the one-off `render()` refuses it).
    pub fn new(config: FractalConfig) -> Result<Self, String> {
        if let Some(why) = undrawable(&config) {
            return Err(why);
        }
        Ok(Doc { config, generation: 0, pending: Change::Restart, minted: Vec::new(), source_kind: None, timeline: None })
    }

    /// [`Doc::new`] from a config's JSON (a `.fae` file's).
    pub fn from_json(config_json: &str) -> Result<Self, String> {
        let config = FractalConfig::from_json(config_json).map_err(|e| format!("config did not parse: {e}"))?;
        Self::new(config)
    }

    /// The config a frame draws: with an animation, its base with the
    /// tracks at the session's time; else the config.
    pub fn config(&self) -> &FractalConfig {
        self.timeline.as_ref().map_or(&self.config, |t| t.shown())
    }

    /// The config edits change: with an animation, its base.
    pub fn config_base(&self) -> &FractalConfig {
        &self.config
    }

    /// `set_animation(anim_json?, fps)`: an animation over the config,
    /// which becomes its base, at time zero -- or none. Its description,
    /// `{ duration, loop_mode, fps, tracks: [{ target, kind }], warnings }`.
    pub fn set_animation(&mut self, animation: Option<&str>, fps: Option<u32>) -> Result<Value, String> {
        let Some(json) = animation else {
            self.timeline = None;
            self.mark(Change::Restart);
            return Ok(Value::Null);
        };
        let animation = crate::animation::Animation::from_json(json).map_err(|e| format!("the animation did not parse: {e}"))?;
        let timeline = super::timeline::Timeline::new(animation, &self.config, fps.unwrap_or(super::timeline::DEFAULT_FPS));
        if let Some(why) = undrawable(timeline.shown()) {
            return Err(why);
        }
        let info = timeline.info();
        self.timeline = Some(timeline);
        self.mark(Change::Restart);
        Ok(info)
    }

    /// Move the animation to `t` seconds (wrapped by its loop mode): the
    /// next frame draws what the tracks' moved values ask, as edits of
    /// their keys would.
    pub fn set_time(&mut self, t: f64) -> Result<(), String> {
        let mode = self.config.render_mode;
        let Some(timeline) = self.timeline.as_mut() else { return Err("no animation: set_animation first".into()) };
        let moved = timeline.set_time(t, &self.config);
        let change = moved
            .iter()
            .map(|k| by_name::path_named(k).map_or(Change::Restart, |p| Change::of(p.update_type(), mode)))
            .max()
            .unwrap_or(Change::None);
        self.mark(change);
        Ok(())
    }

    /// The animation's time, if there is one.
    pub fn time(&self) -> Option<f64> {
        self.timeline.as_ref().map(|t| t.time())
    }

    /// The animation's frame grid, if there is one.
    pub fn fps(&self) -> Option<u32> {
        self.timeline.as_ref().map(|t| t.fps())
    }

    /// The animation's motion-blur moments at its time, for
    /// `Frames::set_moments`: none unless motion blur is on.
    pub fn moments(&self) -> Vec<FractalConfig> {
        self.timeline.as_ref().map(|t| t.moments().to_vec()).unwrap_or_default()
    }

    /// Motion blur on or off, over the animation's own setting: the
    /// resting picture becomes the mean over the shutter.
    pub fn set_motion_blur(&mut self, on: bool) -> Result<(), String> {
        let Some(timeline) = self.timeline.as_mut() else { return Err("no animation: set_animation first".into()) };
        if timeline.motion_blur() != on {
            timeline.set_motion_blur(on, &self.config);
            self.mark(Change::Restart);
        }
        Ok(())
    }

    /// The animation's frame, for `Frames::set_timeline`: its time, and
    /// whether a track drives the simulation's step count.
    pub fn timeline_frame(&self) -> Option<super::TimelineFrame> {
        self.timeline.as_ref().map(|t| super::TimelineFrame { time: t.time(), steps_follow_time: t.animates("Sim.Steps") })
    }

    /// Whether an animation's track writes `key`.
    pub fn animated(&self, key: &str) -> bool {
        self.timeline.as_ref().is_some_and(|t| t.animates(key))
    }

    fn mark(&mut self, change: Change) {
        if change != Change::None {
            self.generation += 1;
            self.pending = self.pending.max(change);
        }
    }

    /// One more for every edit that changed anything.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// What the edits since the last call ask of the next frame, and
    /// nothing pending after it. A new document asks for a restart.
    pub fn take_change(&mut self) -> Change {
        std::mem::take(&mut self.pending)
    }

    /// Owe the next frame at least `change`: what a frame that failed
    /// had taken (`take_change`) and did not draw.
    pub fn require(&mut self, change: Change) {
        self.pending = self.pending.max(change);
    }

    /// `set_source(source)`: a script being edited in place of the one
    /// of its kind the config runs (`session::source`). Checked first as
    /// `compile()` checks it: with errors, the config is left as it was
    /// (the last good version keeps drawing) and the check is the answer,
    /// `{ ok: false, errors: [{ line, column, message, stage }] }`. Else
    /// `{ ok: true, ... }`, with `id_minted` when a variation or effect
    /// was given an id of its own to have versions under. An error for a
    /// source with no picture (a generator, modifier, track or planner) or
    /// one this config has nothing to put in place of.
    pub fn set_source(&mut self, source: &str) -> Result<Value, String> {
        // Checked first, as the kind it says it is -- or, mid-typing, when
        // it does not parse and so says nothing, as the kind last set: the
        // errors, with their lines, are what the editor shows.
        let wire = crate::storage::library::rhai_kind(source).wire().or(self.source_kind).unwrap_or_default();
        let checked = crate::storage::library::compile_json_gpu(wire, source);
        let mut answer: Value = serde_json::from_str(&checked).map_err(|e| format!("the check's answer: {e}"))?;
        if answer.get("ok").and_then(Value::as_bool) != Some(true) {
            return Ok(answer);
        }
        let Some(kind) = crate::lang::rhai::kind_of(source) else {
            return Err(match crate::storage::library::rhai_kind(source).wire() {
                Some(k) => format!("a {k} has no picture of its own: it runs in the script module"),
                None => "not a script this renderer draws: it has none of the functions a kind is known by".into(),
            });
        };
        let minted = self.minted.iter().find(|(k, _)| *k == kind).map(|(_, id)| id.clone());
        let swapped = super::source::swap(&self.config, kind, source, minted.as_deref())?;
        self.commit(swapped.config, Change::Restart)?;
        self.source_kind = crate::storage::library::rhai_kind(source).wire();
        if let Some(id) = swapped.minted {
            if minted.is_none() {
                self.minted.push((kind, id.clone()));
            }
            answer["id_minted"] = Value::String(id);
        }
        Ok(answer)
    }

    /// The whole config, as a file holds it.
    pub fn config_json(&self) -> Result<String, String> {
        self.config.to_json().map_err(|e| e.to_string())
    }

    /// Keep `next` as the config, if it can be drawn, recording `change`.
    fn commit(&mut self, next: FractalConfig, change: Change) -> Result<(), String> {
        if change == Change::Restart {
            if let Some(why) = undrawable(&next) {
                return Err(why);
            }
        }
        self.config = next;
        if let Some(t) = self.timeline.as_mut() {
            t.rebase(&self.config);
        }
        self.mark(change);
        Ok(())
    }

    /// Set `key` (a track name, `"Escape.MaxIter"`, or a file field name,
    /// `"escape.max_iter"`) to `value`. A parameter takes its kind's value
    /// (a number, a bool, a choice by name or index); an escape formula or
    /// colouring is picked as the panel picks it (`escape::choose`); a
    /// palette is the object a file holds or a library palette's name.
    pub fn set(&mut self, key: &str, value: &Value) -> Result<Edited, String> {
        use crate::escape::choose;
        let before = param_paths(&self.config);
        let mode = self.config.render_mode;
        let path = by_name::path_named(key);
        let mut next = self.config.clone();
        let named = |v: &Value| v.as_str().map(str::to_string).ok_or_else(|| format!("`{key}` takes a name (a string)"));
        let change = match &path {
            Some(ConfigPath::EscapeFormula) => {
                let name = named(value)?;
                if choose::formula_family(&name).is_none() {
                    return Err(format!("no escape formula `{name}`"));
                }
                choose::choose_formula(&mut next, &name, None);
                Change::Restart
            }
            Some(ConfigPath::EscapeColoring) => {
                let name = named(value)?;
                let family = choose::coloring_family(&name).ok_or_else(|| format!("no escape colouring `{name}`"))?;
                if let Some(why) = choose::family_mismatch(&next, &name, family) {
                    return Err(why);
                }
                choose::enter(&mut next);
                choose::pick_coloring(&mut next, &name);
                Change::Restart
            }
            Some(ConfigPath::Palette) if value.is_string() => {
                let name = named(value)?;
                let palette = crate::scene::palette::global_palette_library()
                    .read()
                    .ok()
                    .and_then(|l| l.iter().find(|p| p.name == name).cloned())
                    .ok_or_else(|| format!("no palette `{name}` in the library"))?;
                crate::config::apply(&mut next, EditingTarget::Main, &ConfigPath::Palette, ConfigValue::Palette(palette)).map_err(|e| format!("`{key}`: {e}"))?;
                Change::of(ConfigPath::Palette.update_type(), mode)
            }
            Some(p) if is_param_path(p) => {
                let def = params_of::param_def(&next, p).ok_or_else(|| format!("`{key}`: no such parameter in this config"))?;
                // A whole number may arrive as a whole float, as the
                // setter takes a count (`by_name`).
                let whole = match (&def.kind, value.as_f64()) {
                    (crate::params::ParamKind::Int { .. }, Some(f)) if !value.is_i64() && f.fract() == 0.0 && f.abs() < 9.0e15 => Some(json!(f as i64)),
                    _ => None,
                };
                let v = crate::params::parse(&def, crate::params::Given::Json(whole.as_ref().unwrap_or(value))).map_err(|e| format!("`{key}`: {e}"))?;
                let slot = def.kind.to_slot(&v);
                crate::config::apply(&mut next, EditingTarget::Main, p, ConfigValue::Float(slot)).map_err(|e| format!("`{key}`: {e}"))?;
                Change::of(p.update_type(), mode)
            }
            Some(p) => {
                if by_name::apply_json(&mut next, p, value).map_err(|e| format!("`{key}`: {e}"))? {
                    Change::of(p.update_type(), mode)
                } else {
                    // A group the panels make whole, by its file name; a
                    // value that is none of the path's kind changes nothing.
                    match by_name::set(&mut next, key, value.clone())? {
                        by_name::Applied::Changed => Change::Restart,
                        by_name::Applied::NoVisibleChange => return Err(format!("`{key}` does not take {value}")),
                    }
                }
            }
            None => match by_name::set(&mut next, key, value.clone())? {
                by_name::Applied::Changed => Change::Restart,
                by_name::Applied::NoVisibleChange => return Err(format!("`{key}` is no setting of this config")),
            },
        };
        self.commit(next, change)?;
        let shown = path.as_ref().map(ConfigPath::to_string_key).unwrap_or_else(|| key.to_string());
        let value_now = self.get(&shown).unwrap_or_else(|_| value.clone());
        let overridden = self.animated(&shown);
        Ok(Edited { changed: vec![(shown, value_now)], keys_changed: param_paths(&self.config) != before, overridden })
    }

    /// The value of `key` now, as JSON: a parameter's in its kind (a
    /// choice by index), a default too; any other field as the file holds
    /// it.
    pub fn get(&self, key: &str) -> Result<Value, String> {
        if let Some(path) = by_name::path_named(key) {
            let read = ConfigManager::get_value_from_config(self.config(), &path, EditingTarget::Main);
            if let Some(def) = params_of::param_def(self.config(), &path) {
                let slot = match read {
                    Ok(ConfigValue::Float(f)) => f,
                    _ => def.slot_default(),
                };
                return Ok(param_value_json(&def.kind.from_slot(slot)));
            }
            match read {
                Ok(v) => return Ok(value_json(&v)),
                Err(crate::config::ConfigError::InvalidIndex) => return Err(format!("`{key}`: this config has no such element")),
                Err(_) => {}
            }
        }
        let root = serde_json::to_value(self.config()).map_err(|e| e.to_string())?;
        by_name::json_at(&root, key)
            .cloned()
            .ok_or_else(|| format!("`{key}`: no such setting (a file field at its default is left out of the file: name it by its track name)"))
    }

    /// What `key` holds: a parameter's definition, or a control's
    /// (`session::controls`): `{ type, key, label, default?, min?, max?,
    /// options?, angle? }`.
    pub fn describe(&self, key: &str) -> Result<Value, String> {
        let path = by_name::path_named(key).ok_or_else(|| format!("no setting `{key}`"))?;
        let track = path.to_string_key();
        if let Some(def) = params_of::param_def(self.config(), &path) {
            let mut v = crate::params::script_json(&def);
            v["key"] = json!(track);
            if let crate::params::ParamKind::Float { angle: true, unit, .. } = def.kind {
                v["angle"] = json!(match unit {
                    crate::params::AngleUnit::Degrees => "degrees",
                    crate::params::AngleUnit::Radians => "radians",
                    crate::params::AngleUnit::Turns => "turns",
                });
            }
            if self.animated(&track) {
                v["animated"] = true.into();
            }
            return Ok(v);
        }
        match controls::control(&track) {
            Some(c) => {
                let mut v = controls::describe(c, self.config());
                if self.animated(&track) {
                    v["animated"] = true.into();
                }
                Ok(v)
            }
            None => Err(format!("`{key}` is no control or parameter this session describes")),
        }
    }

    /// The controls and parameters this config has, in panel order:
    /// `[{ key, group, label, owner? }]` -- a parameter's `owner` is what
    /// it is of, `{ kind, name }` (`params_of::ParamEntry::owner`), so a
    /// page can put an item's own first.
    pub fn keys(&self) -> Value {
        let mode = self.config().render_mode;
        let mut out: Vec<Value> = controls::CONTROLS
            .iter()
            .filter(|c| c.engines.contains(&mode))
            .map(|c| json!({ "key": c.key, "group": c.group, "label": c.label }))
            .collect();
        out.extend(params_of::param_entries(self.config()).into_iter().map(|e| {
            json!({ "key": e.path.to_string_key(), "group": e.group, "label": e.def.label, "owner": { "kind": e.owner.0, "name": e.owner.1 } })
        }));
        // A key an animation's track writes says so.
        for v in out.iter_mut() {
            if v["key"].as_str().is_some_and(|k| self.animated(k)) {
                v["animated"] = true.into();
            }
        }
        Value::Array(out)
    }

    /// Apply a pointer gesture (`session::gesture`) on a canvas `size` in
    /// pixels (the event's own `w`, `h` first).
    pub fn gesture(&mut self, event: &Value, size: Option<[f32; 2]>) -> Result<Edited, String> {
        let Some(edit) = super::gesture::edit_for(&self.config, event, size)? else {
            return Ok(Edited { changed: Vec::new(), keys_changed: false, overridden: false });
        };
        let mode = self.config.render_mode;
        let mut next = self.config.clone();
        let mut change = Change::None;
        let mut keys: Vec<String> = Vec::new();
        for (path, value) in edit.changes {
            crate::config::apply(&mut next, EditingTarget::Main, &path, value).map_err(|e| format!("the gesture's {}: {e}", path.to_string_key()))?;
            change = change.max(Change::of(path.update_type(), mode));
            // Reported as the control shows it: the escape zoom base 10
            // (`controls`), though the gesture writes it base 2.
            let k = match path {
                ConfigPath::EscapeZoomLog2 => ConfigPath::EscapeZoomLog10.to_string_key(),
                _ => path.to_string_key(),
            };
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        self.commit(next, change)?;
        let changed: Vec<(String, Value)> = keys.into_iter().map(|k| (k.clone(), self.get(&k).unwrap_or(Value::Null))).collect();
        let overridden = changed.iter().any(|(k, _)| self.animated(k));
        Ok(Edited { changed, keys_changed: false, overridden })
    }
}
