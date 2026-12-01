//! A session's animation (docs/archive/projects/session-animation.md): an
//! animation over the session's config -- its base -- at a time. A frame
//! draws the base with the tracks at the time applied; an edit changes the
//! base; moving the time changes the tracks' values, and through their
//! keys' update types what the next frame does, as any edit would.

use crate::animation::frames::FrameSource;
use crate::animation::{Animation, LoopMode};
use crate::config::{by_name, EditingTarget, FractalConfig};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

/// The frame grid temporal effects and a simulation's frames count in,
/// when the page names none.
pub const DEFAULT_FPS: u32 = 30;

/// One track value: the editing target, the key, the value.
type Values = Vec<(EditingTarget, String, Value)>;

/// An animation bound to a base, at a time.
pub struct Timeline {
    animation: Animation,
    fps: u32,
    source: FrameSource,
    time: f64,
    /// The values at `time`, and the config they make.
    values: Values,
    shown: FractalConfig,
    /// The keys the tracks write (track names), and what the binding said.
    animated: BTreeSet<String>,
    warnings: Vec<String>,
    /// The motion-blur moments at `time` (none without motion blur).
    moments: Vec<FractalConfig>,
}

impl Clone for Timeline {
    /// The same animation, base and time, its frames walked afresh
    /// (`FrameSource::fresh`: the same values, signal smoothing clean).
    fn clone(&self) -> Timeline {
        Timeline {
            animation: self.animation.clone(),
            fps: self.fps,
            source: self.source.fresh(),
            time: self.time,
            values: self.values.clone(),
            shown: self.shown.clone(),
            animated: self.animated.clone(),
            warnings: self.warnings.clone(),
            moments: self.moments.clone(),
        }
    }
}

impl std::fmt::Debug for Timeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timeline").field("time", &self.time).field("fps", &self.fps).field("animated", &self.animated).finish()
    }
}

/// `t` within the animation, by its loop mode: wrapped, reflected, or held
/// at the ends.
fn wrapped(t: f64, duration: f64, mode: &LoopMode) -> f64 {
    let t = if t.is_finite() { t } else { 0.0 };
    if !(duration > 0.0) {
        return 0.0;
    }
    match mode {
        LoopMode::Once => t.clamp(0.0, duration),
        LoopMode::Loop => t.rem_euclid(duration),
        LoopMode::PingPong => {
            let p = t.rem_euclid(2.0 * duration);
            if p > duration {
                2.0 * duration - p
            } else {
                p
            }
        }
    }
}

/// A key as the session names it (its track name), or as written.
fn track_name(key: &str) -> String {
    by_name::path_named(key).map_or_else(|| key.to_string(), |p| p.to_string_key())
}

impl Timeline {
    /// `animation` over `base` at time zero, `fps` its frame grid.
    pub fn new(animation: Animation, base: &FractalConfig, fps: u32) -> Timeline {
        let fps = fps.max(1);
        let source = FrameSource::new(&animation, base.clone(), fps, &HashMap::new());
        let warnings = source.warnings.clone();
        let mut t = Timeline { animation, fps, source, time: 0.0, values: Vec::new(), shown: base.clone(), animated: BTreeSet::new(), warnings, moments: Vec::new() };
        t.evaluate(base);
        // Every key a track can write: a keyframe or signal track's target,
        // and what a script declares it writes (seen once evaluated).
        t.animated = t.animation.tracks.iter().map(|tr| track_name(&tr.target)).chain(t.values.iter().map(|(_, k, _)| track_name(k))).collect();
        t
    }

    fn evaluate(&mut self, base: &FractalConfig) {
        self.values = self.source.values_at_time(self.time);
        let mut shown = base.clone();
        crate::animation::export::apply_animation_values(&mut shown, &self.values);
        self.shown = shown;
        self.moments = self.source.moments_at_time(self.time);
    }

    /// The motion-blur moments at the time: none unless motion blur is on.
    pub fn moments(&self) -> &[FractalConfig] {
        &self.moments
    }

    /// Motion blur on or off, over what the animation says, for the base
    /// as it is.
    pub fn set_motion_blur(&mut self, on: bool, base: &FractalConfig) {
        self.animation.motion_blur.enabled = on;
        self.rebase(base);
    }

    pub fn motion_blur(&self) -> bool {
        self.animation.motion_blur.enabled
    }

    /// The config a frame draws: the base with the tracks at the time.
    pub fn shown(&self) -> &FractalConfig {
        &self.shown
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn fps(&self) -> u32 {
        self.fps
    }

    /// Whether a track writes `key` (a track name or a file name).
    pub fn animates(&self, key: &str) -> bool {
        self.animated.contains(&track_name(key))
    }

    /// The base changed (an edit): bound to it again, at the same time.
    pub fn rebase(&mut self, base: &FractalConfig) {
        self.source = FrameSource::new(&self.animation, base.clone(), self.fps, &HashMap::new());
        self.evaluate(base);
    }

    /// Move to `t` (seconds; wrapped by the loop mode): the keys whose
    /// values moved.
    pub fn set_time(&mut self, t: f64, base: &FractalConfig) -> Vec<String> {
        self.time = wrapped(t, self.animation.duration, &self.animation.loop_mode);
        let before: HashMap<(String, String), Value> = self.values.iter().map(|(e, k, v)| ((format!("{e:?}"), k.clone()), v.clone())).collect();
        self.evaluate(base);
        self.values
            .iter()
            .filter(|(e, k, v)| before.get(&(format!("{e:?}"), k.clone())) != Some(v))
            .map(|(_, k, _)| k.clone())
            .collect()
    }

    /// `{ duration, loop_mode, fps, tracks: [{ target, kind }], warnings }`.
    pub fn info(&self) -> Value {
        info_of(&self.animation, self.fps, &self.warnings)
    }
}

/// An animation's description: its length, how it loops, its tracks (the
/// key each writes and its kind), and what a render of it cannot give.
pub fn info_of(animation: &Animation, fps: u32, warnings: &[String]) -> Value {
    let tracks: Vec<Value> = animation
        .tracks
        .iter()
        .map(|t| {
            let kind = serde_json::to_value(&t.source).ok().and_then(|v| v.get("type").and_then(Value::as_str).map(str::to_lowercase)).unwrap_or_default();
            json!({ "target": track_name(&t.target), "kind": kind })
        })
        .collect();
    json!({
        "duration": animation.duration,
        "loop_mode": format!("{:?}", animation.loop_mode).to_lowercase(),
        "fps": fps,
        "tracks": tracks,
        "warnings": warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_wraps_by_the_loop_mode() {
        assert_eq!(wrapped(2.5, 2.0, &LoopMode::Loop), 0.5);
        assert_eq!(wrapped(-0.5, 2.0, &LoopMode::Loop), 1.5);
        assert_eq!(wrapped(2.5, 2.0, &LoopMode::Once), 2.0);
        assert_eq!(wrapped(2.5, 2.0, &LoopMode::PingPong), 1.5);
        assert_eq!(wrapped(4.5, 2.0, &LoopMode::PingPong), 0.5);
        assert_eq!(wrapped(f64::NAN, 2.0, &LoopMode::Loop), 0.0);
    }
}
