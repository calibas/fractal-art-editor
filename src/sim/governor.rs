//! A simulation's grid governor, the parts with no app in them: the grid
//! scales a governed run picks from and the pick (`sim_pick`), over a
//! measured step cost. The app's `SimGovernor` (`app/governor.rs`) measures
//! with GPU timestamps; a live session (`session::frame`) from whole
//! frames, as a browser cannot time GPU work as it goes.

/// When no scale fits: the best within this factor of the cheapest (the
/// quality governor's slack, `app/governor.rs`).
pub const NO_FIT_SLACK: f64 = 1.2;

/// The grid scales a governed simulation picks from, best first (the
/// plan's *Simulations are different too*); a run's ceiling is its
/// config's scale, and 12.5% is the grid's own clamp (D5).
pub const SIM_SCALES: [f32; 7] = [1.0, 0.75, 0.5, 0.375, 0.25, 0.1875, 0.125];
/// A step's cost below which a smaller grid saves nothing: phase 1
/// measured a fixed overhead of about 0.1 ms a step taking over below
/// 18.75-37.5% of 1080p.
pub const SIM_STEP_FLOOR_MS: f64 = 0.1;

/// The bound grid scale at which `steps` steps a frame fit `allowance_ms`,
/// from a step's cost `ms_now` on the grid at `scale_now`: the best of
/// `ceiling` and the [`SIM_SCALES`] below it predicted to fit, cells going
/// with the scale squared down to [`SIM_STEP_FLOOR_MS`] a step. When none
/// fits, the best within `NO_FIT_SLACK` of the cheapest: playback then
/// paces itself, as it always has (the step rate is the content's speed,
/// and is not cut).
pub fn sim_pick(ceiling: f32, scale_now: f32, ms_now: f64, steps: f64, allowance_ms: f64) -> f32 {
    let mut options = vec![ceiling];
    options.extend(SIM_SCALES.iter().copied().filter(|&s| s < ceiling - 1e-4));
    let cost = |s: f32| {
        let r = s as f64 / scale_now.max(1e-3) as f64;
        steps.max(0.0) * (ms_now * r * r).max(SIM_STEP_FLOOR_MS)
    };
    if let Some(&s) = options.iter().find(|&&s| cost(s) <= allowance_ms) {
        return s;
    }
    let cheapest = options.iter().map(|&s| cost(s)).fold(f64::INFINITY, f64::min);
    options.into_iter().find(|&s| cost(s) <= NO_FIT_SLACK * cheapest).unwrap_or(ceiling)
}

/// What a simulation's step cost is of: the model, its layers and
/// parameters, not the seed, the init, the colouring or the grid.
pub fn sim_cost_identity(cfg: &crate::config::sim::SimConfig) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut v = serde_json::to_value(cfg).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        for k in [
            "seed", "init", "steps", "steps_per_frame", "coloring", "coloring_params", "color_layers", "view", "matte",
            "upscale", "downscale", "fit", "terrain", "grid",
        ] {
            o.remove(k);
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.to_string().hash(&mut h);
    h.finish()
}
