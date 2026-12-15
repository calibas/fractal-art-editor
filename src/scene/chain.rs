//! **The chaos game's choice of transform, as the chain xaos makes it**
//! (docs/projects/general-deep-zoom.md, step 2). Without xaos each
//! transform is drawn by its weight, independently; with it the draw
//! depends on the transform before: `P(t | s)` is `weight_t * xaos[s][t]`
//! over the row's sum (`select_transform_xaos`), and a row that sums to
//! nothing goes to transform 0, as the shader's selection falls through.
//!
//! Focused Rendering forces a word `a` on a free orbit's point whose last
//! transform is `s`. Under xaos the word's chance is `P(a_1 | s)` times its
//! own transitions, so it depends on `s`, which a plan's table of words
//! cannot carry. A plan therefore gives a word the probability it would
//! have had its first symbol been drawn by weight,
//!
//! ```text
//! P_u(a) = u(a_1) * P(a_2 | a_1) * ... * P(a_n | a_{n-1}),   u(t) = weight_t / total
//! ```
//!
//! draws words by it as it always did, and each forced sample deposits
//! `P(a_1 | s) / u(a_1)` -- what the kernel computes from the weights and
//! the xaos matrix it already holds (`ct_xaos_ratio`). The expectation is
//! the chaos game's own `n` steps on, whatever the chain's stationary law
//! and however many closed groups it has: no stationary distribution is
//! solved for anywhere.

use crate::scene::cylinder::sym_transform;
use crate::scene::transforms::Flame;

/// A flame's transitions: `p[s * n + t]` is `P(t | s)`, `u[t]` the draw by
/// weight alone.
#[derive(Debug, Clone)]
pub struct Chain {
    n: usize,
    p: Vec<f64>,
    u: Vec<f64>,
    /// A transform the game draws has a row of nothing after it.
    dead_end: bool,
}

impl Chain {
    /// The chain of `flame`: its xaos, or where it has none the draw by
    /// weight whatever came before.
    pub fn of(flame: &Flame) -> Chain {
        let n = flame.transforms.len();
        let w: Vec<f64> = flame.transforms.iter().map(|t| (t.weight as f64).max(0.0)).collect();
        let total: f64 = w.iter().sum();
        let u: Vec<f64> = w.iter().map(|x| if total > 0.0 { x / total } else { 0.0 }).collect();
        let xaos = flame.has_xaos();
        let mut p = vec![0.0; n * n];
        let mut dead_end = false;
        for s in 0..n {
            let row: Vec<f64> = (0..n).map(|t| if xaos { w[t] * (flame.get_xaos(s, t) as f64).max(0.0) } else { w[t] }).collect();
            let z: f64 = row.iter().sum();
            dead_end |= w[s] > 0.0 && !(z > 0.0);
            for t in 0..n {
                // A row of nothing goes to transform 0, as the shader's
                // selection does.
                p[s * n + t] = if z > 0.0 { row[t] / z } else { f64::from(u8::from(t == 0)) };
            }
        }
        Chain { n, p, u, dead_end }
    }

    /// **Whether some transform the game draws leads nowhere**: xaos lets
    /// nothing follow it. The game then takes transform 0 whatever its
    /// weight, which is no chance a plan can give a word; such a flame is
    /// refused (`NoCylinders::Xaos`).
    pub fn dead_end(&self) -> bool {
        self.dead_end
    }

    /// `P(to | from)`, by transform index.
    pub fn step(&self, from: usize, to: usize) -> f64 {
        if from < self.n && to < self.n {
            self.p[from * self.n + to]
        } else {
            0.0
        }
    }

    /// `u(t)`: the draw by weight alone.
    pub fn by_weight(&self, t: usize) -> f64 {
        self.u.get(t).copied().unwrap_or(0.0)
    }

    /// **What applying `new` BEFORE a word multiplies its probability by**
    /// (the planners refine a word by the symbol applied first): the word
    /// starting at `first` had `u(first)`, and has `u(new) * P(first |
    /// new)` now. For the empty word, `u(new)`. Arms aside: a transform's
    /// chance divides evenly among them, here as without xaos.
    pub fn before(&self, new: usize, first: Option<usize>) -> f64 {
        match first {
            None => self.by_weight(new),
            Some(f) => {
                let uf = self.by_weight(f);
                if uf > 0.0 {
                    self.by_weight(new) * self.step(new, f) / uf
                } else {
                    0.0
                }
            }
        }
    }

    /// `P_u` of a word of symbols (transforms in the low byte, oldest
    /// first), each transform's chance over `arms(transform)`.
    pub fn word(&self, word: &[u32], arms: impl Fn(usize) -> f64) -> f64 {
        let mut prob = 1.0;
        let mut prev: Option<usize> = None;
        for &sym in word {
            let t = sym_transform(sym) as usize;
            prob *= match prev {
                None => self.by_weight(t),
                Some(s) => self.step(s, t),
            } / arms(t).max(1.0);
            prev = Some(t);
        }
        prob
    }

    /// A transform drawn after `from` (or by weight alone, from nothing),
    /// by `unit` in [0, 1).
    pub fn draw(&self, from: Option<usize>, unit: f64) -> usize {
        let mut acc = 0.0;
        for t in 0..self.n {
            acc += match from {
                Some(s) => self.step(s, t),
                None => self.by_weight(t),
            };
            if unit < acc {
                return t;
            }
        }
        // Rounding left `unit` past the sum: the last transform that can
        // be drawn.
        (0..self.n).rev().find(|t| from.map_or(self.by_weight(*t), |s| self.step(s, *t)) > 0.0).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::transforms::Transform;

    fn flame(weights: &[f32], xaos: Option<Vec<Vec<f32>>>) -> Flame {
        let mut f = Flame::default();
        f.transforms = weights
            .iter()
            .map(|w| {
                let mut t = Transform::default();
                t.weight = *w;
                t
            })
            .collect();
        f.xaos = xaos;
        f
    }

    /// Without xaos the chain is the draw by weight; with it each row is
    /// the weights times the row, over their sum, and a row of nothing
    /// goes to transform 0.
    #[test]
    fn the_chain_is_the_shaders_selection() {
        let plain = Chain::of(&flame(&[1.0, 3.0], None));
        assert_eq!((plain.step(0, 1), plain.step(1, 1), plain.by_weight(1)), (0.75, 0.75, 0.75));
        let x = Chain::of(&flame(&[1.0, 3.0, 2.0], Some(vec![vec![0.0, 1.0, 1.0], vec![1.0, 1.0, 2.0], vec![0.0, 0.0, 0.0]])));
        assert_eq!((x.step(0, 0), x.step(0, 1), x.step(0, 2)), (0.0, 0.6, 0.4));
        assert_eq!((x.step(1, 0), x.step(1, 1), x.step(1, 2)), (0.125, 0.375, 0.5));
        assert_eq!((x.step(2, 0), x.step(2, 1), x.step(2, 2)), (1.0, 0.0, 0.0));
    }

    /// The words of one length are every way the game can go: their
    /// probabilities sum to one, and building a word a symbol at a time
    /// from its newest (`before`) gives the word's own.
    #[test]
    fn a_plans_probabilities_are_the_chains() {
        let c = Chain::of(&flame(&[1.0, 3.0, 2.0], Some(vec![vec![0.0, 1.0, 1.0], vec![1.0, 1.0, 2.0], vec![0.5, 0.0, 1.0]])));
        let mut total = 0.0;
        for a in 0..3u32 {
            for b in 0..3u32 {
                for d in 0..3u32 {
                    let word = [a, b, d];
                    let whole = c.word(&word, |_| 1.0);
                    // Oldest first: `d` alone, then `b` before it, then `a`.
                    let built = c.before(d as usize, None) * c.before(b as usize, Some(d as usize)) * c.before(a as usize, Some(b as usize));
                    assert!((whole - built).abs() < 1e-12, "{word:?}: {whole} against {built}");
                    total += whole;
                }
            }
        }
        assert!((total - 1.0).abs() < 1e-12, "the words' probabilities sum to {total}");
    }
}
