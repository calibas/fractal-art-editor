//! How much work a session's frame does: flame dispatches, escape chunks,
//! simulation steps.
//!
//! A browser cannot time GPU work as it goes, so the session times whole
//! frames: the readback waits for the GPU. But a frame also pays costs
//! that do not shrink with its work -- the tail, the readback, the
//! browser's wait for the map -- and sizing the work from the whole
//! frame's time drove it to its floor whenever those alone passed the
//! budget: one simulation step a frame, one flame dispatch
//! (live-previews-2.md, 2.2). So the pacer fits a line through recent
//! frames, the time against the work: its slope is what a unit of work
//! costs, its intercept the fixed part. The work gets what of the budget
//! the fixed part leaves, and never less than half of it.

use std::collections::VecDeque;

/// Frames a line is fitted through.
const WINDOW: usize = 12;
/// The spread of work a window needs before a line through it is
/// trusted: the most work at least this many times the least.
const SPREAD: f64 = 1.25;
/// When the fixed part alone fills the budget, the work still gets this
/// share of it: the frame rate is the fixed part's anyway, and the
/// picture should not crawl for it.
const WORK_SHARE_FLOOR: f64 = 0.5;
/// The most a frame's predicted work may take: this many budgets, and
/// at least [`CEILING_MIN_MS`]. A browser abandons a page whose GPU work
/// runs for seconds, so a setting asking for more (a simulation's steps a
/// frame) gets less work, not a long frame.
const CEILING_BUDGETS: f64 = 4.0;
const CEILING_MIN_MS: f64 = 100.0;
/// Two frames in a row this much dearer than the line predicts (and by
/// more than [`JUMP_MS`]) mean the work got dearer (the content, or a GPU
/// shared with something else): the unit's cost rises to what they show,
/// erring toward less work, and frames of other work refit it. One is a
/// hiccup (a collection, another tab), and is left out of the line.
const JUMP: f64 = 1.5;
const JUMP_MS: f64 = 2.0;

/// The longest a frame's work may take for a frame budget of `budget_ms`.
pub fn ceiling_ms(budget_ms: f64) -> f64 {
    (CEILING_BUDGETS * budget_ms).max(CEILING_MIN_MS)
}

/// Recent frames and the line through them.
#[derive(Debug, Default, Clone)]
pub struct Pacer {
    /// (work, ms) of recent frames that went on (not restarts).
    samples: VecDeque<(f64, f64)>,
    /// ms a unit of work, and the fixed ms a frame.
    fit: Option<(f64, f64)>,
    /// The last frame's ms.
    last_ms: Option<f64>,
    /// A frame far dearer than the line, waiting to see if the next is.
    dear: Option<(f64, f64)>,
}

impl Pacer {
    /// Forget everything: the work's unit changed (a new size, engine,
    /// grid or model).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A frame did `work` (0 is a frame of fixed costs only, which is the
    /// line's intercept measured) in `ms`.
    pub fn observe(&mut self, work: f64, ms: f64) {
        if !(work >= 0.0) || !(ms >= 0.0) || !work.is_finite() || !ms.is_finite() {
            return;
        }
        self.last_ms = Some(ms);
        if let Some((unit, fixed)) = self.fit {
            if ms > (fixed + unit * work) * JUMP + JUMP_MS {
                let Some(before) = self.dear.take() else {
                    self.dear = Some((work, ms));
                    return;
                };
                // The cheaper of the two, all of its rise the work's.
                let per = |(w, m): (f64, f64)| if w > 0.0 { (m - fixed) / w } else { f64::INFINITY };
                let raised = per(before).min(per((work, ms)));
                self.fit = Some((if raised.is_finite() { raised.max(unit) } else { unit }, fixed));
                self.samples.clear();
                self.samples.push_back(before);
            }
        }
        self.dear = None;
        self.samples.push_back((work, ms));
        while self.samples.len() > WINDOW {
            self.samples.pop_front();
        }
        if let Some(f) = line(&self.samples) {
            self.fit = Some(f);
        } else if let Some((unit, _)) = self.fit {
            // The work held steady (a simulation's steps a frame): the
            // unit's cost stands and the fixed part follows the frames.
            let n = self.samples.len() as f64;
            let fixed = self.samples.iter().map(|(w, m)| m - unit * w).sum::<f64>() / n;
            self.fit = Some((unit, fixed.max(0.0)));
        }
    }

    /// Whether the next frame should do other work than the frames before
    /// it: no line, and frames all of one work, which no line can be
    /// drawn through (a simulation's steps a frame, held).
    pub fn wants_spread(&self) -> bool {
        self.fit.is_none() && self.samples.len() >= 2 && self.samples.iter().all(|s| s.0 == self.samples[0].0)
    }

    /// ms a unit of work and the fixed ms a frame, once known.
    pub fn fit(&self) -> Option<(f64, f64)> {
        self.fit
    }

    /// The ms of a frame of `budget_ms` the work may take.
    pub fn work_ms(&self, budget_ms: f64) -> Option<f64> {
        let (_, fixed) = self.fit?;
        Some((budget_ms - fixed).max(WORK_SHARE_FLOOR * budget_ms))
    }

    /// The work that fits a frame of `budget_ms`.
    pub fn allowed(&self, budget_ms: f64) -> Option<f64> {
        Some(self.work_ms(budget_ms)? / self.fit?.0)
    }

    /// The most work a frame of `budget_ms` may do ([`ceiling_ms`]).
    pub fn ceiling(&self, budget_ms: f64) -> Option<f64> {
        Some(ceiling_ms(budget_ms) / self.fit?.0)
    }

    /// The next frame's work for an engine whose work the session
    /// chooses (flame dispatches, escape chunks): toward what fits, at
    /// most doubling or halving a frame, within `range`. Before a line is
    /// known it grows while under the budget and, over it, tries more
    /// work -- other work is what tells the work's cost from the frame's
    /// -- unless the frame was far over, which only the work can be.
    pub fn next(&self, current: f64, budget_ms: f64, (min, max): (f64, f64)) -> f64 {
        let current = current.max(min);
        // Growth by at least one: rounded, 1 x 1.4 is 1 again.
        let grow = |f: f64| (current * f).max(current + 1.0);
        let next = match (self.allowed(budget_ms), self.last_ms) {
            (Some(fits), _) => fits.clamp(current * 0.5, current * 2.0),
            (None, Some(ms)) if ms < budget_ms * 0.7 => grow(1.4),
            (None, Some(ms)) if ms > budget_ms * 3.0 => current * 0.6,
            (None, Some(_)) => grow(1.5),
            (None, None) => current,
        };
        let next = self.ceiling(budget_ms).map_or(next, |c| next.min(c));
        next.round().clamp(min, max.max(min))
    }
}

/// The least-squares line through `samples` -- (ms a unit, fixed ms) --
/// when their work spreads enough to tell the two apart and the slope is
/// a cost.
fn line(samples: &VecDeque<(f64, f64)>) -> Option<(f64, f64)> {
    if samples.len() < 3 {
        return None;
    }
    let lo = samples.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
    let hi = samples.iter().map(|s| s.0).fold(0.0, f64::max);
    if !(hi > 0.0) || hi < lo * SPREAD {
        return None;
    }
    let n = samples.len() as f64;
    let mw = samples.iter().map(|s| s.0).sum::<f64>() / n;
    let mm = samples.iter().map(|s| s.1).sum::<f64>() / n;
    let var: f64 = samples.iter().map(|s| (s.0 - mw).powi(2)).sum();
    let cov: f64 = samples.iter().map(|s| (s.0 - mw) * (s.1 - mm)).sum();
    let unit = cov / var;
    if !(unit > 0.0) || !unit.is_finite() {
        return None;
    }
    Some((unit, (mm - unit * mw).max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of an engine whose frame costs `fixed + unit * work` ms,
    /// paced by `next`: the work it settles on.
    fn settle(fixed: f64, unit: f64, budget: f64, range: (f64, f64)) -> f64 {
        let mut p = Pacer::default();
        let mut work = range.0;
        for _ in 0..60 {
            p.observe(work, fixed + unit * work);
            work = p.next(work, budget, range);
        }
        work
    }

    /// The bug this replaces: fixed costs above the budget drove the work
    /// to its floor. Now the work keeps half the budget.
    #[test]
    fn fixed_costs_over_the_budget_leave_the_work_half_of_it() {
        let w = settle(40.0, 1.0, 25.0, (1.0, 4096.0));
        assert!((11.0..=14.0).contains(&w), "{w}");
    }

    #[test]
    fn the_work_takes_what_the_fixed_part_leaves() {
        let w = settle(5.0, 0.5, 25.0, (1.0, 4096.0));
        assert!((38.0..=42.0).contains(&w), "{w}");
    }

    #[test]
    fn dear_work_comes_down_to_its_floor() {
        assert_eq!(settle(1.0, 80.0, 25.0, (1.0, 64.0)), 1.0);
    }

    #[test]
    fn cheap_work_grows_to_its_range() {
        assert_eq!(settle(3.0, 0.0001, 25.0, (4.0, 256.0)), 256.0);
    }

    /// A known line caps any work at the ceiling's ms; the ceiling follows
    /// the budget, never under 100 ms.
    #[test]
    fn the_ceiling_bounds_a_frame() {
        let mut p = Pacer::default();
        for w in [1.0, 2.0, 4.0, 8.0] {
            p.observe(w, 2.0 + 10.0 * w);
        }
        let (unit, fixed) = p.fit().unwrap();
        assert!((unit - 10.0).abs() < 1e-9 && (fixed - 2.0).abs() < 1e-9, "{unit} {fixed}");
        assert!((p.ceiling(25.0).unwrap() - 10.0).abs() < 1e-9, "100 ms of 10 ms work");
        assert!((p.ceiling(50.0).unwrap() - 20.0).abs() < 1e-9, "four budgets");
        assert_eq!(p.next(4.0, 1.0e9, (1.0, 1.0e9)), 8.0, "at most doubling");
    }

    /// Steady work keeps the unit's cost; one frame far dearer than the
    /// line is a hiccup; two raise the unit's cost to theirs.
    #[test]
    fn a_dearer_cost_raises_the_unit() {
        let mut p = Pacer::default();
        for w in [1.0, 2.0, 4.0, 8.0] {
            p.observe(w, 2.0 + w);
        }
        for _ in 0..20 {
            p.observe(8.0, 2.0 + 8.0);
        }
        for _ in 0..12 {
            p.observe(8.0, 3.0 + 8.0);
        }
        let (unit, fixed) = p.fit().unwrap();
        assert!((unit - 1.0).abs() < 1e-9 && (fixed - 3.0).abs() < 1e-9, "steady work: {unit} {fixed}");
        p.observe(8.0, 3.0 + 8.0 * 5.0);
        let (unit, fixed) = p.fit().unwrap();
        assert!((unit - 1.0).abs() < 1e-9 && (fixed - 3.0).abs() < 1e-9, "one dear frame is a hiccup, left out: {unit} {fixed}");
        p.observe(8.0, 3.0 + 8.0 * 5.0);
        p.observe(8.0, 3.0 + 8.0 * 6.0);
        let (unit, _) = p.fit().unwrap();
        assert!((unit - 5.0).abs() < 1e-9, "two raise it, by the cheaper: {unit}");
        for w in [4.0, 2.0] {
            p.observe(w, 3.0 + 5.5 * w);
        }
        assert!(p.fit().unwrap().0 > 5.0, "other work refits it");
    }

    /// A frame with no work (a paused simulation recolouring) measures the
    /// fixed part.
    #[test]
    fn a_frame_without_work_is_the_fixed_part() {
        let mut p = Pacer::default();
        for (w, ms) in [(0.0, 30.0), (16.0, 46.0), (16.0, 46.0)] {
            p.observe(w, ms);
        }
        let (unit, fixed) = p.fit().unwrap();
        assert!((unit - 1.0).abs() < 1e-9 && (fixed - 30.0).abs() < 1e-9, "{unit} {fixed}");
    }
}
