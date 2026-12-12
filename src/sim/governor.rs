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

/// Submissions done in time before a ceiling learned from a late one is
/// raised a step, so the pacer tries one step past it.
const PROBE_FRAMES: u32 = 120;

/// **A browser's Run, paced by "done in time"** (governor-response.md,
/// step 1). A browser cannot wait on a submission, so its steps' time is
/// measured from submission to the queue's done callback -- which holds a
/// fixed part (the page's next turn, the frame's other GPU work) besides
/// the steps. Divided by the steps, that part made each step dearer the
/// fewer there were, and the milliseconds-a-step cap ran an expensive
/// model down to one step a frame (lattice4, Lenia) or saw-toothed a cheap
/// one (Physarum; reported 2026-12-10). This steers by a signal without
/// the fixed part: whether the steps a frame submitted were done by the
/// next frame (`SimRenderer::busy`).
///
/// - It starts at Steps per Frame.
/// - Done in time: the next frame's steps grow by an eighth (at least
///   one), up to Steps per Frame -- and below a ceiling learned from a late
///   submission, which is raised a step every `PROBE_FRAMES` submissions
///   (cleared, the climb back past it was a saw-tooth of its own).
/// - Done late but within `late_frames`: held, and the ceiling learned.
///   (A done callback can land a frame after the work, so a frame late is
///   not by itself too much: shrinking for it ran down to one step again.)
/// - Still in flight `late_frames` frames in a row: a quarter fewer, never
///   below one, again for every `late_frames` more.
///
/// While steps are in flight the Run takes none (the driver's backpressure),
/// so the queue stays a frame deep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WebSimPacer {
    /// The steps a frame allowed; 0 before the first frame.
    steps: u32,
    /// The steps the submission being watched took.
    submitted: u32,
    /// Frames it has been in flight.
    late: u32,
    /// The fewest steps found late since `calm` was reset.
    ceiling: Option<u32>,
    /// Submissions done since the last shrink.
    calm: u32,
}

impl WebSimPacer {
    /// One frame of a browser's Run: `busy` if steps submitted earlier are
    /// still on the GPU. The steps a frame now allowed -- the driver takes
    /// them unless `busy`, and the pacer assumes it does.
    pub fn frame(&mut self, busy: bool, steps_per_frame: u32, late_frames: u32) -> u32 {
        let spf = steps_per_frame.max(1);
        let late_frames = late_frames.max(1);
        if self.steps == 0 {
            self.steps = spf;
        }
        self.steps = self.steps.min(spf);
        if busy {
            self.late += 1;
            if self.late % late_frames == 0 {
                self.steps = (self.steps * 3 / 4).max(1);
                self.learn_ceiling();
                self.calm = 0;
            }
            return self.steps;
        }
        if self.submitted > 0 {
            if self.late > 0 {
                self.learn_ceiling();
            } else {
                self.calm += 1;
                if self.calm >= PROBE_FRAMES {
                    self.ceiling = self.ceiling.map(|c| c + (c / 8).max(1)).filter(|&c| c <= spf);
                    self.calm = 0;
                }
                let limit = self.ceiling.map_or(spf, |c| c.saturating_sub(1).max(1)).min(spf);
                let grown = self.steps + (self.steps / 8).max(1);
                self.steps = self.steps.max(grown.min(limit));
            }
        }
        self.late = 0;
        self.submitted = self.steps;
        self.steps
    }

    fn learn_ceiling(&mut self) {
        if self.submitted > 0 {
            self.ceiling = Some(self.ceiling.map_or(self.submitted, |c| c.min(self.submitted)));
        }
    }
}

#[cfg(test)]
mod pacer_tests {
    use super::WebSimPacer;

    /// A browser in a model: each submission of `s` steps takes `fixed +
    /// per_step * s` frames, times `jitter(frame)`, before its done
    /// callback lands. Returns the steps each frame submitted (0 while
    /// one was in flight) and how many frames each submission was late.
    fn run(frames: usize, spf: u32, late_frames: u32, fixed: f64, per_step: f64, jitter: &dyn Fn(usize) -> f64) -> (Vec<u32>, Vec<u32>) {
        let mut pacer = WebSimPacer::default();
        let (mut submitted, mut lateness) = (Vec::new(), Vec::new());
        let mut in_flight = 0u32; // frames still to wait
        let mut late = 0u32;
        for f in 0..frames {
            let busy = in_flight > 0;
            let steps = pacer.frame(busy, spf, late_frames);
            if busy {
                in_flight -= 1;
                late += 1;
                submitted.push(0);
                continue;
            }
            if f > 0 {
                lateness.push(late);
            }
            late = 0;
            submitted.push(steps);
            let t = (fixed + per_step * steps as f64) * jitter(f);
            in_flight = (t.ceil() as u32).saturating_sub(1);
        }
        (submitted, lateness)
    }

    fn steady(v: &[u32]) -> Vec<u32> {
        v[v.len() / 2..].iter().copied().filter(|&s| s > 0).collect()
    }

    /// **Converges where the steps fit**, without falling to one: a model
    /// whose 40 steps take 3.5 frames settles on submissions late by less
    /// than `late_frames`, at more than half of the most that are.
    #[test]
    fn it_settles_on_steps_that_fit() {
        for n in [1, 2, 3] {
            let (submitted, lateness) = run(3000, 40, n, 0.3, 0.08, &|_| 1.0);
            let s = steady(&submitted);
            // Late by n frames or more only on a probe past the ceiling,
            // once in `PROBE_FRAMES` submissions.
            let late_tail = &lateness[lateness.len() / 2..];
            let over = late_tail.iter().filter(|&&l| l >= n).count();
            assert!(over * 50 < late_tail.len(), "n={n}: {over} late of {}", late_tail.len());
            // The most steps late by fewer than n frames: 0.3 + 0.08 s <= n.
            let most = ((n as f64 - 0.3) / 0.08).floor() as u32;
            let low = *s.iter().min().unwrap();
            assert!(low * 2 > most, "n={n}: settled at {low}, most that fit {most}");
        }
    }

    /// **Never below one step**, where even one is late: the run still
    /// moves.
    #[test]
    fn it_holds_at_one_step_when_nothing_fits() {
        let (submitted, _) = run(500, 10, 2, 3.0, 0.5, &|_| 1.0);
        let s = steady(&submitted);
        assert!(!s.is_empty() && s.iter().all(|&x| x == 1), "{s:?}");
    }

    /// **A cheap model runs at Steps per Frame**, every frame.
    #[test]
    fn a_cheap_model_takes_every_step() {
        let (submitted, _) = run(500, 30, 2, 0.2, 0.01, &|_| 1.0);
        assert!(submitted[1..].iter().all(|&s| s == 30), "{:?}", &submitted[..40]);
    }

    /// **No saw-tooth** on a constant cost with jitter (Physarum went
    /// 5 -> 30 -> 5 once a second): after settling, the steps stay within
    /// a narrow band, and shrink rarely.
    #[test]
    fn jitter_does_not_saw_tooth() {
        let jitter = |f: usize| 1.0 + 0.12 * (((f * 7919) % 101) as f64 / 101.0 - 0.5);
        for n in [1, 2] {
            let (submitted, _) = run(4000, 60, n, 0.25, 0.03, &jitter);
            let s = steady(&submitted);
            let (lo, hi) = (*s.iter().min().unwrap(), *s.iter().max().unwrap());
            // Quick (n = 1) shrinks a quarter at a probe found late, so its
            // band holds that dip; the others only hold. (The reported
            // saw-tooth was six-fold.)
            let band = if n == 1 { 1.5 } else { 1.25 };
            assert!(hi as f64 <= lo as f64 * band, "n={n}: band {lo}..{hi}");
            let drops = s.windows(2).filter(|w| w[1] < w[0]).count();
            assert!(drops * 20 < s.len(), "n={n}: {drops} drops in {} submissions", s.len());
        }
    }
}
