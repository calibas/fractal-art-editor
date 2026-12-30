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
use crate::scene::ifs_analysis::transform_affine_2d;
use crate::scene::transforms::Flame;
use crate::variations::VariationRegistry;

/// How near nothing a copy and its way back must be together, to be a pair
/// (`Chain::folded`): what f32 coefficients leave of an exact inverse, and
/// far less than any turn or step meant.
const UNDONE: f64 = 1e-6;

/// The most pairs in a row summed over (`Chain::folded`).
const FOLDS: usize = 4096;

/// Whether `t` is some pair's way back.
fn backs_hold(pairs: &[(usize, usize)], t: usize) -> bool {
    pairs.iter().any(|p| p.1 == t)
}

/// A flame's chain without its undone copies (`Chain::folded`).
#[derive(Debug, Clone)]
pub struct Folded {
    /// The chances of a word without them. A row can sum past one: it
    /// counts every copy shown on the way.
    pub chain: Chain,
    /// The transforms of the pairs, copies and ways back: what is left
    /// moves the point.
    pub aside: Vec<bool>,
    /// The ways back, in no word.
    pub back: Vec<usize>,
}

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

    /// **The chain with each copy's way back left out**: `None` for a
    /// flame that has none.
    ///
    /// A tiling drawn as copies of itself is a few shapes that shrink, and
    /// beside them pairs of transforms: one that turns the point into its
    /// place in the picture and shows it there, and a hidden one after it
    /// that turns it back (docs/main/FOCUSED-RENDERING.md, *Copies that
    /// are undone*). Such a pair neither moves the point nor changes its
    /// colour, so a word with one in it and the same word without draw the
    /// same picture -- but no turn shrinks anything, so no planner's words
    /// would end, and the ways to write one word grow with its length.
    ///
    /// Here a pair is a step of nothing: `P'(t | s) = P(t | s) + sum over
    /// pairs (c, back) of P(c | s) * P'(t | back)`, the chance of coming to
    /// `t` after `s` by way of any number of pairs. A word read from its
    /// newest symbol to its oldest skips every pair it meets and stops at
    /// the symbol that completes it, so its oldest symbol follows the free
    /// orbit's transform directly -- the deposit's ratio is the same
    /// `P(a_1 | s) / u(a_1)` -- and the words are still a choice of one
    /// for every way the game can have gone. A copy is a word's newest
    /// symbol or none of it (nothing but its way back follows it), and a
    /// way back is in no word.
    ///
    /// A pair is told by its maps (`UNDONE`), so it takes affine ones: the
    /// copy followed by its way back alone, the way back by nothing else
    /// reached and hidden, both leaving the colour as it was.
    pub fn folded(flame: &Flame, registry: &VariationRegistry) -> Option<Folded> {
        if !flame.has_xaos() {
            return None;
        }
        let c = Self::of(flame);
        let n = c.n;
        if c.dead_end {
            return None;
        }
        let live = |t: usize| c.u[t] > 0.0;
        let keeps_colour = |t: usize| flame.transforms[t].color_speed == 1.0;
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for s in (0..n).filter(|&s| live(s) && keeps_colour(s)) {
            let mut after = (0..n).filter(|&t| c.p[s * n + t] > 0.0);
            let (Some(back), None) = (after.next(), after.next()) else { continue };
            let only_way = (0..n).all(|r| r == s || !live(r) || c.p[r * n + back] == 0.0);
            if back == s || !only_way || !keeps_colour(back) || flame.shown(back) > 0.0 {
                continue;
            }
            let (Ok(out), Ok(home)) = (transform_affine_2d(&flame.transforms[s], registry), transform_affine_2d(&flame.transforms[back], registry)) else { continue };
            let both = home.then_after(&out);
            let size = 1.0 + out.t[0].abs().max(out.t[1].abs());
            let off = (0..2).flat_map(|r| [both.m[r][0] - f64::from(u8::from(r == 0)), both.m[r][1] - f64::from(u8::from(r == 1)), both.t[r] / size]);
            if off.into_iter().all(|v| v.abs() <= UNDONE) {
                pairs.push((s, back));
            }
        }
        // A way back that is itself undone would be in two pairs.
        let backs: Vec<usize> = pairs.iter().map(|p| p.1).collect();
        pairs.retain(|p| !backs.contains(&p.0));
        if pairs.is_empty() {
            return None;
        }
        // From each way back, summed over the pairs that may follow it
        // before the game goes on; then from every other transform.
        let mut from_back: Vec<Vec<f64>> = pairs.iter().map(|&(_, back)| c.p[back * n..back * n + n].to_vec()).collect();
        let plain = from_back.clone();
        let mut settled = false;
        for _ in 0..FOLDS {
            let next: Vec<Vec<f64>> =
                (0..pairs.len()).map(|i| (0..n).map(|t| plain[i][t] + pairs.iter().zip(&from_back).map(|(&(copy, _), row)| plain[i][copy] * row[t]).sum::<f64>()).collect()).collect();
            let moved = next.iter().flatten().zip(from_back.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            from_back = next;
            if moved < 1e-15 {
                settled = true;
                break;
            }
        }
        // Copies that lead only to copies: the game never comes back to a
        // shape, and there is no sum.
        if !settled {
            return None;
        }
        let mut aside = vec![false; n];
        pairs.iter().for_each(|&(copy, back)| (aside[copy], aside[back]) = (true, true));
        let mut p = vec![0.0; n * n];
        for s in (0..n).filter(|&s| !aside[s]) {
            for t in (0..n).filter(|t| !backs_hold(&pairs, *t)) {
                p[s * n + t] = c.p[s * n + t] + pairs.iter().zip(&from_back).map(|(&(copy, _), row)| c.p[s * n + copy] * row[t]).sum::<f64>();
            }
        }
        let back = pairs.iter().map(|p| p.1).collect();
        Some(Folded { chain: Chain { n, p, u: c.u, dead_end: false }, aside, back })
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

    /// **How often the game is at each transform**, in the long run: the
    /// share of its samples each one makes. By weight alone where nothing
    /// depends on the transform before; under xaos the chain's own, from a
    /// start by weight (closed groups keep what falls to each).
    pub fn shares(&self) -> Vec<f64> {
        let mut at = self.u.clone();
        for _ in 0..4096 {
            // Half a step each time, so a cycle settles too.
            let mut next: Vec<f64> = at.iter().map(|a| 0.5 * a).collect();
            for s in (0..self.n).filter(|&s| at[s] > 0.0) {
                for t in 0..self.n {
                    next[t] += 0.5 * at[s] * self.p[s * self.n + t];
                }
            }
            let moved: f64 = next.iter().zip(&at).map(|(a, b)| (a - b).abs()).sum();
            at = next;
            if moved < 1e-10 {
                break;
            }
        }
        at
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
    /// A shape that shrinks and one that turns, and two copies, each shown
    /// and undone by a hidden transform after it.
    pub(crate) fn tiling() -> Flame {
        let linear = |a: f32, b: f32, c: f32, d: f32, e: f32, w: f32| {
            let mut t = Transform::default();
            (t.a, t.b, t.c, t.d, t.e, t.f, t.weight, t.opacity) = (a, b, c, d, e, 0.0, w, 0.0);
            t.variations.clear();
            t.variation_order.clear();
            t.set_variation("linear", 1.0);
            t
        };
        let mut f = Flame::default();
        f.transforms = vec![linear(0.5, 0.0, 0.0, 0.5, 0.6, 1.0), linear(0.4, 0.3, -0.3, 0.4, 0.9, 2.0)];
        for (s, c) in [(0.0f32, -1.0f32), (0.8, 0.6)] {
            f.transforms.push(linear(c, -s, s, c, 0.0, 0.5));
            f.transforms.push(linear(c, s, -s, c, 0.0, 0.5));
        }
        for t in &mut f.transforms[2..] {
            t.color_speed = 1.0;
        }
        (f.transforms[2].opacity, f.transforms[4].opacity) = (1.0, 1.0);
        f.xaos = Some(vec![
            vec![1.0, 0.5, 1.0, 0.0, 1.0, 0.0],
            vec![1.0, 0.0, 0.3, 0.0, 1.0, 0.0],
            vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            // A way back that may lead to a copy again.
            vec![1.0, 1.0, 0.0, 0.0, 2.0, 0.0],
            vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            vec![1.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        ]);
        f
    }

    /// The folded chain's chance of each step is the sum over every way
    /// the game goes there by copies that are undone.
    #[test]
    fn a_folded_chain_sums_the_copies_it_leaves_out() {
        let f = tiling();
        let reg = crate::variations::global_registry();
        let c = Chain::of(&f);
        let folded = Chain::folded(&f, &reg).expect("two pairs");
        assert_eq!((&folded.aside[..], &folded.back[..]), (&[false, false, true, true, true, true][..], &[3, 5][..]));
        // Every way by up to twelve pairs, walked one at a time.
        fn ways(c: &Chain, at: usize, to: usize, left: usize) -> f64 {
            c.step(at, to) + if left == 0 { 0.0 } else { [2, 4].iter().map(|&k| c.step(at, k) * if c.step(at, k) > 0.0 { ways(c, k + 1, to, left - 1) } else { 0.0 }).sum() }
        }
        for s in 0..2 {
            for t in [0, 1, 2, 4] {
                let want = ways(&c, s, t, 40);
                assert!((folded.chain.step(s, t) - want).abs() < 1e-9, "{s} to {t}: {} against {want}", folded.chain.step(s, t));
            }
            // It goes on to some shape for certain.
            assert!((folded.chain.step(s, 0) + folded.chain.step(s, 1) - 1.0).abs() < 1e-12);
            assert_eq!((folded.chain.step(s, 3), folded.chain.step(2, s)), (0.0, 0.0));
        }
    }

    /// The shares are what a step leaves as they are; without xaos, the
    /// weights.
    #[test]
    fn the_shares_are_the_chains_own() {
        let plain = Chain::of(&flame(&[1.0, 3.0], None)).shares();
        assert!((plain[0] - 0.25).abs() < 1e-12 && (plain[1] - 0.75).abs() < 1e-12);
        let c = Chain::of(&tiling());
        let at = c.shares();
        assert!((at.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        for t in 0..6 {
            let next: f64 = (0..6).map(|s| at[s] * c.step(s, t)).sum();
            assert!((next - at[t]).abs() < 1e-8, "{t}: {next} against {}", at[t]);
        }
    }

    /// What is not such a pair is left as it was: a way back that shows,
    /// is not the inverse, changes the colour, or is not all that follows.
    #[test]
    fn only_a_copy_undone_is_folded() {
        let reg = crate::variations::global_registry();
        let pairs = |change: &dyn Fn(&mut Flame)| {
            let mut f = tiling();
            change(&mut f);
            Chain::folded(&f, &reg).map(|f| f.back)
        };
        assert_eq!(pairs(&|_| {}), Some(vec![3, 5]));
        assert_eq!(pairs(&|f| f.transforms[3].opacity = 0.5), Some(vec![5]));
        assert_eq!(pairs(&|f| f.transforms[3].e = 1e-3), Some(vec![5]));
        assert_eq!(pairs(&|f| f.transforms[2].color_speed = 0.9), Some(vec![5]));
        assert_eq!(pairs(&|f| f.xaos.as_mut().unwrap()[2][0] = 0.1), Some(vec![5]));
        assert_eq!(pairs(&|f| f.xaos.as_mut().unwrap()[0][3] = 0.1), Some(vec![5]));
        assert_eq!(pairs(&|f| f.xaos = None), None);
    }
}
