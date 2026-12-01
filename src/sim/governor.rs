//! A simulation's governor, the parts with no app in them
//! (docs/archive/projects/sim-grid.md, D4): a cap on Steps per Frame, never the
//! grid. The app's `SimGovernor` (`app/governor.rs`) measures a step with
//! GPU timestamps; a live session (`session::frame`) from whole frames, as
//! a browser cannot time GPU work as it goes.

/// The steps a frame a run of `steps_per_frame` takes when `fits` steps
/// fit the frame: at most the setting, at least one -- so each frame shows
/// a new step without waiting on more than it can do.
pub fn sim_cap(steps_per_frame: u32, fits: u32) -> u32 {
    steps_per_frame.min(fits).max(1)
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
