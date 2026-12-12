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


/// **A browser's Run, paced by its frames** (governor-response.md, step 1,
/// as built). A browser cannot wait on a submission, so the milliseconds a
/// step were measured from submission to the queue's done callback, which
/// holds a fixed part besides the steps; divided by the steps, it made each
/// step dearer the fewer there were, and the cap ran expensive models down
/// to one step a frame (lattice4, Lenia; reported 2026-12-10). Steering by
/// whether the done callback had landed by the next frame did no better:
/// in the browser it lands frames after the work whatever its size, and
/// every response cut Physarum from 400 steps a frame at 120 fps to 1-15
/// (the user, 2026-12-12). So the pacer reads what the flame governor
/// reads in a browser: the frames themselves. Steps that do not fit slow
/// the frames down; steps that fit leave them on budget.
///
/// From a frame window's median ratio to the budget (and its catastrophic
/// reading, if any; `app::FrameWindow` through the setting's `Response`):
/// - It starts at Steps per Frame.
/// - Catastrophic: divided at once by that much (at most 4).
/// - A median past `shed_at`: a step down (÷1.15, at least one fewer).
/// - A median under 1.05: up by `growth` (at least one more), to Steps
///   per Frame.
/// - Never below one. A frame the app was busy in is not read (the caller
///   passes `None`): held.
///
/// The driver's backpressure is unchanged: while steps are in flight the
/// Run takes none, so the queue stays a frame deep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WebSimPacer {
    /// The steps a frame allowed; 0 before the first frame.
    steps: u32,
}

/// What a frame window said this frame, for [`WebSimPacer::frame`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameReading {
    pub median: f64,
    pub catastrophic: Option<f64>,
}

impl WebSimPacer {
    /// One frame of a browser's Run: the steps a frame now allowed.
    /// `reading` is `None` for a frame not read (the app busy in it).
    pub fn frame(&mut self, reading: Option<FrameReading>, steps_per_frame: u32, shed_at: f64, growth: f64) -> u32 {
        let spf = steps_per_frame.max(1);
        if self.steps == 0 {
            self.steps = spf;
        }
        let s = self.steps.min(spf);
        self.steps = match reading {
            None => s,
            Some(FrameReading { catastrophic: Some(by), .. }) => ((s as f64 / by.clamp(1.0, 4.0)).floor() as u32).max(1),
            Some(r) if r.median > shed_at => ((s as f64 / 1.15).floor() as u32).min(s.saturating_sub(1)).max(1),
            Some(r) if r.median < 1.05 => (((s as f64 * growth).ceil() as u32).max(s + 1)).min(spf),
            Some(_) => s,
        };
        self.steps
    }
}

#[cfg(test)]
mod pacer_tests {
    use super::{FrameReading, WebSimPacer};

    /// A browser in a model: a frame lasts the longer of the budget and its
    /// GPU work, `fixed + per_step * steps` budgets, times `jitter(frame)`;
    /// read through a median of 5 (Balanced's window, past 1.3 sheds, two
    /// frames past 4 catastrophic). Returns the steps each frame allowed.
    fn run(frames: usize, spf: u32, fixed: f64, per_step: f64, jitter: &dyn Fn(usize) -> f64) -> Vec<u32> {
        let mut pacer = WebSimPacer::default();
        let mut window: Vec<f64> = Vec::new();
        let mut out = Vec::new();
        let mut steps = pacer.frame(None, spf, 1.3, 1.15);
        for f in 0..frames {
            let ratio = ((fixed + per_step * steps as f64) * jitter(f)).max(1.0);
            window.push(ratio);
            let last: Vec<f64> = window.iter().rev().take(5).copied().collect();
            let mut sorted = last.clone();
            sorted.sort_by(f64::total_cmp);
            let median = sorted[sorted.len() / 2];
            let run = last.iter().take(2).copied().fold(f64::INFINITY, f64::min);
            let catastrophic = (last.len() >= 2 && run >= 4.0).then_some(run);
            steps = pacer.frame(Some(FrameReading { median, catastrophic }), spf, 1.3, 1.15);
            out.push(steps);
        }
        out
    }

    fn tail(v: &[u32]) -> &[u32] {
        &v[v.len() / 2..]
    }

    /// **A model whose steps fit keeps Steps per Frame**: Physarum at 400
    /// a frame and 120 fps stays at 400.
    #[test]
    fn steps_that_fit_are_all_taken() {
        let steps = run(600, 400, 0.3, 0.001, &|_| 1.0);
        assert!(steps.iter().all(|&s| s == 400), "{:?}", &steps[..20]);
    }

    /// **An expensive model settles where its frames fit**, near the most
    /// steps that do -- not at one.
    #[test]
    fn it_settles_where_the_frames_fit() {
        // A frame is 0.4 + 0.02 s budgets: 30 steps fit.
        let steps = run(2000, 200, 0.4, 0.02, &|_| 1.0);
        let t = tail(&steps);
        let (lo, hi) = (*t.iter().min().unwrap(), *t.iter().max().unwrap());
        // Between 1.05 and 1.3 budgets it holds (the flame governor's band):
        // 32 to 45 steps here, and the window's lag overshoots by a step.
        assert!(lo >= 20 && hi <= 50, "settled at {lo}..{hi}, 30 fit");
    }

    /// **Never below one step**, where even one is over budget.
    #[test]
    fn it_holds_at_one_step_when_nothing_fits() {
        let steps = run(500, 50, 2.5, 0.1, &|_| 1.0);
        assert!(tail(&steps).iter().all(|&s| s == 1), "{:?}", tail(&steps));
    }

    /// **No saw-tooth** with jitter: after settling the steps stay in a
    /// band, where Physarum went 5 -> 30 -> 5 once a second.
    #[test]
    fn jitter_does_not_saw_tooth() {
        let jitter = |f: usize| 1.0 + 0.12 * (((f * 7919) % 101) as f64 / 101.0 - 0.5);
        let steps = run(4000, 400, 0.4, 0.01, &jitter);
        let t = tail(&steps);
        let (lo, hi) = (*t.iter().min().unwrap(), *t.iter().max().unwrap());
        assert!(hi as f64 <= lo as f64 * 1.6, "band {lo}..{hi}");
    }

    /// **A frame not read holds**, and the setting caps.
    #[test]
    fn unread_frames_hold_and_the_setting_caps() {
        let mut p = WebSimPacer::default();
        assert_eq!(p.frame(None, 40, 1.3, 1.15), 40);
        let over = Some(FrameReading { median: 2.0, catastrophic: None });
        let s = p.frame(over, 40, 1.3, 1.15);
        assert!(s < 40);
        assert_eq!(p.frame(None, 40, 1.3, 1.15), s);
        assert_eq!(p.frame(None, 10, 1.3, 1.15), 10);
        let cat = Some(FrameReading { median: 5.0, catastrophic: Some(8.0) });
        assert_eq!(p.frame(cat, 10, 1.3, 1.15), 2);
    }
}
