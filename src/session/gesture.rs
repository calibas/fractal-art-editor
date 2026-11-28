//! A pointer gesture from a page, as JSON in canvas pixels, turned into
//! the editor's own camera edit (`camera::gesture`): the same pan, zoom
//! about the cursor, turn and pinch the app's viewport makes, so every
//! clamp holds and a deep zoom keeps its digits.
//!
//! ```text
//! { "type": "pan",   "dx": .., "dy": .. }                 a drag
//! { "type": "zoom",  "wheel": deltaY, "x": .., "y": .. }  a wheel (DOM deltaY in pixels; positive zooms out)
//! { "type": "zoom",  "factor": f, "x": .., "y": .. }      or a factor (> 1 zooms in)
//! { "type": "turn",  "dx": .., "dy": .., "x": .., "y": .. } a secondary or Ctrl drag
//! { "type": "pinch", "factor": f, "dx": .., "dy": .., "twist": radians, "x": .., "y": .. }
//! { "type": "reset" }                                      the camera's home view
//! ```
//!
//! Each may carry `"fine": true` (Shift: a quarter of the motion, as in
//! the app) and `"w"`, `"h"`: the canvas's size, which a gesture needs
//! before the first frame. `x`, `y` are pixels from the canvas's top left.

use crate::camera::gesture;
use crate::camera::CameraEdit;
use crate::config::FractalConfig;
use serde_json::Value;

/// Radians a pixel of a turn: the app's default (`fly_mouse_sensitivity`).
const RADIANS_PER_PIXEL: f64 = 0.005;

fn number(event: &Value, name: &str) -> Result<f64, String> {
    event.get(name).and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or_else(|| format!("a gesture's `{name}` must be a number"))
}

fn optional(event: &Value, name: &str) -> Result<Option<f64>, String> {
    match event.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => number(event, name).map(Some),
    }
}

/// The camera edit `event` makes on `cfg`, on a canvas `size` in pixels
/// (the event's own `w`, `h` first). `Ok(None)` for a gesture that moves
/// nothing (a zero drag, a turn at the centre).
pub fn edit_for(cfg: &FractalConfig, event: &Value, size: Option<[f32; 2]>) -> Result<Option<CameraEdit>, String> {
    let kind = event.get("type").and_then(Value::as_str).ok_or("a gesture needs a `type`: pan, zoom, turn, pinch or reset")?;
    if kind == "reset" {
        return Ok(gesture::reset(cfg));
    }
    let panel = match (optional(event, "w")?, optional(event, "h")?) {
        (Some(w), Some(h)) if w >= 1.0 && h >= 1.0 => [w as f32, h as f32],
        (Some(_), Some(_)) => return Err("a gesture's `w` and `h` must be at least 1".into()),
        _ => size.ok_or("a gesture before the first frame needs the canvas's `w` and `h`")?,
    };
    let fine = event.get("fine").and_then(Value::as_bool).unwrap_or(false);
    let scale = if fine { 0.25 } else { 1.0 };
    // A position on the canvas as the camera takes it: an offset from the
    // centre, in pixels.
    let at = |event: &Value| -> Result<[f32; 2], String> {
        Ok([(number(event, "x")? as f32) - panel[0] / 2.0, (number(event, "y")? as f32) - panel[1] / 2.0])
    };
    let drag = |event: &Value| -> Result<[f32; 2], String> { Ok([(number(event, "dx")? * scale) as f32, (number(event, "dy")? * scale) as f32]) };
    Ok(match kind {
        "pan" => gesture::pan(cfg, drag(event)?, panel),
        "zoom" => {
            let factor = match (optional(event, "wheel")?, optional(event, "factor")?) {
                // The app's wheel reads egui's scroll, positive for a wheel
                // up (zoom in); a DOM wheel's deltaY is the other way round.
                (Some(delta_y), _) => gesture::wheel_factor(-delta_y as f32),
                (None, Some(f)) if f > 0.0 => f,
                (None, Some(_)) => return Err("a zoom's `factor` must be above 0".into()),
                (None, None) => return Err("a zoom needs a `wheel` (deltaY) or a `factor`".into()),
            };
            let factor = if fine { factor.powf(0.25) } else { factor };
            let cursor = if event.get("x").is_some() || event.get("y").is_some() { Some(at(event)?) } else { None };
            gesture::zoom(cfg, factor, cursor, panel)
        }
        "turn" => {
            let settings = gesture::TurnSettings { radians_per_pixel: RADIANS_PER_PIXEL, invert_y: false };
            gesture::turn(cfg, drag(event)?, Some(at(event)?), settings)
        }
        "pinch" => {
            let factor = number(event, "factor")?;
            if factor <= 0.0 {
                return Err("a pinch's `factor` must be above 0".into());
            }
            let twist = optional(event, "twist")?.unwrap_or(0.0);
            let translation = [number(event, "dx")? as f32, number(event, "dy")? as f32];
            gesture::pinch(cfg, factor, translation, twist, at(event)?, panel)
        }
        other => return Err(format!("no gesture `{other}`: pan, zoom, turn, pinch or reset")),
    })
}
