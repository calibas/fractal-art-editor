//! The controls a live canvas exposes besides parameters: the view, the
//! iterations, the palette, the tone, the formula and colouring choice.
//! Parameters describe themselves (`ParamDef`, through
//! `config::params_of`); these do not, so their ranges are written here --
//! the setter's clamps where it has them (`config::apply`), what the panel
//! offers where it has none. Keys are track names (`ConfigPath`'s string
//! keys), which the session's `set` and `get` read.

use crate::config::FractalConfig;
use crate::scene::transforms::RenderMode;

/// What a control holds.
#[derive(Clone, Copy)]
pub enum ControlKind {
    /// A number, with its range where it has one; `log` for a control
    /// best moved on a log scale; `radians` for an angle stored in
    /// radians (shown in degrees).
    Float { min: Option<f64>, max: Option<f64>, log: bool, radians: bool },
    /// A whole number.
    Int { min: Option<i64>, max: Option<i64> },
    /// An exact decimal, as a string: an escape centre, which no float
    /// holds at depth.
    Decimal,
    /// One of a list that depends on the config (the formula's family's
    /// colourings).
    Choice(fn(&FractalConfig) -> Vec<String>),
    /// A palette: the object a file holds, or a library palette's name.
    Palette(fn() -> Vec<String>),
}

/// One control.
pub struct Control {
    pub key: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub kind: ControlKind,
    /// The engines it acts in.
    pub engines: &'static [RenderMode],
}

const FLAME: &[RenderMode] = &[RenderMode::TwoD, RenderMode::ThreeD];
const FLAME_3D: &[RenderMode] = &[RenderMode::ThreeD];
const ESCAPE: &[RenderMode] = &[RenderMode::Escape];
const SIM: &[RenderMode] = &[RenderMode::Simulation];
const ALL: &[RenderMode] = &[RenderMode::TwoD, RenderMode::ThreeD, RenderMode::Escape, RenderMode::Simulation];

fn escape_formulas(_: &FractalConfig) -> Vec<String> {
    crate::escape::choose::formulas().into_iter().map(String::from).collect()
}

fn escape_colorings(cfg: &FractalConfig) -> Vec<String> {
    crate::escape::choose::formula_family(&cfg.escape.formula)
        .unwrap_or(crate::escape::choose::Family::Iterated)
        .colorings()
        .into_iter()
        .map(String::from)
        .collect()
}

fn sim_models(_: &FractalConfig) -> Vec<String> {
    crate::sim::MODELS.iter().map(|m| m.name.to_string()).collect()
}

fn sim_colorings(_: &FractalConfig) -> Vec<String> {
    crate::sim::COLORINGS.iter().map(|c| c.name.to_string()).collect()
}

fn palettes() -> Vec<String> {
    crate::scene::palette::global_palette_library().read().map(|l| l.iter().map(|p| p.name.clone()).collect()).unwrap_or_default()
}

const fn float(min: f64, max: f64) -> ControlKind {
    ControlKind::Float { min: Some(min), max: Some(max), log: false, radians: false }
}

const FREE: ControlKind = ControlKind::Float { min: None, max: None, log: false, radians: false };
const ANGLE: ControlKind = ControlKind::Float { min: None, max: None, log: false, radians: true };

/// Every control, in the order a panel shows them.
pub const CONTROLS: &[Control] = &[
    // The flame's view. The zoom's ceiling is the gesture's (`max_view_zoom`
    // without Focused Rendering).
    Control { key: "Zoom", label: "Zoom", group: "view", kind: ControlKind::Float { min: Some(0.01), max: Some(1.0e4), log: true, radians: false }, engines: FLAME },
    Control { key: "PanX", label: "Pan X", group: "view", kind: FREE, engines: FLAME },
    Control { key: "PanY", label: "Pan Y", group: "view", kind: FREE, engines: FLAME },
    Control { key: "Rotation", label: "Rotation", group: "view", kind: ANGLE, engines: FLAME },
    Control { key: "CameraRotationX", label: "Pitch", group: "view", kind: ANGLE, engines: FLAME_3D },
    Control { key: "CameraRotationY", label: "Yaw", group: "view", kind: ANGLE, engines: FLAME_3D },
    // The escape plane's view: the centre exact, the zoom a power of two.
    Control { key: "Escape.CenterRe", label: "Centre (real)", group: "view", kind: ControlKind::Decimal, engines: ESCAPE },
    Control { key: "Escape.CenterIm", label: "Centre (imaginary)", group: "view", kind: ControlKind::Decimal, engines: ESCAPE },
    Control { key: "Escape.ZoomLog2", label: "Zoom (log2)", group: "view", kind: float(-8.0, 1.0e8), engines: ESCAPE },
    Control { key: "Escape.Rotation", label: "Rotation", group: "view", kind: ANGLE, engines: ESCAPE },
    // What the escape panel offers; the setter takes any count.
    Control { key: "Escape.MaxIter", label: "Iterations", group: "iterations", kind: ControlKind::Int { min: Some(1), max: Some(100_000_000) }, engines: ESCAPE },
    Control { key: "Escape.Formula", label: "Formula", group: "formula", kind: ControlKind::Choice(escape_formulas), engines: ESCAPE },
    Control { key: "Escape.Coloring", label: "Colouring", group: "coloring", kind: ControlKind::Choice(escape_colorings), engines: ESCAPE },
    // The simulation's view and run.
    Control { key: "Sim.View.CenterX", label: "Centre X", group: "view", kind: float(-1.0e6, 1.0e6), engines: SIM },
    Control { key: "Sim.View.CenterY", label: "Centre Y", group: "view", kind: float(-1.0e6, 1.0e6), engines: SIM },
    Control { key: "Sim.View.Zoom", label: "Zoom", group: "view", kind: ControlKind::Float { min: Some(1.0e-3), max: Some(1.0e4), log: true, radians: false }, engines: SIM },
    Control {
        key: "Sim.View.Rotation",
        label: "Rotation",
        group: "view",
        kind: ControlKind::Float { min: Some(-std::f64::consts::PI), max: Some(std::f64::consts::PI), log: false, radians: true },
        engines: SIM,
    },
    Control { key: "Sim.Model", label: "Model", group: "model", kind: ControlKind::Choice(sim_models), engines: SIM },
    Control { key: "Sim.Coloring", label: "Colouring", group: "coloring", kind: ControlKind::Choice(sim_colorings), engines: SIM },
    Control { key: "Sim.Steps", label: "Steps", group: "run", kind: ControlKind::Int { min: Some(0), max: None }, engines: SIM },
    Control { key: "Sim.StepsPerFrame", label: "Steps a frame", group: "run", kind: ControlKind::Int { min: Some(1), max: Some(4096) }, engines: SIM },
    Control { key: "Sim.Seed", label: "Seed", group: "run", kind: ControlKind::Int { min: Some(0), max: None }, engines: SIM },
    // Every engine's colour and tone.
    Control { key: "Palette", label: "Palette", group: "color", kind: ControlKind::Palette(palettes), engines: ALL },
    Control { key: "Exposure", label: "Exposure", group: "tone", kind: FREE, engines: ALL },
    Control { key: "Gamma", label: "Gamma", group: "tone", kind: FREE, engines: ALL },
];

/// The control `key` names (its track name), if it is one.
pub fn control(key: &str) -> Option<&'static Control> {
    CONTROLS.iter().find(|c| c.key == key)
}

/// A control as `describe` reports it, in the parameters' shape
/// (`params::script_json`): `{ type, key, label, min?, max?, options?,
/// angle? }`, `type` one of `float`, `int`, `decimal`, `choice`,
/// `palette`; an angle stored in radians says `"angle": "radians"`.
pub fn describe(c: &Control, cfg: &FractalConfig) -> serde_json::Value {
    use serde_json::json;
    let mut v = json!({ "key": c.key, "label": c.label, "group": c.group });
    let o = v.as_object_mut().expect("an object");
    match c.kind {
        ControlKind::Float { min, max, log, radians } => {
            o.insert("type".into(), "float".into());
            o.insert("min".into(), json!(min));
            o.insert("max".into(), json!(max));
            if log {
                o.insert("log".into(), true.into());
            }
            if radians {
                o.insert("angle".into(), "radians".into());
            }
        }
        ControlKind::Int { min, max } => {
            o.insert("type".into(), "int".into());
            o.insert("min".into(), json!(min));
            o.insert("max".into(), json!(max));
        }
        ControlKind::Decimal => {
            o.insert("type".into(), "decimal".into());
        }
        ControlKind::Choice(options) => {
            o.insert("type".into(), "choice".into());
            o.insert("options".into(), json!(options(cfg)));
        }
        ControlKind::Palette(names) => {
            o.insert("type".into(), "palette".into());
            o.insert("options".into(), json!(names()));
        }
    }
    v
}
