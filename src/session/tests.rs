//! The session's edits, without a GPU.

use super::*;
use crate::config::{ConfigPath, FractalConfig};
use serde_json::{json, Value};

fn escape() -> Doc {
    Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).expect("an escape config")
}

fn sim() -> Doc {
    Doc::from_json(include_str!("../../tests/visual/configs/sim/brusselator-turing.fae")).expect("a simulation config")
}

/// A flame whose first transform has julian (two parameters) beside its
/// own variations.
fn flame() -> Doc {
    let mut cfg = FractalConfig::default();
    let mut t = crate::scene::transforms::Transform::new();
    t.set_variation("linear", 1.0);
    t.set_variation("julian", 0.5);
    cfg.flame.transforms.push(t);
    Doc::new(cfg).expect("a flame")
}

/// Both spellings `config::by_name` reads set the same field; each edit
/// that changes anything is one more generation and asks the next frame
/// to restart.
#[test]
fn a_setting_is_set_by_either_name() {
    let mut d = escape();
    assert_eq!(d.take_change(), Change::Restart, "a new document draws a new picture");
    let g = d.generation();
    let e = d.set("Escape.MaxIter", &json!(500)).unwrap();
    assert_eq!(e.changed, vec![("Escape.MaxIter".to_string(), json!(500))]);
    assert!(!e.keys_changed);
    d.set("escape.max_iter", &json!(600)).unwrap();
    assert_eq!(d.config().escape.max_iter, 600);
    assert_eq!(d.get("Escape.MaxIter").unwrap(), json!(600));
    assert_eq!(d.generation(), g + 2);
    assert_eq!(d.take_change(), Change::Restart);
    assert_eq!(d.take_change(), Change::None, "taken");
    // A tone-map edit keeps the picture's samples.
    d.set("Exposure", &json!(2.5)).unwrap();
    assert_eq!(d.take_change(), Change::Retone);
    assert!(d.set("no_such_setting", &json!(1)).is_err());
}

/// A deep zoom keeps its digits through `set` and `get`.
#[test]
fn the_escape_zoom_keeps_its_digits() {
    let mut d = escape();
    d.set("Escape.ZoomLog2", &json!(1_000_000.123_456_789)).unwrap();
    assert_eq!(d.get("Escape.ZoomLog2").unwrap(), json!(1_000_000.123_456_789));
    d.set("Escape.CenterRe", &json!("-0.743643887037158704752191506114774")).unwrap();
    assert_eq!(d.get("Escape.CenterRe").unwrap(), json!("-0.743643887037158704752191506114774"));
}

/// Picking a formula does the panel's pick: a field lands on its preset
/// with a field colouring, and the controls' keys move. A colouring of
/// another family is refused and changes nothing.
#[test]
fn a_formula_is_picked_as_the_panel_picks_it() {
    let mut d = escape();
    let mut direct = d.config().clone();
    crate::escape::choose::choose_formula(&mut direct, "weierstrass", None);
    let e = d.set("Escape.Formula", &json!("weierstrass")).unwrap();
    assert!(e.keys_changed, "a field's parameters replace the formula's");
    assert_eq!(serde_json::to_value(d.config()).unwrap(), serde_json::to_value(&direct).unwrap());
    assert!(crate::escape::fields::find_field_coloring(&d.config().escape.coloring).is_some());

    let g = d.generation();
    let err = d.set("Escape.Coloring", &json!("smooth")).unwrap_err();
    assert!(err.contains("colours an escape-time formula"), "{err}");
    assert_eq!(d.generation(), g, "nothing changed");
    assert!(d.set("Escape.Formula", &json!("no_such_formula")).is_err());
}

/// A parameter takes its kind's value -- a number, a bool, a choice by
/// name or index -- and reads back in that kind, its default when the
/// config does not hold it.
#[test]
fn a_parameter_takes_its_kinds_value() {
    // A parameter the config does not hold reads as its default.
    let mut cfg = escape().config().clone();
    cfg.escape.formula_params.clear();
    cfg.escape.coloring_params.clear();
    let mut d = Doc::new(cfg).unwrap();
    let entries = crate::config::params_of::param_entries(d.config());
    let float = entries.iter().find(|e| matches!(e.def.kind, crate::params::ParamKind::Float { .. })).expect("a float parameter");
    let key = float.path.to_string_key();
    assert_eq!(d.get(&key).unwrap().as_f64().map(|f| f as f32), Some(float.def.slot_default()), "{key}");
    d.set(&key, &json!(0.25)).unwrap();
    assert_eq!(d.get(&key).unwrap(), json!(0.25f32 as f64));
    assert!(d.set("Escape.FormulaParam.no_such", &json!(1)).is_err());
    assert!(d.set(&key, &json!("not a number")).is_err());

    // A choice and a bool, wherever one is (the colourings have both).
    for name in crate::escape::choose::Family::Iterated.colorings() {
        let mut d = escape();
        d.set("Escape.Coloring", &json!(name)).unwrap();
        for e in crate::config::params_of::param_entries(d.config()) {
            let key = e.path.to_string_key();
            match &e.def.kind {
                crate::params::ParamKind::Choice { options, .. } if options.iter().count() > 1 => {
                    d.set(&key, &json!(options.iter().nth(1).unwrap())).unwrap();
                    assert_eq!(d.get(&key).unwrap(), json!(1), "{key} by name");
                    d.set(&key, &json!(0)).unwrap();
                    assert_eq!(d.get(&key).unwrap(), json!(0), "{key} by index");
                }
                crate::params::ParamKind::Bool { default } => {
                    d.set(&key, &json!(!default)).unwrap();
                    assert_eq!(d.get(&key).unwrap(), json!(!default), "{key}");
                }
                _ => {}
            }
        }
    }
}

/// A flame's variation parameter is set through the setter, which a
/// script's `config.set` refuses (the flame is the `flame` object's).
#[test]
fn a_transforms_variation_parameter_is_set() {
    let mut d = flame();
    let key = "Transform.0.VariationParam.julian.power";
    // A whole number, which may arrive as a whole float.
    d.set(key, &json!(3.0)).unwrap();
    assert_eq!(d.get(key).unwrap(), json!(3));
    assert_eq!(d.config().flame.transforms[0].variation_param_or_default("julian", "power"), 3.0);
    assert_eq!(d.take_change(), Change::Restart);
    assert!(d.set("flame.transforms", &json!([])).is_err(), "the flame as JSON stays refused");
}

/// A palette in either shape a file holds, or a library palette by name.
#[test]
fn a_palette_is_set_by_object_or_name() {
    let mut d = escape();
    d.set("Palette", &json!({ "name": "Two", "indexed_colors": "FF0000,0000FF" })).unwrap();
    assert_eq!(d.config().palette.name, "Two");
    d.set("palette", &json!({ "name": "Stops", "stops": [{ "position": 0.0, "color": [1.0, 0.0, 0.0] }, { "position": 1.0, "color": [0.0, 1.0, 0.0] }] }))
        .unwrap();
    assert_eq!(d.config().palette.name, "Stops");
    assert_eq!(d.config().palette.stops.len(), 2);
    let library = crate::scene::palette::global_palette_library().read().unwrap().iter().next().map(|p| p.name.clone()).expect("a library palette");
    d.set("Palette", &json!(library)).unwrap();
    assert_eq!(d.config().palette.name, library);
    assert!(d.set("Palette", &json!("no such palette")).is_err());
    assert!(d.set("Palette", &json!({ "name": "Broken" })).is_err(), "neither colours nor stops");
    assert_eq!(d.config().palette.name, library, "unchanged");
}

/// Every key a config lists describes itself and reads back, for each
/// engine; a key that is neither a control nor a parameter is an error.
#[test]
fn every_key_describes_itself() {
    for d in [escape(), sim(), flame()] {
        let keys = d.keys();
        let keys = keys.as_array().expect("an array");
        assert!(keys.len() > 3, "{keys:?}");
        for k in keys {
            let key = k["key"].as_str().unwrap();
            let desc = d.describe(key).unwrap_or_else(|e| panic!("{key}: {e}"));
            assert!(desc["type"].is_string(), "{key}: {desc}");
            assert_eq!(desc["key"], json!(key));
            d.get(key).unwrap_or_else(|e| panic!("{key}: {e}"));
        }
    }
    let d = escape();
    let formula = d.describe("Escape.Formula").unwrap();
    assert_eq!(formula["type"], "choice");
    assert!(formula["options"].as_array().unwrap().iter().any(|o| o == "weierstrass"), "every family's formulas");
    assert_eq!(d.describe("Escape.Rotation").unwrap()["angle"], "radians");
    assert!(d.describe("Escape.Bailout").is_err(), "not a control this session describes");
    assert!(d.describe("no such key").is_err());
}

/// A gesture is the editor's own camera edit, from canvas pixels: the
/// wheel's DOM sign, the cursor as an offset from the centre, a quarter
/// of the motion when fine, the event's own size before any frame.
#[test]
fn a_gesture_is_the_editors_camera_edit() {
    use crate::camera::gesture;
    let d = escape();
    let panel = [800.0f32, 600.0];
    // Wheel up (deltaY < 0) zooms in, about the cursor.
    let event = json!({ "type": "zoom", "wheel": -120.0, "x": 500.0, "y": 200.0 });
    let edit = gesture_edit(d.config(), &event, Some(panel)).unwrap().expect("an edit");
    let direct = gesture::zoom(d.config(), gesture::wheel_factor(120.0), Some([100.0, -100.0]), panel).unwrap();
    assert_eq!(edit.changes, direct.changes);
    // Fine: a quarter of the zoom.
    let fine = gesture_edit(d.config(), &json!({ "type": "zoom", "factor": 16.0, "x": 400.0, "y": 300.0, "fine": true }), Some(panel)).unwrap().unwrap();
    let quarter = gesture::zoom(d.config(), 2.0, Some([0.0, 0.0]), panel).unwrap();
    assert_eq!(fine.changes, quarter.changes);
    // A drag pans; before any frame the event says the canvas's size.
    let event = json!({ "type": "pan", "dx": 30.0, "dy": -10.0 });
    assert!(gesture_edit(d.config(), &event, None).is_err(), "no size");
    let sized = json!({ "type": "pan", "dx": 30.0, "dy": -10.0, "w": 800, "h": 600 });
    assert_eq!(gesture_edit(d.config(), &sized, None).unwrap().unwrap().changes, gesture::pan(d.config(), [30.0, -10.0], panel).unwrap().changes);
    assert!(gesture_edit(d.config(), &json!({ "type": "spin" }), Some(panel)).is_err());
    assert!(gesture_edit(d.config(), &json!({ "type": "zoom", "x": 1, "y": 1 }), Some(panel)).is_err(), "neither wheel nor factor");

    // Through the document: the view keys change, the picture restarts.
    let mut d = escape();
    d.take_change();
    let zoom = d.get("Escape.ZoomLog2").unwrap().as_f64().unwrap();
    let e = d.gesture(&json!({ "type": "zoom", "wheel": -120.0, "x": 400, "y": 300 }), Some(panel)).unwrap();
    // Reported under the control's key, base 10, at full precision.
    let shown = e.changed.iter().find(|(k, _)| k == "Escape.ZoomLog10").map(|(_, v)| v.as_f64().unwrap());
    let now = d.get("Escape.ZoomLog2").unwrap().as_f64().unwrap();
    assert!(now > zoom);
    assert_eq!(shown, Some(now * std::f64::consts::LOG10_2), "{:?}", e.changed);
    assert_eq!(d.take_change(), Change::Restart);
    let home = d.gesture(&json!({ "type": "reset" }), None).unwrap();
    assert!(!home.changed.is_empty());
}

/// A config this build cannot draw is refused at the start, as `render()`
/// refuses it, and an edit that would make one so is refused too.
#[test]
fn an_undrawable_config_is_refused() {
    let mut cfg: FractalConfig = escape().config().clone();
    cfg.escape.formula = "no_such_formula".into();
    assert!(Doc::new(cfg).unwrap_err().contains("cannot be drawn"));
    let mut d = sim();
    let g = d.generation();
    assert!(d.set("Sim.Model", &json!("no_such_model")).is_err());
    assert_eq!(d.generation(), g);
    // And the path the setter names is the session's key for it.
    assert_eq!(ConfigPath::EscapeMaxIter.to_string_key(), "Escape.MaxIter");
    let _: Value = escape().keys();
}

/// `set_source` puts an edited formula in the formula's place: a new name
/// at every edit (nothing stale is drawn), the parameters kept; a source
/// with errors leaves the config as it was and answers with them.
#[test]
fn an_edited_formula_takes_the_formulas_place() {
    let mut d = escape();
    d.take_change();
    let twin = crate::escape::twins::source(&d.config().escape.formula).expect("the formula's twin");
    let a = d.set_source(twin).unwrap();
    assert_eq!(a["ok"], json!(true), "{a}");
    let first = d.config().escape.formula.clone();
    assert!(first.starts_with(crate::escape::custom::PREFIX), "{first}");
    assert_eq!(d.config().escape.custom_formula.as_ref().map(|s| s.source.as_str()), Some(twin));
    assert_eq!(d.take_change(), Change::Restart);
    let edited = format!("{twin}\n// an edit\n");
    d.set_source(&edited).unwrap();
    assert_ne!(d.config().escape.formula, first, "a new version, a new name");

    let g = d.generation();
    let bad = d.set_source("fn step(s, p, ctx) { s.z = s.z * ; s }\nfn escaped(s, p, ctx) { false }\n").unwrap();
    assert_eq!(bad["ok"], json!(false), "{bad}");
    assert!(bad["errors"][0]["line"].is_number(), "{bad}");
    assert_eq!(d.generation(), g, "the last good version stands");

    // A generator is the script module's: refused, or answered not ok.
    let generator = crate::script::library::EMBEDDED[0].1;
    let g = d.generation();
    assert!(d.set_source(generator).map_or(true, |a| a["ok"] == json!(false)), "a generator has no picture");
    assert_eq!(d.generation(), g);
    let mut f = flame();
    assert!(f.set_source(twin).unwrap_err().contains("escape-time"), "a formula in a flame's session");
}

/// A simulation model takes the base model's place.
#[test]
fn an_edited_model_takes_the_models_place() {
    let mut d = sim();
    let model = d.config().sim.model.clone();
    let twin = crate::sim::custom::SHIPPED_MODELS.iter().find(|(n, _)| *n == model).map(|(_, s)| *s).expect("the model's twin");
    let a = d.set_source(twin).unwrap();
    assert_eq!(a["ok"], json!(true), "{a}");
    assert!(d.config().sim.model.starts_with(crate::sim::custom::PREFIX));
    assert_eq!(d.config().sim.custom_model.as_ref().map(|s| s.source.as_str()), Some(twin));
}

/// A variation twin takes the built-in's place in every transform, its
/// weight and parameters kept; an edit moves them on to the new version,
/// and the flame carries only the version it runs. (Through `swap`, which
/// registers nothing: a test writing the global variation registry can
/// hang the suite, and a registered Rhai variation is "downloaded" to the
/// shader cache's message test running beside it.)
#[test]
fn an_edited_variation_takes_the_builtins_place_then_its_own() {
    use crate::lang::EntryKind;
    let mut d = flame();
    d.set("Transform.0.VariationParam.julian.power", &json!(3)).unwrap();
    let twin = crate::variations::twins::source("julian").expect("julian's twin");
    let one = super::source::swap(d.config(), EntryKind::Transform, twin, None).unwrap();
    assert!(one.minted.is_none(), "a twin's INFO.name derives its id");
    let key = one.config.flame.custom_variations[0].entry.clone();
    let t = &one.config.flame.transforms[0];
    assert!(!t.variations.contains_key("julian") && t.variations.get(&key) == Some(&0.5), "{:?}", t.variations);
    assert_eq!(t.variation_params.get(&format!("{key}.power")), Some(&3.0));

    let two = super::source::swap(&one.config, EntryKind::Transform, &format!("{twin}\n// an edit\n"), None).unwrap();
    let flame = &two.config.flame;
    assert_eq!(flame.custom_variations.len(), 1, "only the version it runs");
    let new_key = &flame.custom_variations[0].entry;
    assert_ne!(new_key, &key);
    assert_eq!(flame.transforms[0].variations.get(new_key), Some(&0.5));
    assert!(super::source::swap(escape().config(), EntryKind::Transform, twin, None).is_err(), "nothing there runs it");
}

/// An effect twin (no id of its own) is given one -- the one the session
/// gave it before, when it did -- and the instances of the built-in, then
/// of the earlier version, move to it. (Through `swap`, as above.)
#[test]
fn an_edited_effect_is_given_an_id_and_keeps_it() {
    use crate::lang::EntryKind;
    let mut cfg = escape().config().clone();
    cfg.color_effects.push(crate::effects::EffectInstance::new("vignette"));
    let twin = crate::effects::custom::BUILTIN_TWINS.iter().find(|(n, _)| *n == "vignette").map(|(_, s)| *s).unwrap();
    let one = super::source::swap(&cfg, EntryKind::Effect, twin, None).unwrap();
    let id = one.minted.clone().expect("an id given");
    assert!(crate::scripted::is_uuid(&id));
    let key = one.config.color_effects[0].effect_type.clone();
    assert_eq!(crate::effects::custom::id_of(&key), id);
    let two = super::source::swap(&one.config, EntryKind::Effect, &format!("{twin}\n// an edit\n"), Some(&id)).unwrap();
    assert_eq!(two.minted.as_deref(), Some(id.as_str()), "the same id");
    assert_eq!(two.config.custom_effects.len(), 1, "only the version it runs");
    assert_ne!(two.config.color_effects[0].effect_type, key);
    assert_eq!(crate::effects::custom::id_of(&two.config.color_effects[0].effect_type), id);
}

/// The view controls step: angles a degree, ranged a half turn either
/// way and wrapping (a slider); a log control by a factor; a pan by a
/// share of what shows, so less when zoomed in. A palette's options carry
/// colours for a strip.
#[test]
fn controls_describe_their_steps_ranges_and_colours() {
    let mut f = flame();
    let rot = f.describe("Rotation").unwrap();
    let pi = std::f64::consts::PI;
    assert_eq!((rot["min"].as_f64(), rot["max"].as_f64(), rot["wrap"].as_bool()), (Some(-pi), Some(pi), Some(true)), "{rot}");
    assert!((rot["step"].as_f64().unwrap() - pi / 180.0).abs() < 1e-12);
    assert!(f.describe("Zoom").unwrap()["step_factor"].as_f64().unwrap() > 1.0);
    let pan = f.describe("PanX").unwrap()["step"].as_f64().unwrap();
    f.set("Zoom", &json!(f.config().zoom * 4.0)).unwrap();
    let closer = f.describe("PanX").unwrap()["step"].as_f64().unwrap();
    assert!((pan / closer - 4.0).abs() < 1e-6, "{pan} {closer}");
    assert!(escape().describe("Escape.CenterRe").unwrap()["step"].as_f64().unwrap() > 0.0);
    assert_eq!(escape().describe("Escape.Rotation").unwrap()["wrap"], json!(true));
    // The escape zoom: base 10, as the editor shows it; no ceiling, so no
    // slider (one was a trap: its least movement thousands of doublings
    // deep); a step is x1.1 either way.
    let e = escape();
    assert!(e.keys().as_array().unwrap().iter().any(|k| k["key"] == "Escape.ZoomLog10"));
    assert!(!e.keys().as_array().unwrap().iter().any(|k| k["key"] == "Escape.ZoomLog2"), "base 2 is not shown");
    let zoom = e.describe("Escape.ZoomLog10").unwrap();
    assert!(zoom["max"].is_null(), "{zoom}");
    assert!((10f64.powf(zoom["step"].as_f64().unwrap()) - 1.1).abs() < 1e-12, "{zoom}");

    let palette = f.describe("Palette").unwrap();
    let first = &palette["options"][0];
    assert!(first["name"].is_string(), "{first}");
    let colors = first["colors"].as_array().unwrap();
    assert_eq!(colors.len(), 32);
    assert!(colors.iter().all(|c| c.as_str().is_some_and(|s| s.len() == 7 && s.starts_with('#'))), "{colors:?}");
}

/// Each parameter says what it is of, so a page can put its item's own
/// first: a flame's variation, an escape formula, a simulation's model.
#[test]
fn keys_name_their_owners() {
    let keys = flame().keys();
    let julian = keys.as_array().unwrap().iter().find(|k| k["key"].as_str().is_some_and(|s| s.contains("julian"))).expect("julian's parameter");
    assert_eq!(julian["owner"], json!({ "kind": "variation", "name": "julian" }));
    let esc = escape();
    let (formula, coloring) = (esc.config().escape.formula.clone(), esc.config().escape.coloring.clone());
    let keys = esc.keys();
    let owned: Vec<&Value> = keys.as_array().unwrap().iter().filter_map(|k| k.get("owner")).collect();
    assert!(!owned.is_empty(), "{keys}");
    assert!(
        owned.iter().all(|o| *o == &json!({ "kind": "formula", "name": formula }) || *o == &json!({ "kind": "coloring", "name": coloring })),
        "{owned:?}"
    );
    let keys = sim().keys();
    assert!(keys.as_array().unwrap().iter().any(|k| k["owner"]["kind"] == "sim_model"), "{keys}");
    assert!(keys.as_array().unwrap().iter().filter(|k| k["group"] == "view").all(|k| k.get("owner").is_none()), "controls have none");
}

/// An animation over the flame (`flame()`): Zoom keyframed 1 to 2 over two
/// seconds, looping, and a script adding a turn of Rotation a second.
const ANIMATION: &str = r#"{
    "name": "session", "duration": 2.0, "loop_mode": "Loop",
    "tracks": {
        "Zoom": { "source": { "type": "Keyframes", "keyframes": [
            { "time": 0.0, "value": 1.0, "easing": "Linear" },
            { "time": 2.0, "value": 2.0, "easing": "Linear" } ] }, "interpolation": "Linear" },
        "Rotation": { "source": { "type": "Script", "source": "const TARGETS = #{ \"Rotation\": \"add\" };\nfn value(t, p, ctx) { 0.5 * t }" } }
    }
}"#;

/// A session at a time: the frames draw the base with the tracks applied;
/// moving the time asks what the moved keys' edits would; a key a track
/// writes is marked, and an edit of it goes to the base and is overridden;
/// the time wraps by the loop mode; taking the animation off shows the base.
#[test]
fn a_session_draws_its_animation_at_a_time() {
    let mut d = flame();
    let info = d.set_animation(Some(ANIMATION), None).unwrap();
    assert_eq!(info["duration"], json!(2.0));
    assert_eq!(info["loop_mode"], json!("loop"));
    let tracks: Vec<(&str, &str)> = info["tracks"].as_array().unwrap().iter().map(|t| (t["target"].as_str().unwrap(), t["kind"].as_str().unwrap())).collect();
    assert!(tracks.contains(&("Zoom", "keyframes")) && tracks.contains(&("Rotation", "script")), "{info}");
    assert_eq!(d.take_change(), Change::Restart);
    assert!((d.config().zoom - 1.0).abs() < 1e-6);

    d.set_time(1.0).unwrap();
    assert!((d.config().zoom - 1.5).abs() < 1e-5, "{}", d.config().zoom);
    assert_eq!(d.take_change(), Change::View, "a zoom and a rotation are view edits");
    // The same config `animation_config` gives (FrameSource at the time).
    let mut source = crate::animation::frames::FrameSource::new(&crate::animation::Animation::from_json(ANIMATION).unwrap(), d.config_base().clone(), 30, &Default::default());
    assert_eq!(serde_json::to_value(source.config_at_time(1.0)).unwrap(), serde_json::to_value(d.config()).unwrap());

    let keys = d.keys();
    let zoom = keys.as_array().unwrap().iter().find(|k| k["key"] == "Zoom").unwrap();
    assert_eq!(zoom["animated"], json!(true));
    assert_eq!(d.describe("Zoom").unwrap()["animated"], json!(true));
    assert!(d.describe("PanX").unwrap().get("animated").is_none());

    let e = d.set("Zoom", &json!(3.0)).unwrap();
    assert!(e.overridden, "{:?}", e);
    assert_eq!(e.to_json()["overridden"], json!(true));
    assert!((d.config().zoom - 1.5).abs() < 1e-5, "the track's value shows");
    assert!((d.config_base().zoom - 3.0).abs() < 1e-6, "the edit is in the base");
    assert!(!d.set("PanX", &json!(0.2)).unwrap().overridden);

    d.set_time(5.0).unwrap();
    assert_eq!(d.time(), Some(1.0), "wrapped: 5 s of a 2 s loop");
    assert!(d.set_time(f64::NAN).is_ok());

    d.set_animation(None, None).unwrap();
    assert!((d.config().zoom - 3.0).abs() < 1e-6, "the base again");
    assert!(d.set_time(1.0).is_err(), "no animation");
}

/// A stateful script track is the same at a time whatever came before:
/// a scrub straight to 1.5 s and a walk through 0.5 and 1.0 agree.
#[test]
fn a_scrub_is_the_walk() {
    let springy = include_str!("../../assets/formulas/track-springy-zoom.rhai");
    // The spring follows a keyframed zoom under it.
    let anim = serde_json::json!({
        "name": "springy", "duration": 3.0, "loop_mode": "Once",
        "tracks": [
            { "target": "Zoom", "source": { "type": "Keyframes", "keyframes": [
                { "time": 0.0, "value": 1.0, "easing": "Linear" }, { "time": 1.0, "value": 2.0, "easing": "Linear" } ] }, "interpolation": "Linear" },
            { "target": "Zoom", "source": { "type": "Script", "source": springy } }
        ]
    })
    .to_string();
    let (mut a, mut b) = (flame(), flame());
    a.set_animation(Some(&anim), None).unwrap();
    b.set_animation(Some(&anim), None).unwrap();
    a.set_time(1.5).unwrap();
    for t in [0.5, 1.0, 1.5] {
        b.set_time(t).unwrap();
    }
    assert_eq!(serde_json::to_value(a.config()).unwrap(), serde_json::to_value(b.config()).unwrap());
    let keyframed = 1.0 + 1.0f32.min(1.5) * 1.0;
    assert!((a.config().zoom - keyframed).abs() > 1e-4 && (a.config().zoom - 1.0).abs() > 1e-4, "the spring lags the keyframes: {}", a.config().zoom);
}
