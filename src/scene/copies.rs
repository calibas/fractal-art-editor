//! **The copies post-symmetry plots of a sample**
//! (docs/projects/general-deep-zoom.md, section 12), on the CPU: what
//! `post_symmetry_copy` (`shaders/core/utilities.wgsl`) does at plot time,
//! in f64, for the planners.
//!
//! Post-symmetry is not part of the flame's dynamics. Each sample is
//! plotted `count` times, at `copy(p, k)`: turned about a centre (`Point`),
//! or shifted, turned and mirrored (the axis kinds, whose copy 0 is itself
//! shifted and turned). Every copy is an isometry of the plane, so a disc
//! goes to a disc of the same radius about its centre's copy -- which is
//! all a planner needs: **a word reaches the view where some copy of its
//! image does**, and a sample is in it where some copy of it is. A plan
//! made so holds every word whose forced samples can plot into the frame;
//! the kernel plots each forced sample through every copy, as it plots
//! any sample.

use crate::scene::transforms::{Flame, PostSymmetryType};

/// A flame's post-symmetry, as the shader has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Copies {
    kind: PostSymmetryType,
    order: u32,
    centre: [f64; 2],
    half_distance: f64,
    /// Radians, as the shader is given it (`rotation_deg` converted).
    rotation: f64,
}

impl Copies {
    /// `flame`'s post-symmetry; `None` where it has none.
    pub fn of(flame: &Flame) -> Option<Copies> {
        let s = &flame.post_symmetry;
        (s.ty != PostSymmetryType::None).then(|| Copies {
            kind: s.ty,
            // Clamped as the GPU's is (`GpuPostSymmetry`).
            order: s.order.clamp(1, 32),
            centre: [s.center_x as f64, s.center_y as f64],
            half_distance: s.distance as f64 * 0.5,
            rotation: (s.rotation_deg as f64).to_radians(),
        })
    }

    /// How many copies of a sample are plotted.
    pub fn count(&self) -> u32 {
        match self.kind {
            PostSymmetryType::None => 1,
            PostSymmetryType::Point => self.order,
            PostSymmetryType::XAxis | PostSymmetryType::YAxis => 2,
        }
    }

    /// Copy `k` of `p`: `post_symmetry_copy`, step for step.
    pub fn copy(&self, p: [f64; 2], k: u32) -> [f64; 2] {
        let [cx, cy] = self.centre;
        let turn = |q: [f64; 2], a: f64| {
            let (dx, dy) = (q[0] - cx, q[1] - cy);
            [dx * a.cos() - dy * a.sin() + cx, dx * a.sin() + dy * a.cos() + cy]
        };
        match self.kind {
            PostSymmetryType::None => p,
            PostSymmetryType::Point => {
                if k == 0 {
                    p
                } else {
                    turn(p, k as f64 * std::f64::consts::TAU / self.order as f64)
                }
            }
            PostSymmetryType::XAxis | PostSymmetryType::YAxis => {
                let x_axis = self.kind == PostSymmetryType::XAxis;
                // Shifted along the flip direction, turned, and for copy
                // 1 mirrored.
                let shifted = if x_axis { [p[0], p[1] + self.half_distance] } else { [p[0] + self.half_distance, p[1]] };
                let q = turn(shifted, -self.rotation);
                match (k, x_axis) {
                    (1, true) => [q[0], 2.0 * cy - q[1]],
                    (1, false) => [2.0 * cx - q[0], q[1]],
                    _ => q,
                }
            }
        }
    }

    /// How far from `to` the nearest copy of `p` is plotted.
    pub fn nearest(&self, p: [f64; 2], to: [f64; 2]) -> f64 {
        (0..self.count()).map(|k| dist(self.copy(p, k), to)).fold(f64::INFINITY, f64::min)
    }

    /// A bound on how far from the origin a point can be and have a copy
    /// within `radius` of `to`: the copies are isometries about the
    /// centre, after a shift.
    pub fn reach(&self, to: [f64; 2], radius: f64) -> f64 {
        dist(self.centre, [0.0, 0.0]) + dist(to, self.centre) + radius + self.half_distance.abs()
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How far from `to` the nearest plotted copy of `p` is: `p` itself where
/// the flame has no post-symmetry.
pub fn nearest(copies: Option<&Copies>, p: [f64; 2], to: [f64; 2]) -> f64 {
    copies.map_or_else(|| dist(p, to), |c| c.nearest(p, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::transforms::PostSymmetry;

    fn copies(ty: PostSymmetryType, order: u32) -> Copies {
        let mut f = Flame::default();
        f.post_symmetry = PostSymmetry { ty, order, center_x: 0.3, center_y: -0.2, distance: 0.5, rotation_deg: 25.0 };
        Copies::of(&f).expect("a symmetry")
    }

    /// Every copy keeps distances, so a disc's copy is the disc about its
    /// centre's copy: what the planners' tests rest on. And the kinds'
    /// own facts: a point copy 0 is the sample, its copies close up after
    /// `order` turns, and an axis's two copies mirror each other in its
    /// line.
    #[test]
    fn a_copy_is_an_isometry() {
        let (a, b) = ([0.7, 0.1], [-0.4, 0.9]);
        for (ty, order) in [(PostSymmetryType::Point, 5), (PostSymmetryType::XAxis, 3), (PostSymmetryType::YAxis, 3)] {
            let c = copies(ty, order);
            assert_eq!(c.count(), if ty == PostSymmetryType::Point { 5 } else { 2 });
            for k in 0..c.count() {
                let d = dist(c.copy(a, k), c.copy(b, k));
                assert!((d - dist(a, b)).abs() < 1e-12, "{ty:?} copy {k} moved two points from {} apart to {d}", dist(a, b));
            }
        }
        let point = copies(PostSymmetryType::Point, 5);
        assert_eq!(point.copy(a, 0), a);
        let mut q = a;
        for _ in 0..5 {
            q = point.copy(q, 1);
        }
        assert!(dist(q, a) < 1e-12, "five turns of a fifth do not close");
        let x = copies(PostSymmetryType::XAxis, 3);
        let (p0, p1) = (x.copy(a, 0), x.copy(a, 1));
        assert!((p0[0] - p1[0]).abs() < 1e-12 && ((p0[1] + p1[1]) / 2.0 + 0.2).abs() < 1e-6, "the X axis's copies do not mirror in y = -0.2");
        let y = copies(PostSymmetryType::YAxis, 3);
        let (p0, p1) = (y.copy(a, 0), y.copy(a, 1));
        assert!((p0[1] - p1[1]).abs() < 1e-12 && ((p0[0] + p1[0]) / 2.0 - 0.3).abs() < 1e-6, "the Y axis's copies do not mirror in x = 0.3");
        assert!(Copies::of(&Flame::default()).is_none());
    }
}
