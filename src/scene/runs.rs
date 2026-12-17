//! **One plan for a run of frames** (docs/archive/projects/video-plans.md, stage
//! 1): which frames of a video a Focused Rendering plan is shared by.
//!
//! A plan holds every word that reaches its disc, so it is a complete
//! plan for any view inside that disc. In a zoom or a pan the views of
//! consecutive frames lie inside one another or side by side, and a video
//! that plans every frame from nothing makes the same plan over and over.
//!
//! A **run** is consecutive frames one plan serves: the same plan key (the
//! flame's dynamics and whatever else a plan is made from), every frame's
//! view inside the run's disc, and that disc at most `k` times the radius
//! of the smallest view in it -- so no frame wastes more of its samples
//! than a plan in reserve does in the app.
//!
//! **The schedule is a function of the frames alone**: nothing drawn,
//! nothing timed. The same video is planned the same way on any machine.

use crate::scene::cylinder::View;

/// A frame as the schedule reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// What its plan is made from besides the view, hashed; `None` for a
    /// frame that draws through no plan (Focused Rendering off, 3D).
    pub key: Option<u64>,
    pub view: View,
}

/// Consecutive frames that share a plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    /// Its first frame, and how many.
    pub first: usize,
    pub frames: usize,
    /// The disc its plan is made for: it holds every frame's view.
    pub disc: View,
}

impl Run {
    pub fn holds(&self, frame: usize) -> bool {
        frame >= self.first && frame < self.first + self.frames
    }
}

/// The smallest disc holding both (one of them where it holds the other;
/// otherwise a few ulps of the centres over the smallest).
fn about(a: View, b: View) -> View {
    let (dx, dy) = (b.centre[0] - a.centre[0], b.centre[1] - a.centre[1]);
    let d = (dx * dx + dy * dy).sqrt();
    if d + b.radius <= a.radius {
        return a;
    }
    if d + a.radius <= b.radius {
        return b;
    }
    let radius = 0.5 * (d + a.radius + b.radius);
    let t = (radius - a.radius) / d;
    let centre = [a.centre[0] + dx * t, a.centre[1] + dy * t];
    // And the centres' own rounding: deep, an ulp of a coordinate is no
    // small part of a radius (1e-4 of it at 1e12), and a disc that held
    // its views but for that would not hold them.
    let ulps = 4.0 * f64::EPSILON * centre[0].abs().max(centre[1].abs()).max(a.centre[0].abs()).max(a.centre[1].abs()).max(b.centre[0].abs()).max(b.centre[1].abs());
    View { centre, radius: radius + ulps, plotted: a.plotted }
}

/// Whether a view can be reasoned about at all: a radius above zero and
/// nothing that is not a number.
fn sound(v: View) -> bool {
    v.radius.is_finite() && v.radius > 0.0 && v.centre[0].is_finite() && v.centre[1].is_finite()
}

/// **The runs of a video's frames**, in order; every frame is in exactly
/// one. A run is extended while the next frame has its key and the disc
/// about the run's views and the next stays within `k` of the smallest of
/// them (`k` under 1, or no number, is 1: every frame its own). A frame
/// without a key is a run of one.
pub fn schedule(frames: &[Frame], k: f64) -> Vec<Run> {
    let k = if k.is_finite() { k.max(1.0) } else { 1.0 };
    let mut runs: Vec<Run> = Vec::new();
    // The open run's key and its smallest view's radius.
    let mut open: Option<(u64, f64)> = None;
    for (i, f) in frames.iter().enumerate() {
        if let (Some((key, smallest)), Some(run)) = (open, runs.last_mut()) {
            if f.key == Some(key) && sound(f.view) && f.view.plotted == run.disc.plotted {
                let disc = about(run.disc, f.view);
                let smallest = smallest.min(f.view.radius);
                if disc.radius <= k * smallest {
                    (run.disc, run.frames) = (disc, run.frames + 1);
                    open = Some((key, smallest));
                    continue;
                }
            }
        }
        runs.push(Run { first: i, frames: 1, disc: f.view });
        open = f.key.filter(|_| sound(f.view)).map(|key| (key, f.view.radius));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 1280;
    const H: u32 = 720;

    fn frame(key: u64, zoom: f64, at: [f64; 2]) -> Frame {
        Frame { key: Some(key), view: View::of(zoom, at, W, H) }
    }

    /// What every schedule must hold: each frame in one run, in order; a
    /// run's frames share a key, lie in its disc, and are within `k` of
    /// its radius.
    fn holds(frames: &[Frame], runs: &[Run], k: f64) {
        let mut next = 0;
        for r in runs {
            assert_eq!(r.first, next, "the runs are the frames in order, none left out");
            assert!(r.frames >= 1);
            next += r.frames;
            let key = frames[r.first].key;
            for f in &frames[r.first..r.first + r.frames] {
                assert_eq!(f.key, key, "a run is one key's");
                let (dx, dy) = (f.view.centre[0] - r.disc.centre[0], f.view.centre[1] - r.disc.centre[1]);
                let reach = (dx * dx + dy * dy).sqrt() + f.view.radius;
                assert!(reach <= r.disc.radius * (1.0 + 1e-12), "frame's view reaches {reach:e}, its run's disc {:e}", r.disc.radius);
                assert!(r.disc.radius <= k * f.view.radius * (1.0 + 1e-12), "the run's disc is {} times a frame's view, over {k}", r.disc.radius / f.view.radius);
            }
            assert!(r.frames == 1 || key.is_some(), "a frame without a key shares no plan");
        }
        assert_eq!(next, frames.len());
    }

    /// **A zoom about a point is one plan an octave** at `k` = 2: 2,000
    /// frames to 1e8 make 27 plans where they made 2,000.
    #[test]
    fn a_zoom_is_one_plan_an_octave() {
        let n = 2000;
        let at = [0.123456789012, -0.987654321098];
        let frames: Vec<Frame> = (0..n).map(|i| frame(7, 1e8f64.powf(i as f64 / (n - 1) as f64), at)).collect();
        let runs = schedule(&frames, 2.0);
        holds(&frames, &runs, 2.0);
        println!("a zoom to 1e8 in {n} frames: {} runs at k = 2, {} at 4, {} at 1.25", runs.len(), schedule(&frames, 4.0).len(), schedule(&frames, 1.25).len());
        assert_eq!(runs.len(), 27, "log2(1e8) is 26.6");
        // A zoom in is planned for its first frame's view: the widest.
        assert_eq!(runs[0].disc, frames[0].view);
        // And backwards, a zoom out, the same count.
        let back: Vec<Frame> = frames.iter().rev().copied().collect();
        let out = schedule(&back, 2.0);
        holds(&back, &out, 2.0);
        assert_eq!(out.len(), 27);
        // Wider, fewer plans.
        let wide = schedule(&frames, 4.0);
        holds(&frames, &wide, 4.0);
        assert_eq!(wide.len(), 14);
        // The same frames, the same schedule.
        assert_eq!(schedule(&frames, 2.0), runs);
    }

    /// **A pan** runs through its plans' discs: at `k` = 2 a run is the
    /// frames within two of a view's radii of travel (the disc about them
    /// is then twice a view's).
    #[test]
    fn a_pan_shares_a_plan_for_two_radii_of_travel() {
        let zoom = 1e6;
        let radius = View::of(zoom, [0.0; 2], W, H).radius;
        // Ten radii of travel in 1,000 frames: a hundredth of a radius a
        // frame, so 2 radii of travel a run -- the disc about a run's
        // views is its travel and two radii across.
        let frames: Vec<Frame> = (0..1000).map(|i| frame(7, zoom, [0.3 + 10.0 * radius * i as f64 / 1000.0, 0.2])).collect();
        let runs = schedule(&frames, 2.0);
        holds(&frames, &runs, 2.0);
        println!("a pan of 10 radii in 1,000 frames: {} runs, the first of {} frames", runs.len(), runs[0].frames);
        assert_eq!(runs.len(), 5);
        assert!((199..=201).contains(&runs[0].frames), "{}", runs[0].frames);
        // The disc is about the run's views, not the first frame's grown.
        let mid = 0.5 * (frames[0].view.centre[0] + frames[runs[0].frames - 1].view.centre[0]);
        assert!((runs[0].disc.centre[0] - mid).abs() < 1e-3 * radius);
    }

    /// **A frame whose flame differs starts a run**, and one that draws
    /// through no plan is a run of its own.
    #[test]
    fn a_frame_of_another_flame_starts_a_run() {
        let at = [0.1, 0.2];
        // Still, the flame changing at frames 3 and 5; frame 7 unplanned.
        let keys = [1, 1, 1, 2, 2, 3, 3];
        let mut frames: Vec<Frame> = keys.iter().map(|k| frame(*k, 1000.0, at)).collect();
        frames.push(Frame { key: None, view: View::of(1000.0, at, W, H) });
        frames.push(Frame { key: None, view: View::of(1000.0, at, W, H) });
        frames.push(frame(3, 1000.0, at));
        let runs = schedule(&frames, 2.0);
        holds(&frames, &runs, 2.0);
        let shape: Vec<(usize, usize)> = runs.iter().map(|r| (r.first, r.frames)).collect();
        assert_eq!(shape, [(0, 3), (3, 2), (5, 2), (7, 1), (8, 1), (9, 1)]);
        assert!(runs[0].holds(2) && !runs[0].holds(3));
        // A flame that moves every frame: every frame its own plan, as
        // before.
        let moving: Vec<Frame> = (0..50).map(|i| frame(i, 1000.0, at)).collect();
        assert_eq!(schedule(&moving, 2.0).len(), 50);
        // A still: one plan.
        let still: Vec<Frame> = (0..50).map(|_| frame(1, 1000.0, at)).collect();
        assert_eq!(schedule(&still, 2.0).len(), 1);
    }

    /// `k` of 1, under it or no number: a run is frames of the very same
    /// view. A view that is no view shares nothing.
    #[test]
    fn nothing_is_shared_that_should_not_be() {
        let at = [0.0, 0.0];
        let frames: Vec<Frame> = (0..20).map(|i| frame(1, 100.0 * 1.01f64.powi(i / 2), at)).collect();
        for k in [1.0, 0.5, f64::NAN, -3.0] {
            let runs = schedule(&frames, k);
            holds(&frames, &runs, 1.0);
            assert_eq!(runs.len(), 10, "k = {k}: pairs of the same view");
        }
        let mut bad = vec![frame(1, 100.0, at); 4];
        bad[1].view.radius = f64::NAN;
        bad[2].view.radius = 0.0;
        assert_eq!(schedule(&bad, 2.0).len(), 4);
        assert!(schedule(&[], 2.0).is_empty());
    }
}
