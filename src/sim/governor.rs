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
/// - A median past `shed_at`, and the latest reading too: a step down
///   (÷1.15, at least one fewer).
/// - A median under 1.05, and the latest too: up by `growth` (at least one
///   more), to Steps per Frame.
///
/// The latest reading must agree because the median lags: a change of
/// steps shows a cycle later and moves the median later still, and on the
/// median alone the pacer grew on past the fit and shed on past it again,
/// a two-fold swing with a little jitter (the model tests).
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

/// What a frame window said this frame, for [`WebSimPacer::frame`]: its
/// median, the latest reading, and how far over if catastrophic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameReading {
    pub median: f64,
    pub latest: f64,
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
            Some(r) if r.median > shed_at && r.latest > shed_at => ((s as f64 / 1.15).floor() as u32).min(s.saturating_sub(1)).max(1),
            Some(r) if r.median < 1.05 && r.latest < 1.05 => (((s as f64 * growth).ceil() as u32).max(s + 1)).min(spf),
            Some(_) => s,
        };
        self.steps
    }
}


/// **A submission's cycle**, the measure a browser's Run is paced by: from
/// one frame that takes steps to the next, the time over the frames it
/// spanned, as a ratio to the budget -- the frame rate the user sees.
///
/// Not each frame alone: while steps are in flight the Run takes none (the
/// driver's backpressure), and the done callback lands frames late, so a
/// submission is one slow frame (the GPU's stall on its steps) and then
/// a few quick ones. Read a frame at a time, the median saw the quick ones,
/// the catastrophic rule never two slow in a row, and the pacer grew back
/// to Steps per Frame while lattice4 ran at 5-10 fps (the user,
/// 2026-12-12). Over the cycle, a 150 ms stall and three quick frames read
/// as about three budgets a frame, which they are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SubmitCycle {
    /// When the cycle began (ms), and the frames it has spanned since.
    start_ms: Option<f64>,
    frames: u32,
    /// The app did its own heavy work in the cycle: not the Run's cost.
    busy: bool,
}

impl SubmitCycle {
    /// A frame begins at `now_ms`; `submits` if the Run takes steps in it,
    /// `app_busy` if the app did its own heavy work since the last frame.
    /// The cycle's ratio to `budget_ms` when one ends here, unless the app
    /// was busy in it.
    pub fn frame(&mut self, now_ms: f64, budget_ms: f64, submits: bool, app_busy: bool) -> Option<f64> {
        self.busy |= app_busy;
        if self.start_ms.is_some() {
            self.frames += 1;
        }
        if !submits {
            return None;
        }
        let ratio = match self.start_ms {
            Some(start) if self.frames > 0 && !self.busy => Some((now_ms - start) / (self.frames as f64 * budget_ms.max(1e-6))),
            _ => None,
        };
        *self = Self { start_ms: Some(now_ms), frames: 0, busy: false };
        ratio
    }
}

#[cfg(test)]
mod pacer_tests {
    use super::{FrameReading, SubmitCycle, WebSimPacer};

    /// What a browser run did in the model: the steps each submission took,
    /// and the frames a budget over the second half (1.0 = the target rate).
    struct Run {
        steps: Vec<u32>,
        rate: f64,
    }

    /// A browser in a model. A submission of `s` steps stalls the next frame
    /// for `fixed + per_step * s` budgets (times `jitter`), at least one;
    /// other frames take a budget. Its done callback lands `latency` frames
    /// after it, and until then the Run takes no steps (the driver's
    /// backpressure). Cycles are read through a median of 5 (Balanced: past
    /// 1.3 sheds, two past 4 catastrophic).
    fn run(frames: usize, spf: u32, latency: usize, fixed: f64, per_step: f64, jitter: &dyn Fn(usize) -> f64) -> Run {
        let mut pacer = WebSimPacer::default();
        let mut cycle = SubmitCycle::default();
        let mut window: Vec<f64> = Vec::new();
        let (mut now, mut busy_until, mut next_interval) = (0.0f64, 0usize, 1.0f64);
        let mut steps_taken = Vec::new();
        let mut half_start = None;
        for f in 0..frames {
            if f == frames / 2 {
                half_start = Some(now);
            }
            let submits = f >= busy_until;
            let reading = cycle.frame(now, 1.0, submits, false).map(|ratio| {
                window.push(ratio);
                let last: Vec<f64> = window.iter().rev().take(5).copied().collect();
                let mut sorted = last.clone();
                sorted.sort_by(f64::total_cmp);
                let median = sorted[sorted.len() / 2];
                let run = last.iter().take(2).copied().fold(f64::INFINITY, f64::min);
                FrameReading { median, latest: last[0], catastrophic: (last.len() >= 2 && run >= 4.0).then_some(run) }
            });
            let steps = pacer.frame(reading, spf, 1.3, 1.15);
            let interval = next_interval;
            next_interval = 1.0;
            if submits {
                steps_taken.push(steps);
                next_interval = ((fixed + per_step * steps as f64) * jitter(f)).max(1.0);
                busy_until = f + latency.max(1);
            }
            now += interval;
        }
        let half = (frames - frames / 2) as f64;
        Run { steps: steps_taken, rate: half / (now - half_start.unwrap_or(0.0)) }
    }

    fn tail(v: &[u32]) -> &[u32] {
        &v[v.len() / 2..]
    }

    /// **A model whose steps fit keeps Steps per Frame**: Physarum at 400
    /// a frame and full rate stays at 400, however late the done callback.
    #[test]
    fn steps_that_fit_are_all_taken() {
        for latency in [1, 3] {
            let r = run(600, 400, latency, 0.3, 0.001, &|_| 1.0);
            assert!(r.steps.iter().all(|&s| s == 400), "latency {latency}: {:?}", &r.steps[..20]);
            assert!(r.rate > 0.99, "latency {latency}: {}", r.rate);
        }
    }

    /// **An expensive model is cut until the frame rate holds** -- the
    /// reported lattice4 case: its steps stall a frame for 8 budgets, the
    /// done callback lands three frames late, and ungoverned it runs at a
    /// third of the target.
    #[test]
    fn an_expensive_model_is_cut_until_the_rate_holds() {
        for latency in [1, 2, 3] {
            let ungoverned = (latency as f64) / (8.0 + latency as f64 - 1.0);
            let r = run(3000, 200, latency, 0.4, 0.038, &|_| 1.0);
            let t = tail(&r.steps);
            assert!(r.rate >= 0.75, "latency {latency}: frames at {:.2} of the target (ungoverned {ungoverned:.2})", r.rate);
            assert!(*t.iter().min().unwrap() >= 5, "latency {latency}: cut to {:?}", &t[..10]);
        }
    }

    /// **Never below one step**, where even one is over budget.
    #[test]
    fn it_holds_at_one_step_when_nothing_fits() {
        let r = run(500, 50, 2, 3.0, 0.1, &|_| 1.0);
        assert!(tail(&r.steps).iter().all(|&s| s == 1), "{:?}", tail(&r.steps));
    }

    /// **No saw-tooth** with jitter: after settling the steps stay in a
    /// band, where Physarum went 5 -> 30 -> 5 once a second.
    #[test]
    fn jitter_does_not_saw_tooth() {
        let jitter = |f: usize| 1.0 + 0.12 * (((f * 7919) % 101) as f64 / 101.0 - 0.5);
        for latency in [1, 3] {
            let r = run(4000, 400, latency, 0.4, 0.01, &jitter);
            let t = tail(&r.steps);
            let (lo, hi) = (*t.iter().min().unwrap(), *t.iter().max().unwrap());
            assert!(hi as f64 <= lo as f64 * 1.6, "latency {latency}: band {lo}..{hi}");
        }
    }

    /// **A cycle** is its time over its frames, read only where it ends (a
    /// frame that submits), never across the app's own work.
    #[test]
    fn a_cycle_is_its_time_over_its_frames() {
        let mut c = SubmitCycle::default();
        assert_eq!(c.frame(0.0, 10.0, true, false), None, "the first opens one");
        assert_eq!(c.frame(150.0, 10.0, false, false), None);
        assert_eq!(c.frame(160.0, 10.0, false, false), None);
        assert_eq!(c.frame(170.0, 10.0, true, false), Some(170.0 / 30.0));
        assert_eq!(c.frame(180.0, 10.0, false, true), None);
        assert_eq!(c.frame(190.0, 10.0, true, false), None, "the app was busy in it");
        assert_eq!(c.frame(200.0, 10.0, true, false), Some(1.0));
    }

    /// **A frame not read holds**, and the setting caps.
    #[test]
    fn unread_frames_hold_and_the_setting_caps() {
        let mut p = WebSimPacer::default();
        assert_eq!(p.frame(None, 40, 1.3, 1.15), 40);
        let over = Some(FrameReading { median: 2.0, latest: 2.0, catastrophic: None });
        let s = p.frame(over, 40, 1.3, 1.15);
        assert!(s < 40);
        assert_eq!(p.frame(None, 40, 1.3, 1.15), s);
        assert_eq!(p.frame(None, 10, 1.3, 1.15), 10);
        let cat = Some(FrameReading { median: 5.0, latest: 8.0, catastrophic: Some(8.0) });
        assert_eq!(p.frame(cat, 10, 1.3, 1.15), 2);
    }
}
