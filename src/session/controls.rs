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
/// An angle in radians, ranged a half turn either way so a page can draw
/// it as a slider; it wraps ([`describe`] says so), and the setter takes
/// any value.
const ANGLE: ControlKind = ControlKind::Float { min: Some(-std::f64::consts::PI), max: Some(std::f64::consts::PI), log: false, radians: true };

/// One degree, in radians: an angle's step.
const DEGREE: f64 = std::f64::consts::PI / 180.0;
/// A step of a log-scaled control, as a factor.
const LOG_STEP: f64 = 1.1;
/// A pan step: this share of the visible extent.
const PAN_SHARE: f64 = 0.05;

/// What one step of a control is, for `cfg` as it is now: `("step", d)`,
/// added; or for a log-scaled control `("step_factor", f)`, multiplied.
/// A pan's step is a share of what the view shows, so it changes with the
/// zoom (a page describes it again after one).
fn step_of(c: &Control, cfg: &FractalConfig) -> Option<(&'static str, f64)> {
    let pan = |extent: f64| Some(("step", extent * PAN_SHARE)).filter(|(_, s)| s.is_finite() && *s > 0.0);
    match c.key {
        // A flame's view: the short side spans 4 / zoom (`camera::gesture`).
        "PanX" | "PanY" => pan(4.0 / f64::from(cfg.zoom.max(1e-9))),
        // The escape plane: its height spans 4 / 2^zoom. A number, as
        // far as a float reaches (an f64 underflows past 2^-1070).
        "Escape.CenterRe" | "Escape.CenterIm" => pan(4.0 * (-cfg.escape.zoom_log2).exp2()),
        // A step multiplies the magnification by LOG_STEP, or divides it.
        "Escape.ZoomLog10" => Some(("step", LOG_STEP.log10())),
        // A simulation's centre is a share of the grid: 1 / zoom of it shows.
        "Sim.View.CenterX" | "Sim.View.CenterY" => pan(1.0 / f64::from(cfg.sim.view.zoom.max(1e-9))),
        "Exposure" => Some(("step", 0.05)),
        "Gamma" => Some(("step", 0.05)),
        _ => match c.kind {
            ControlKind::Float { log: true, .. } => Some(("step_factor", LOG_STEP)),
            ControlKind::Float { radians: true, .. } => Some(("step", DEGREE)),
            ControlKind::Int { .. } => Some(("step", 1.0)),
            _ => None,
        },
    }
}

/// The colours sampled along each palette for a strip.
const PALETTE_SAMPLES: usize = 32;

/// The library's palettes, each with colours to draw a strip from.
fn palette_options() -> serde_json::Value {
    let Ok(library) = crate::scene::palette::global_palette_library().read() else {
        return serde_json::Value::Array(Vec::new());
    };
    let hex = |[r, g, b]: [f32; 3]| {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b))
    };
    library
        .iter()
        .map(|p| {
            let colors: Vec<String> = (0..PALETTE_SAMPLES).map(|i| hex(p.sample_color(i as f32 / (PALETTE_SAMPLES - 1) as f32))).collect();
            serde_json::json!({ "name": p.name, "colors": colors })
        })
        .collect()
}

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
    // The escape plane's view: the centre exact, the zoom in powers of ten
    // as the editor's panel shows it (stored base 2; scripts and files keep
    // that). The zoom has no ceiling here, so a page draws it as a field
    // moved in steps (x1.1 a step), never a slider: across the setter's
    // range a slider's least movement was thousands of doublings, a depth
    // whose reference orbit froze a browser tab. Its floor is the
    // setter's, 2^-8.
    Control { key: "Escape.CenterRe", label: "Centre (real)", group: "view", kind: ControlKind::Decimal, engines: ESCAPE },
    Control { key: "Escape.CenterIm", label: "Centre (imaginary)", group: "view", kind: ControlKind::Decimal, engines: ESCAPE },
    Control {
        key: "Escape.ZoomLog10",
        label: "Zoom (log10)",
        group: "view",
        kind: ControlKind::Float { min: Some(-8.0 * std::f64::consts::LOG10_2), max: None, log: false, radians: false },
        engines: ESCAPE,
    },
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
/// angle?, wrap?, step? | step_factor? }`, `type` one of `float`, `int`,
/// `decimal`, `choice`, `palette`; an angle stored in radians says
/// `"angle": "radians"` and `"wrap": true` (its range is a half turn
/// either way, and it goes round). A palette's options are `{ name,
/// colors }`, the colours sampled along it (`#rrggbb`).
pub fn describe(c: &Control, cfg: &FractalConfig) -> serde_json::Value {
    use serde_json::json;
    let mut v = json!({ "key": c.key, "label": c.label, "group": c.group });
    let o = v.as_object_mut().expect("an object");
    if let Some((name, step)) = step_of(c, cfg) {
        o.insert(name.into(), json!(step));
    }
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
                o.insert("wrap".into(), true.into());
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
        ControlKind::Palette(_) => {
            o.insert("type".into(), "palette".into());
            o.insert("options".into(), palette_options());
        }
    }
    v
}
