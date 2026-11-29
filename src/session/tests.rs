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
    assert!(e.changed.iter().any(|(k, _)| k == "Escape.ZoomLog2"), "{:?}", e.changed);
    assert!(d.get("Escape.ZoomLog2").unwrap().as_f64().unwrap() > zoom);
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
