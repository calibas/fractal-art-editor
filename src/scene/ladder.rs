//! **The ladder: a view's words found by sampling**
//! (docs/projects/general-deep-zoom.md). The third planner of Focused
//! Rendering, for flames the proving planners refuse, and the experiments
//! that measured it (the tests below).
//!
//! A sample of a flame's measure is `x = f_w(s)`: a word `w` of `L`
//! symbols drawn by the weights, applied to a point `s` of the measure.
//! (Under xaos the word is drawn by the chain, from the transform `s` was
//! last through: see `Prior`.) The view is a rare event of that prior. Discs
//! `D_1 > D_2 > ... > D_K = V` about the view's centre are levels a
//! population of samples is held to in turn: keep those in the next
//! disc, refill by copying, and move each copy by redrawing its OLDEST
//! symbols and its start from the prior, taking the move only if the new
//! point is still in the disc (sequential Monte Carlo for a static rare
//! event: Cerou, Del Moral, Furon & Guyader 2012; the move is Gobet &
//! Liu's partial shaking with rejection, 2015).
//!
//! The samples it leaves at the view each end with a word that reaches
//! it. Those words, cut to one length, are a plan: each one's probability
//! is the product of its symbols' chances, exactly, so the replay arm
//! draws them as it draws any plan's. What such a plan has no proof of is
//! that it holds EVERY word that reaches the view; how much of the view's
//! light it is estimated to miss is measured by holding each run out, and
//! said (`Cylinders::unfound`).
//!
//! It asks one thing of a flame, that the planner's kernel builds for it
//! (`PlanGpu::endpoints`: any word applied to any points by the render's
//! own maps). No inverse, no bound, no contraction proved.

use crate::scene::backward::PlanOptions;
use crate::scene::chain::Chain;
use crate::scene::cylinder::{sym_transform, Cylinder, Cylinders, NoCylinders, View};
use crate::scene::plan_gpu::{EvalJob, GpuPlanner, PlanGpu};
use crate::scene::transforms::Flame;
use crate::variations::VariationRegistry;
use std::collections::HashMap;

/// A small deterministic stream.
pub(crate) struct Lcg(pub u64);
impl Lcg {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.unit() * n as f64) as usize).min(n.saturating_sub(1))
    }
}

/// The prior over words: the flame's symbols -- its transforms, arm by
/// arm (`word_tree::alphabet`) -- drawn as the chaos game draws them: a
/// transform by its weight, or under xaos by the chain after the transform
/// before it (`scene::chain`), then one of its arms, evenly.
pub(crate) struct Prior {
    /// Every symbol.
    syms: Vec<u32>,
    /// Each transform's symbols; none for a transform never drawn.
    arms: Vec<Vec<u32>>,
    chain: Chain,
    /// Whether a draw depends on the transform before it.
    xaos: bool,
    /// Whether some map draws (`draws`): each step then carries a seed.
    seeded: bool,
    /// Each transform's opacity (`Flame::shown`): the share of the
    /// points it makes that the game plots.
    shown: Vec<f64>,
}

/// **Whether some live map of `flame` draws** beyond its arm: an active
/// variation with `NeedsRng` that is not armed. A step of such a flame's
/// word has the coordinates of its draws beside its symbol
/// (general-deep-zoom.md, step 3; `ct_rng_at`): the kernel draws that
/// step's randomness from them, so a move that keeps the step keeps its
/// draws.
fn draws(flame: &Flame, registry: &VariationRegistry) -> bool {
    flame.transforms.iter().filter(|t| t.weight > 0.0).any(|t| {
        t.variations.iter().filter(|(_, w)| **w != 0.0).any(|(name, _)| {
            registry.get(name).is_some_and(|info| info.has_feature(crate::variations::Feature::NeedsRng)) && crate::variations::bound::arms_for(name).is_none()
        })
    })
}

impl Prior {
    pub(crate) fn of(flame: &Flame, registry: &VariationRegistry) -> Prior {
        let alphabet = crate::scene::word_tree::alphabet(flame, registry);
        let mut arms = vec![Vec::new(); flame.transforms.len()];
        for (sym, _) in &alphabet {
            arms[sym_transform(*sym) as usize].push(*sym);
        }
        Prior { syms: alphabet.iter().map(|l| l.0).collect(), arms, chain: Chain::of(flame), xaos: flame.has_xaos(), seeded: draws(flame, registry), shown: (0..flame.transforms.len()).map(|i| flame.shown(i)).collect() }
    }

    /// A word's probability in a plan: its first symbol drawn by weight,
    /// each one after by the chain (`Chain::word`) -- without xaos, the
    /// product of its symbols' chances -- times how much of its last
    /// transform shows.
    fn of_word(&self, w: &[u32]) -> f64 {
        self.chain.word(w, |t| self.arms.get(t).map_or(1.0, |a| a.len() as f64)) * self.shows(w)
    }

    /// How much of the points of a word show: its last transform's
    /// opacity.
    fn shows(&self, w: &[u32]) -> f64 {
        w.last().and_then(|s| self.shown.get(sym_transform(*s) as usize)).copied().unwrap_or(1.0)
    }

    /// A symbol drawn after transform `prev` (by weight alone, after none).
    fn draw(&self, prev: Option<usize>, rng: &mut Lcg) -> u32 {
        let t = self.chain.draw(prev, rng.unit());
        match self.arms[t].len() {
            0 => t as u32,
            1 => self.arms[t][0],
            k => self.arms[t][rng.below(k)],
        }
    }

    /// The coordinates of a step's draws for each of `out`: the first
    /// draw's cell of 65,536 in the upper half, the second's in the lower
    /// (`ct_rng_at`). Nothing drawn where no map of the flame draws.
    fn draws(&self, out: &mut [u32], rng: &mut Lcg) {
        if self.seeded {
            for d in out {
                *d = (rng.unit() * 4_294_967_296.0) as u32;
            }
        }
    }

    /// `out` drawn in order, the first after `prev`.
    fn fill(&self, mut prev: Option<usize>, out: &mut [u32], rng: &mut Lcg) {
        for s in out {
            *s = self.draw(prev, rng);
            prev = Some(sym_transform(*s) as usize);
        }
    }
}

/// **The start points the kernel made for a flame**, and the transform
/// each one's word ended with: under xaos, what the first symbol of a
/// word applied to it is drawn after.
pub struct Starts {
    pub points: Vec<[f64; 2]>,
    pub last: Vec<u32>,
    /// **Which transforms forget their input**: the same draws on two
    /// points give the same output (a blur alone in its transform, a curve
    /// drawn at random). Nothing before such a step is part of a sample,
    /// so a head is cut at its newest one (`run_with`). Asked of the
    /// kernel, per flame, with nothing written per variation; empty where
    /// it was not asked.
    pub forgets: Vec<bool>,
}

/// Map evaluations made, for the cost of a run.
#[derive(Default)]
pub(crate) struct Cost {
    maps: u64,
    batches: u64,
    /// Past f32: batches in offsets, the seconds in them, the seconds
    /// making references and their tables, and the references made.
    deep_batches: u64,
    deep_eval: f64,
    deep_refs: f64,
    refs: u64,
    /// Past f32: moves asked for, those not made (they keep fewer symbols
    /// than their sample's reference is of, or the sample has none), and
    /// those made that landed out of their reference's piece.
    deep_moves: u64,
    unmade: u64,
    far: u64,
    /// Seconds in the f32 batches.
    eval: f64,
}

/// Apply each of `n` words (`l` symbols each, oldest first, flat) to its
/// start point; where each lands, in f32 as the render has it. With
/// `draws` (one a symbol, as `Prior::draws` makes them) each step's
/// randomness is its own draws'.
fn eval(gpu: &mut PlanGpu, words: &[u32], draws: Option<&[u32]>, l: usize, start: &[u32], cost: &mut Cost) -> Vec<Option<[f32; 2]>> {
    let idx: Vec<[u32; 1]> = start.iter().map(|s| [*s]).collect();
    cost.maps += words.len() as u64;
    cost.batches += 1;
    let t0 = web_time::Instant::now();
    let out = match draws {
        None => {
            let jobs: Vec<EvalJob> = words.chunks_exact(l).zip(&idx).map(|(w, i)| EvalJob { word: w, points: i }).collect();
            gpu.endpoints(&jobs)
        }
        Some(draws) => {
            let steps: Vec<u32> = words.iter().zip(draws).flat_map(|(w, d)| [*w, *d]).collect();
            let jobs: Vec<EvalJob> = steps.chunks_exact(2 * l).zip(&idx).map(|(w, i)| EvalJob { word: w, points: i }).collect();
            gpu.endpoints_drawn(&jobs)
        }
    };
    cost.eval += t0.elapsed().as_secs_f64();
    out
}

/// **What a climb past f32 is given** (general-deep-zoom.md, section 13,
/// item 6): the flame's maps in f64 with their derived differences, and
/// the start points as the kernel holds them. A level of radius under
/// `below` tests its samples in offsets from references made of the
/// population (`deep_refs`).
#[derive(Clone, Copy)]
pub(crate) struct Deep<'a> {
    flame: &'a Flame,
    carried: &'a crate::scene::carried::Carried,
    points: &'a [[f64; 2]],
    below: f64,
}

/// A level's reference: the newest symbols it is of, its `m` and chains,
/// and how far from a base (squared) a sample at `m` is still its piece.
struct DeepRef {
    suffix: Vec<u32>,
    wr: crate::scene::backward::WordRefs,
    apart2: f32,
}

/// A sample no reference carries: it stays where it is.
const NO_REF: u32 = u32::MAX;

/// What a level's test may be off by, as a share of its radius: what `m`
/// is chosen for (`Runs::reference`). The render's is a twentieth of a
/// pixel; a level only has to tell inside from outside.
const DEEP_TOLERANCE: f64 = 0.01;

/// A reference's chains at most: the shader's bound (`ct_offsets`).
const DEEP_CHAINS: usize = 16;

/// **Levels of radius under this (times the plane's reach) are tested in
/// offsets**: 64 of the radii the kernel's absolute f32 stops at
/// (`backward::GPU_PLAN_RADIUS`), where its end points are still within a
/// third of a percent of the radius.
const DEEP_BELOW: f64 = 64.0 * crate::scene::backward::GPU_PLAN_RADIUS;

/// Under this (times the reach) f64's own references run out of digits.
const DEEP_FLOOR: f64 = 1e-12;

#[cfg(test)]
thread_local! {
    /// Tests: [`DEEP_BELOW`] for plans made on this thread, to force a
    /// climb into offsets where f32 still resolves it, or keep it out.
    pub(crate) static DEEP_BELOW_IS: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

fn deep_below() -> f64 {
    #[cfg(test)]
    if let Some(v) = DEEP_BELOW_IS.with(|c| c.get()) {
        return v;
    }
    DEEP_BELOW
}

/// **A level's references, made of its population** (section 13, item 6).
/// A sample whose word ends in a suffix some reference is of is carried
/// by it; one that is not gives a reference of its own, its whole word
/// run in f64 from its start point as the kernel holds it. Back the
/// references and each sample's (`NO_REF` where its orbit leaves the
/// plane).
fn deep_refs(runs: &mut crate::scene::carried::Runs, words: &[u32], l: usize, start: &[u32], points: &[[f64; 2]], centre: [f64; 2], radius: f64) -> (Vec<DeepRef>, Vec<u32>) {
    let mut refs: Vec<DeepRef> = Vec::new();
    let mut by: HashMap<&[u32], u32> = HashMap::new();
    let mut lengths: Vec<usize> = Vec::new();
    let mut failed: std::collections::HashSet<(u32, &[u32])> = Default::default();
    let mut ref_of = Vec::with_capacity(start.len());
    for (i, &s) in start.iter().enumerate() {
        let w = &words[i * l..(i + 1) * l];
        if let Some(&r) = lengths.iter().find_map(|&h| by.get(&w[l - h..])) {
            ref_of.push(r);
            continue;
        }
        if failed.contains(&(s, w)) {
            ref_of.push(NO_REF);
            continue;
        }
        let syms: Vec<u32> = w.iter().map(|&s| sym_transform(s)).collect();
        match runs.reference(&syms, as_held(points[s as usize]), centre, radius, DEEP_TOLERANCE) {
            Some((m, chain, apart)) => {
                if !lengths.contains(&(l - m)) {
                    lengths.push(l - m);
                }
                by.insert(&w[m..], refs.len() as u32);
                ref_of.push(refs.len() as u32);
                refs.push(DeepRef { suffix: w[m..].to_vec(), wr: crate::scene::backward::WordRefs { m, chains: vec![chain] }, apart2: (apart * apart) as f32 });
            }
            None => {
                failed.insert((s, w));
                ref_of.push(NO_REF);
            }
        }
    }
    (refs, ref_of)
}

/// A start point as the kernel holds it: rounded to f32.
fn as_held(p: [f64; 2]) -> [f64; 2] {
    [p[0] as f32 as f64, p[1] as f32 as f64]
}

/// The references as the kernel reads them, written to it; back each
/// one's record and block.
fn deep_table(gpu: &mut PlanGpu, rows: &[f32], l: usize, refs: &[DeepRef]) -> Vec<[u32; 2]> {
    let pairs: Vec<(&[u32], &crate::scene::backward::WordRefs)> = refs.iter().map(|r| (&r.suffix[..], &r.wr)).collect();
    let table = crate::scene::carried::RefTable::of(rows, l, &pairs);
    gpu.set_ladder_table(&table.floats);
    table.at
}

/// **Samples in offsets** (`PlanGpu::ladder_offsets`): each of `only` (or
/// all) that a reference carries, its end less the centre and its squared
/// distance from the nearest base at `m`. `None` for a sample not asked,
/// without a reference, or whose end is no number.
#[allow(clippy::too_many_arguments)]
fn deep_eval(gpu: &mut PlanGpu, flame: &Flame, words: &[u32], l: usize, start: &[u32], ref_of: &[u32], at: &[[u32; 2]], only: Option<&[bool]>, cost: &mut Cost) -> Vec<Option<[f32; 3]>> {
    let n = start.len();
    let picked: Vec<usize> = (0..n).filter(|&i| ref_of[i] != NO_REF && only.is_none_or(|o| o[i])).collect();
    let mut w = Vec::with_capacity(picked.len() * l);
    let mut meta = Vec::with_capacity(picked.len());
    for &i in &picked {
        w.extend_from_slice(&words[i * l..(i + 1) * l]);
        let [record, block] = at[ref_of[i] as usize];
        meta.push([record, block, start[i], 0]);
    }
    cost.maps += w.len() as u64;
    cost.batches += 1;
    cost.deep_batches += 1;
    let t0 = web_time::Instant::now();
    let got = gpu.ladder_offsets(flame, &w, l, &meta);
    cost.deep_eval += t0.elapsed().as_secs_f64();
    let mut out = vec![None; n];
    for (&i, g) in picked.iter().zip(&got) {
        if g[0].abs() <= 1e30 && g[1].abs() <= 1e30 && g[2].is_finite() {
            out[i] = Some([g[0], g[1], g[2]]);
        }
    }
    out
}

fn inside(p: &Option<[f32; 2]>, centre: [f64; 2], radius: f64) -> bool {
    p.is_some_and(|p| {
        let (dx, dy) = (p[0] as f64 - centre[0], p[1] as f64 - centre[1]);
        dx * dx + dy * dy <= radius * radius
    })
}

/// The levels, and at each the head lengths a move may keep.
#[derive(Clone, Debug)]
pub(crate) struct Schedule {
    /// The discs' radii, largest first; the last is the view's.
    radii: Vec<f64>,
    /// `keeps[k]`: how many of the newest symbols a move at level `k` may
    /// keep, drawn uniformly.
    keeps: Vec<Vec<usize>>,
    /// The longest of the best-reaching head lengths at each level.
    top: Vec<usize>,
}

impl Schedule {
    /// Radii halving from the first disc under `top` down to `radius`,
    /// every head length allowed at every level (a pilot's schedule).
    fn halving(radius: f64, top: f64, l: usize) -> Schedule {
        let mut radii = vec![radius];
        while radii[0] * 2.0 < top {
            radii.insert(0, radii[0] * 2.0);
        }
        let keeps = vec![(0..=l).collect(); radii.len()];
        let top = vec![l; radii.len()];
        Schedule { radii, keeps, top }
    }
}

/// What one run of the ladder gives. The planner reads its share, its
/// heads and its moves; the rest is the experiments'.
#[allow(dead_code)]
pub(crate) struct Run {
    /// The share kept at each level.
    shares: Vec<f64>,
    /// Their product: the view's share of the measure.
    share: f64,
    /// The population at the view: every point is in it.
    pts: Vec<[f32; 2]>,
    /// That population and each one a further sweep at the view made of
    /// it (`stay` of them), back to back.
    stayed: Vec<[f32; 2]>,
    /// How many populations `stayed` holds.
    populations: usize,
    /// The share of the samples no sweep of the stay moved.
    frozen: f64,
    /// The newest `head` symbols of every sample of every population at
    /// the view, and how many samples ended with each: the heads this run
    /// found.
    found: HashMap<Vec<u32>, u32>,
    /// The first population's words, flat (`l` each, oldest symbol first).
    words: Vec<u32>,
    /// Per level, per head length: moves proposed, moves taken, and the
    /// taken moves' squared distances summed, in the level's radius.
    moves: Vec<Vec<(u64, u64, f64)>>,
    /// Per level: distinct points in the population after its sweeps.
    distinct: Vec<usize>,
    /// The caller's `stop` said to: the run is cut short and holds nothing
    /// to use.
    stopped: bool,
    /// Per level in offsets (zero for the others): the references made,
    /// the samples none carries, and the moves not made for keeping fewer
    /// symbols than their sample's reference is of.
    deep: Vec<(usize, usize, u64)>,
}

/// How a run is made.
#[derive(Clone, Copy)]
pub(crate) struct Climb<'a> {
    /// Samples in the population.
    n: usize,
    /// Symbols a word.
    l: usize,
    /// Moves a level.
    sweeps: usize,
    /// More sweeps at the view, each one's population kept.
    stay: usize,
    /// How many of a word's newest symbols are remembered as its head.
    head: usize,
    /// The flame's post-symmetry, where it has one: a sample is in a disc
    /// where some copy of it is.
    copies: Option<crate::scene::copies::Copies>,
    /// Past f32: what the levels in offsets need.
    deep: Option<Deep<'a>>,
}

/// **One run.** A population of `n` samples held to each level of `sched`
/// in turn, and `stay` more sweeps at the view: once the population is at
/// the view, a sweep there is `n` more samples of it for `n` words. `m`
/// start points are uploaded to `gpu`, `starts` what the kernel knows of
/// them and of the flame's steps (`Starts`). `stop` is asked at every
/// sweep.
///
/// **A head is cut at its newest step that forgets its input**
/// (`Starts::forgets`): every history before a blur is the same sample
/// after it, so the samples whose newest such step is `k` symbols back are
/// one word of `k + 1` symbols, found by all of them together, where each
/// would be a head of its own found once.
///
/// **A sample whose last transform is hidden** (opacity 0) is in no disc:
/// the game plots nothing there. One partly shown counts whole here and by
/// its opacity where the runs are read (`read`).
///
/// **Under xaos** a word is drawn by the chain from its start's last
/// transform, and a move that keeps the newest `d` symbols changes what
/// the first of them was drawn after: the move is taken with the chance
/// `P(h | new) / P(h | old)` (at most one), `h` that symbol and `new`,
/// `old` the transforms before it -- Metropolis-Hastings with the prior as
/// the proposal, so the population stays the chain's own held to the disc.
///
/// **Past f32** (`Climb::deep`; section 13, item 6) a level's samples are
/// tested in offsets: references are made of the level's population as it
/// is refilled (`deep_refs`), the population is placed again by them, and
/// a move is tested by its sample's reference -- so it is made only where
/// it keeps the symbols that reference is of, and taken only where it
/// lands within the reference's piece. From there on a sample's point is
/// its end LESS THE CENTRE.
#[allow(clippy::too_many_arguments)]
fn run_with(gpu: &mut PlanGpu, prior: &Prior, starts: &Starts, centre: [f64; 2], sched: &Schedule, climb: Climb, stop: &dyn Fn() -> bool, rng: &mut Lcg, cost: &mut Cost) -> Run {
    let lasts = &starts.last[..];
    let forgets = |sym: u32| starts.forgets.get(sym_transform(sym) as usize).copied().unwrap_or(false);
    let Climb { n, l, sweeps, stay, head, copies, deep } = climb;
    let mut deep_runs = deep.map(|d| d.carried.runs());
    let deep_rows = deep.map(|d| d.carried.rows());
    // Whether `pts` are ends less the centre (after the first level in
    // offsets), and this level's references.
    let mut relative = false;
    let mut refs: Vec<DeepRef> = Vec::new();
    let mut ref_of: Vec<u32> = Vec::new();
    let mut ref_at: Vec<[u32; 2]> = Vec::new();
    let origin = [0.0f64, 0.0];
    // Under post-symmetry a sample is in a disc where some copy of it is
    // plotted there (`scene::copies`).
    let inside = |p: &Option<[f32; 2]>, centre: [f64; 2], radius: f64| match copies {
        None => inside(p, centre, radius),
        Some(c) => p.is_some_and(|p| c.nearest([p[0] as f64, p[1] as f64], centre) <= radius),
    };
    let head = head.min(l);
    let levels = sched.radii.len();
    let m = lasts.len();
    let after = |s: u32| Some(lasts[s as usize] as usize);
    let mut start: Vec<u32> = (0..n).map(|_| rng.below(m) as u32).collect();
    let mut words = vec![0u32; n * l];
    for (w, s) in words.chunks_exact_mut(l).zip(&start) {
        prior.fill(after(*s), w, rng);
    }
    // Each step's draws, where the flame's maps draw (else nothing).
    let mut drawn = vec![0u32; if prior.seeded { n * l } else { 0 }];
    prior.draws(&mut drawn, rng);
    let seeded = prior.seeded;
    let mut pts = eval(gpu, &words, seeded.then_some(&drawn[..]), l, &start, cost);
    let mut out = Run {
        shares: Vec::new(),
        share: 1.0,
        pts: Vec::new(),
        stayed: Vec::new(),
        populations: 0,
        frozen: 0.0,
        found: HashMap::new(),
        words: Vec::new(),
        moves: vec![vec![(0, 0, 0.0); l + 1]; levels],
        distinct: Vec::new(),
        stopped: false,
        deep: vec![(0, 0, 0); levels],
    };
    // A head is its symbols: the draws of its steps are the sample's, not
    // the word's.
    let remember = |found: &mut HashMap<Vec<u32>, u32>, words: &[u32]| {
        for w in words.chunks_exact(l) {
            let h = &w[l - head..];
            let from = h.iter().rposition(|s| forgets(*s)).unwrap_or(0);
            *found.entry(h[from..].to_vec()).or_insert(0) += 1;
        }
    };
    for k in 0..levels {
        let radius = sched.radii[k];
        let alive: Vec<usize> = (0..n).filter(|i| prior.shows(&words[..(i + 1) * l]) > 0.0 && if relative { self::inside(&pts[*i], origin, radius) } else { inside(&pts[*i], centre, radius) }).collect();
        let share = alive.len() as f64 / n as f64;
        out.shares.push(share);
        out.share *= share;
        if alive.is_empty() {
            return out;
        }
        // Refill: `n` copies drawn from the survivors (multinomial).
        let mut w2 = Vec::with_capacity(n * l);
        let mut d2 = Vec::with_capacity(drawn.len());
        let mut s2 = Vec::with_capacity(n);
        let mut p2 = Vec::with_capacity(n);
        for _ in 0..n {
            let i = alive[rng.below(alive.len())];
            w2.extend_from_slice(&words[i * l..(i + 1) * l]);
            if prior.seeded {
                d2.extend_from_slice(&drawn[i * l..(i + 1) * l]);
            }
            s2.push(start[i]);
            p2.push(pts[i]);
        }
        (words, drawn, start, pts) = (w2, d2, s2, p2);
        // **A level in offsets**: its references, made of the population
        // it starts with, and that population placed again by them. A
        // sample far from every base of its reference is another piece of
        // the word's region, and gives the reference another chain.
        let in_offsets = deep.filter(|d| radius < d.below);
        if let (Some(d), Some(runs), Some(rows)) = (in_offsets, deep_runs.as_mut(), deep_rows.as_ref()) {
            let t0 = web_time::Instant::now();
            (refs, ref_of) = deep_refs(runs, &words, l, &start, d.points, centre, radius);
            ref_at = deep_table(gpu, rows, l, &refs);
            cost.deep_refs += t0.elapsed().as_secs_f64();
            cost.refs += refs.len() as u64;
            let mut got = deep_eval(gpu, d.flame, &words, l, &start, &ref_of, &ref_at, None, cost);
            let mut grew = false;
            for i in 0..n {
                let (Some(g), r) = (got[i], ref_of[i]) else { continue };
                let r = &mut refs[r as usize];
                if !(g[2] > r.apart2) || r.wr.chains.len() >= DEEP_CHAINS {
                    continue;
                }
                let syms: Vec<u32> = words[i * l..(i + 1) * l].iter().map(|&s| sym_transform(s)).collect();
                let Some(chain) = runs.chain(&syms, as_held(d.points[start[i] as usize]), r.wr.m, centre) else { continue };
                // Not a piece a sample before this one gave it already.
                let b = chain.bases[0];
                let near = r.wr.chains.iter().map(|c| (c.bases[0][0] - b[0]).powi(2) + (c.bases[0][1] - b[1]).powi(2)).fold(f64::INFINITY, f64::min);
                if near > r.apart2 as f64 {
                    r.wr.chains.push(chain);
                    grew = true;
                }
            }
            if grew {
                ref_at = deep_table(gpu, rows, l, &refs);
                got = deep_eval(gpu, d.flame, &words, l, &start, &ref_of, &ref_at, None, cost);
            }
            for i in 0..n {
                pts[i] = got[i].filter(|g| g[2] <= refs[ref_of[i] as usize].apart2).map(|g| [g[0], g[1]]);
            }
            relative = true;
            out.deep[k] = (refs.len(), pts.iter().filter(|p| p.is_none()).count(), 0);
        }
        // Move: keep the newest `d` symbols, redraw the older ones and the
        // start from the prior; take it only where it stays in the disc.
        let last = k + 1 == levels;
        let mut moved = vec![false; n];
        for sweep in 0..sweeps + if last { stay } else { 0 } {
            if stop() {
                out.stopped = true;
                return out;
            }
            // The view's first population, then one a sweep past it.
            if last && sweep >= sweeps {
                if sweep == sweeps {
                    out.pts = pts.iter().flatten().copied().collect();
                    out.words = words.clone();
                }
                out.stayed.extend(pts.iter().flatten());
                out.populations += 1;
                remember(&mut out.found, &words);
            }
            let mut prop = words.clone();
            let mut pdrawn = drawn.clone();
            let mut pstart = Vec::with_capacity(n);
            let mut kept = Vec::with_capacity(n);
            for i in 0..n {
                let d = sched.keeps[k][rng.below(sched.keeps[k].len())];
                let s = rng.below(m) as u32;
                prior.fill(after(s), &mut prop[i * l..(i + 1) * l - d], rng);
                if prior.seeded {
                    prior.draws(&mut pdrawn[i * l..(i + 1) * l - d], rng);
                }
                pstart.push(s);
                kept.push(d);
            }
            let ppts = match in_offsets {
                Some(d) => {
                    // A move is tested by its sample's reference: made
                    // where it keeps the symbols the reference is of,
                    // taken where it lands in the reference's piece.
                    let made: Vec<bool> = (0..n).map(|i| ref_of[i] != NO_REF && kept[i] >= refs[ref_of[i] as usize].suffix.len()).collect();
                    out.deep[k].2 += made.iter().filter(|m| !**m).count() as u64;
                    let got = deep_eval(gpu, d.flame, &prop, l, &pstart, &ref_of, &ref_at, Some(&made), cost);
                    cost.deep_moves += n as u64;
                    cost.unmade += made.iter().filter(|m| !**m).count() as u64;
                    cost.far += (0..n).filter(|&i| got[i].is_some_and(|g| g[2] > refs[ref_of[i] as usize].apart2)).count() as u64;
                    (0..n).map(|i| got[i].filter(|g| g[2] <= refs[ref_of[i] as usize].apart2).map(|g| [g[0], g[1]])).collect()
                }
                None => eval(gpu, &prop, seeded.then_some(&pdrawn[..]), l, &pstart, cost),
            };
            for i in 0..n {
                let d = kept[i];
                out.moves[k][d].0 += 1;
                // What the kept head's first symbol was drawn after, before
                // and now.
                let follows = if prior.xaos && d > 0 {
                    let h = sym_transform(words[(i + 1) * l - d]) as usize;
                    let before = |w: &[u32], s: u32| if d == l { lasts[s as usize] as usize } else { sym_transform(w[i * l + l - d - 1]) as usize };
                    let was = prior.chain.step(before(&words, start[i]), h);
                    let now = prior.chain.step(before(&prop, pstart[i]), h);
                    if was > 0.0 {
                        now / was
                    } else {
                        1.0
                    }
                } else {
                    1.0
                };
                let lands = prior.shows(&prop[..(i + 1) * l]) > 0.0 && if relative { self::inside(&ppts[i], origin, radius) } else { inside(&ppts[i], centre, radius) };
                if lands && (follows >= 1.0 || rng.unit() < follows) {
                    out.moves[k][d].1 += 1;
                    if let (Some(a), Some(b)) = (pts[i], ppts[i]) {
                        let (dx, dy) = ((a[0] - b[0]) as f64 / radius, (a[1] - b[1]) as f64 / radius);
                        out.moves[k][d].2 += dx * dx + dy * dy;
                    }
                    words[i * l..(i + 1) * l].copy_from_slice(&prop[i * l..(i + 1) * l]);
                    if prior.seeded {
                        drawn[i * l..(i + 1) * l].copy_from_slice(&pdrawn[i * l..(i + 1) * l]);
                    }
                    start[i] = pstart[i];
                    pts[i] = ppts[i];
                    moved[i] |= last && sweep >= sweeps;
                }
            }
        }
        if last && stay > 0 {
            out.frozen = moved.iter().filter(|m| !**m).count() as f64 / n as f64;
        }
        let mut seen: Vec<[u32; 2]> = pts.iter().flatten().map(|p| [p[0].to_bits(), p[1].to_bits()]).collect();
        seen.sort_unstable();
        seen.dedup();
        out.distinct.push(seen.len());
    }
    remember(&mut out.found, &words);
    if out.populations == 0 {
        out.pts = pts.iter().flatten().copied().collect();
        out.words = words;
    }
    out.stayed.extend(pts.iter().flatten());
    out.populations += 1;
    out
}

/// **The schedule a pilot run gives**: at each level, the head lengths
/// whose moves carry a sample farthest for the words spent -- the mean
/// squared distance a PROPOSED move covers (a refused one covers none) --
/// within `share` of the best at that level. Choosing by how often a move
/// is taken instead kept only moves too small to matter where the newest
/// maps contract hard: every one taken, none going anywhere (measured on
/// the inverting flame: 129 populations at the view worth 2.4).
fn schedule_from(pilot: &Run, radii: &[f64], share: f64, longer: bool) -> Schedule {
    let mut tops = Vec::new();
    let keeps = pilot
        .moves
        .iter()
        .map(|per_d| {
            let reach = |d: usize| if per_d[d].0 == 0 { 0.0 } else { per_d[d].2 / per_d[d].0 as f64 };
            let best = (0..per_d.len()).map(reach).fold(0.0f64, f64::max);
            let mut ok: Vec<usize> = (0..per_d.len()).filter(|d| best > 0.0 && reach(*d) >= share * best).collect();
            if ok.is_empty() {
                ok.push(0);
            }
            tops.push(*ok.last().unwrap_or(&0));
            // Longer heads too, a quarter of the draws: a sample whose
            // newest maps EXPAND has a head whose image is far larger than
            // the disc at the lengths that suit the rest, so no move of
            // those lengths is ever taken and it sits where it is.
            if longer {
                let top = *ok.last().unwrap_or(&0);
                let extra: Vec<usize> = [1usize, 2, 4, 8, 16].iter().map(|k| top + k).filter(|d| *d < per_d.len()).collect();
                if !extra.is_empty() {
                    let times = (3 * extra.len()).div_ceil(ok.len()).max(1);
                    ok = ok.iter().flat_map(|d| std::iter::repeat_n(*d, times)).chain(extra).collect();
                }
            }
            ok
        })
        .collect();
    Schedule { radii: radii.to_vec(), keeps, top: tops }
}

// ---- the planner -----------------------------------------------------------

/// Start points the kernel makes for a flame.
const STARTS: usize = 1 << 16;
/// Samples in a run's population.
const POPULATION: usize = 1 << 13;
/// Sweeps a level; and at the view past the first population, each one's
/// heads remembered.
const SWEEPS: usize = 4;
const STAY: usize = 12;
/// The pilot's sweeps a level: every head length is tried, so most moves
/// are wasted and it takes more of them.
const PILOT_SWEEPS: usize = 8;
/// Symbols a word; and where no head short of that pins a sample (a flame
/// whose maps barely contract: julian-disc).
const WORD: usize = 32;
const LONG_WORD: usize = 96;
/// The lengths tried between them, shortest first. A word's cost is its
/// length -- every sweep draws and replays the symbols a move does not
/// keep -- and a deep view needs a head a little past 32 (27 symbols at
/// 1e8 on maps that halve): straight to 96 was three times the work,
/// measured as 10 of a plan's 15 seconds spent drawing symbols.
const WORDS: [usize; 4] = [WORD, 48, 64, LONG_WORD];
/// The most words a plan is given.
const WORD_CAP: usize = 12_000;
// **What stops the search is the plan's work** (`cylinder::Work`, from
// the flame's completeness; docs/archive/projects/plan-controls.md), where it
// was four constants and a clock:
//
// - `unfound_done` (0.02% at Normal): the share of the view's light under
//   which, two symbols past the pilot's best head, the search stops. A
//   head is lengthened while its words miss under ten times that. The
//   light not found is not spread thin: it is whole words, each a sliver
//   of the picture, so the search goes on well past where the whole
//   view's brightness is right; plans on the way are what the wait is
//   drawn with.
// - `runs` (24): the pilot among them.
// - `unfound_most` (1%): past it a plan is no plan. Drawn, it is a picture
//   with that much of its light gone, and the estimate is of the words
//   found once, so past a few percent it says only that most are not
//   found. (A flame whose heads are many, each landing rarely: measured
//   on Square Tile, 91% to 100% unfound and the render 0.3% to 11% as
//   bright.)

/// **Whether flames whose maps draw are the ladder's.** Off. With a seed
/// for every step the ladder samples such a flame and its plan's render is
/// the plain render (measured, general-deep-zoom.md section 11); but a
/// word of symbols alone leaves the draws to chance, most of a plan's
/// forced samples miss the view, and for most such flames the plan is
/// worth less than the plain render and takes seconds to make. On in the
/// gate that measures it, until a step's draws are steered (step 3b).
pub(crate) static TAKES_DRAWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// **Whether the ladder takes `flame`** (general-deep-zoom.md, sections 9
/// and 11): no active variation keeps state between iterations, no final
/// or linked transforms, and -- while `TAKES_DRAWS` is off -- every map
/// deterministic given its symbol: each active variation draws nothing,
/// or draws only its arm (`bound::ARMED`, which a replay forces). Where a
/// variation may draw, a step of the ladder's words carries a seed
/// (`draws`) and the plan's words are replayed with draws of their own.
pub fn takes(flame: &Flame, registry: &VariationRegistry) -> bool {
    if flame.has_attachments() {
        return false;
    }
    if !TAKES_DRAWS.load(std::sync::atomic::Ordering::Relaxed) && draws(flame, registry) {
        return false;
    }
    flame.transforms.iter().filter(|t| t.weight > 0.0).all(|t| {
        t.variations.iter().filter(|(_, w)| **w != 0.0).all(|(name, _)| registry.get(name).is_some_and(|info| info.state_count == 0))
    })
}

/// Whether a proving planner's refusal is one the ladder can answer: the
/// flame has no bound, no invariant ball, or does not contract. What
/// refuses every planner (`Cylinders::plannable`) and what is about the
/// view (too many words, nothing there) stay as they are.
pub fn answers(why: &NoCylinders) -> bool {
    // ...and post-symmetry, which is the walk's refusal alone.
    matches!(why, NoCylinders::Unbounded { .. } | NoCylinders::NoInvariantBall | NoCylinders::NotContractive(_) | NoCylinders::PostSymmetry)
}

/// The kernel for `flame` with its start points uploaded: `STARTS`
/// scattered seeds, each through its own random 48-symbol word. `None`
/// where the kernel does not build, or half the points do not stay
/// finite.
///
/// Under xaos the words are the chain's, begun as the game begins an
/// orbit (after a transform drawn by weight: `prev_xform_idx`), and of 48
/// to 95 symbols by turns: a chain that cycles through groups of
/// transforms is in each group as often as an orbit plotted at every step
/// is, where words of one length would all stop at one beat of the cycle.
fn kernel(device: &wgpu::Device, queue: &wgpu::Queue, flame: &Flame, prior: &Prior, rng: &mut Lcg) -> Option<(PlanGpu, Starts)> {
    let seeds: Vec<[f64; 2]> = (0..STARTS).map(|_| [rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0]).collect();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = PlanGpu::new(device, queue, flame, &seeds);
    if let Some(err) = pollster::block_on(scope.pop()) {
        log::warn!("the ladder's kernel did not build for this flame: {err}");
        return None;
    }
    let turns = if prior.xaos { 48 } else { 1 };
    let mut words: Vec<u32> = Vec::with_capacity(STARTS * 72);
    let mut cuts = vec![0usize];
    for i in 0..STARTS {
        let at = words.len();
        words.resize(at + 48 + i % turns, 0);
        let prev = prior.xaos.then(|| prior.chain.draw(None, rng.unit()));
        prior.fill(prev, &mut words[at..], rng);
        cuts.push(words.len());
    }
    let idx: Vec<[u32; 1]> = (0..STARTS as u32).map(|i| [i]).collect();
    let ends = if prior.seeded {
        let mut drawn = vec![0u32; words.len()];
        prior.draws(&mut drawn, rng);
        let steps: Vec<u32> = words.iter().zip(&drawn).flat_map(|(w, d)| [*w, *d]).collect();
        let jobs: Vec<EvalJob> = idx.iter().enumerate().map(|(i, p)| EvalJob { word: &steps[2 * cuts[i]..2 * cuts[i + 1]], points: p }).collect();
        gpu.endpoints_drawn(&jobs)
    } else {
        let jobs: Vec<EvalJob> = idx.iter().enumerate().map(|(i, p)| EvalJob { word: &words[cuts[i]..cuts[i + 1]], points: p }).collect();
        gpu.endpoints(&jobs)
    };
    let good: Vec<([f64; 2], u32)> = ends
        .into_iter()
        .enumerate()
        .filter_map(|(i, p)| p.map(|p| ([p[0] as f64, p[1] as f64], sym_transform(words[cuts[i + 1] - 1]))))
        .filter(|(p, _)| p[0].abs() < 1e6 && p[1].abs() < 1e6)
        .collect();
    if good.len() < STARTS / 2 {
        return None;
    }
    // Which transforms forget their input: the same draws on two of the
    // scattered seeds, the same output, 16 draws over. (Where no map
    // draws, a transform that forgets is a constant; none is asked.)
    let mut forgets = vec![false; prior.arms.len()];
    if prior.seeded {
        for (t, arms) in prior.arms.iter().enumerate() {
            let Some(&sym) = arms.first() else { continue };
            let steps: Vec<[u32; 2]> = (0..16).map(|_| [sym, (rng.unit() * 4_294_967_296.0) as u32]).collect();
            let mut on = |point: u32| {
                let idx = [point];
                let jobs: Vec<EvalJob> = steps.iter().map(|s| EvalJob { word: &s[..], points: &idx[..] }).collect();
                gpu.endpoints_drawn(&jobs)
            };
            let (a, b) = (on(0), on(1));
            forgets[t] = a.iter().zip(&b).all(|(x, y)| match (x, y) {
                (Some(x), Some(y)) => (x[0] - y[0]).abs() <= 1e-6 * (1.0 + x[0].abs()) && (x[1] - y[1]).abs() <= 1e-6 * (1.0 + x[1].abs()),
                _ => false,
            });
        }
    }
    // The count the indices are drawn in, whatever was dropped.
    let starts = Starts { points: (0..STARTS).map(|i| good[i % good.len()].0).collect(), last: (0..STARTS).map(|i| good[i % good.len()].1).collect(), forgets };
    gpu.set_points(&starts.points);
    Some((gpu, starts))
}

/// **Whether a head short of the word pins a sample**: the pilot's
/// best-reaching head at the view, `top`, is within three quarters of the
/// word's `l` symbols. Where it is not, a move reaches as far whatever it
/// keeps, which is a flame whose words do not contract (one expanding
/// map: every head reaches alike, and `top` is the word's length but for
/// the noise in a few thousand moves -- a margin of four symbols let one
/// such plan through, 88 of 96).
fn pins(top: usize, l: usize) -> bool {
    top * 4 <= l * 3
}

/// What one run left at the view: its share of the measure, and its heads
/// with how many of its samples ended with each.
struct Found {
    share: f64,
    samples: u64,
    heads: HashMap<Vec<u32>, u32>,
}

/// One head length's reading of the runs.
struct Reading<'a> {
    d: usize,
    /// Each word of `d` symbols found, with the share of the measure the
    /// runs put through it (their mean).
    words: HashMap<&'a [u32], f64>,
    /// The share of the view's light whose word only one run found: what
    /// holding each run out says the others missed.
    unfound: f64,
}

fn read<'a>(founds: &'a [Found], prior: &Prior, d: usize) -> Reading<'a> {
    // Per word: the light through it, and which run saw it (or MANY).
    const MANY: usize = usize::MAX;
    let mut tally: HashMap<&[u32], (f64, usize)> = HashMap::new();
    let runs = founds.len() as f64;
    for (r, f) in founds.iter().enumerate() {
        for (h, count) in &f.heads {
            let light = f.share * prior.shows(h) * *count as f64 / f.samples.max(1) as f64 / runs;
            // A head cut at a step that forgets is shorter than the rest,
            // and whole at any length that holds it.
            let e = tally.entry(&h[h.len().saturating_sub(d)..]).or_insert((0.0, r));
            e.0 += light;
            if e.1 != r {
                e.1 = MANY;
            }
        }
    }
    let total: f64 = tally.values().map(|t| t.0).sum();
    let alone: f64 = tally.values().filter(|t| t.1 != MANY).map(|t| t.0).sum();
    Reading { d, unfound: if total > 0.0 { alone / total } else { 1.0 }, words: tally.into_iter().map(|(w, t)| (w, t.0)).collect() }
}

/// **The plan the runs so far make**: their heads cut to the longest
/// length whose words fit the cap and are estimated to miss under
/// `ok` of the view's light -- a longer head wastes fewer of its
/// samples, a shorter one is found sooner -- or, where no length passes,
/// the one that misses least. `top` is the pilot's best-reaching head at
/// the view, `head` the longest remembered. Returns the plan and its head
/// length; `None` from fewer than two runs, which cannot be held out.
fn assemble(founds: &[Found], prior: &Prior, view: View, top: usize, head: usize, min_len: usize, ok: f64) -> Option<(Cylinders, usize)> {
    if founds.len() < 2 {
        return None;
    }
    let longest = head.min(top + 6).max(1);
    let shortest = top.saturating_sub(2).max(min_len).clamp(1, longest);
    let mut chosen: Option<Reading> = None;
    for d in (shortest..=longest).rev() {
        let r = read(founds, prior, d);
        if r.words.is_empty() || r.words.len() > WORD_CAP {
            continue;
        }
        if r.unfound <= ok {
            chosen = Some(r);
            break;
        }
        if chosen.as_ref().is_none_or(|c| r.unfound < c.unfound) {
            chosen = Some(r);
        }
    }
    // Over the cap at every length: the shortest, cut to the cap's
    // brightest words is not a plan; the shortest as it is.
    let r = chosen.or_else(|| Some(read(founds, prior, shortest)).filter(|r| !r.words.is_empty()))?;
    let mut words: Vec<Cylinder> = r
        .words
        .iter()
        .map(|(w, light)| {
            let prob = prior.of_word(w);
            Cylinder {
                word: w.to_vec(),
                prob,
                centre: view.centre,
                radius: view.radius,
                seeds: Vec::new(),
                eff: if prob > 0.0 { (light / prob).clamp(0.0, 1.0) } else { 0.0 },
                draw: 1.0,
                cond: None,
            }
        })
        .filter(|c| c.prob > 0.0)
        .collect();
    // A map's order is not the same twice; a plan's is.
    words.sort_by(|a, b| a.word.cmp(&b.word));
    let mass: f64 = words.iter().map(|c| c.prob).sum();
    let light: f64 = words.iter().map(|c| c.prob * c.eff).sum();
    if !(mass > 0.0) {
        return None;
    }
    Some((
        Cylinders {
            words,
            mass,
            lost: 0.0,
            sampling_leak: 0.0,
            unfound: r.unfound.max(0.0),
            capped: false,
            efficiency: (light / mass).clamp(0.0, 1.0),
            depth: r.d,
            composable: false,
            view_centre: view.centre,
            refs: Vec::new(),
            offset_rows: Vec::new(),
            final_rows: Vec::new(),
            derived: false,
            heaviest: f64::INFINITY,
        },
        r.d,
    ))
}

/// **Plan `view` by sampling** (general-deep-zoom.md, section 9), for a
/// flame the proving planners refused with `refused`. A pilot run that
/// tries every head length and sets the schedule, then runs with it until
/// the plan's head is two past the pilot's best with under
/// `opts.work.unfound_done` of the view's light unfound, or
/// `opts.work.runs` -- never a time, so the same view draws the same plan
/// on any machine. Plans on the way are handed to `opts.deliver` as the
/// walk's are. A plan that stopped at its runs is marked
/// (`Cylinders::capped`); one still missing more than
/// `opts.work.unfound_most` is refused with what it missed
/// (`NoCylinders::SampledIncomplete`).
pub fn plan(
    gpu: &std::sync::Mutex<GpuPlanner>,
    flame: &Flame,
    registry: &VariationRegistry,
    view: View,
    opts: PlanOptions,
    refused: NoCylinders,
) -> Result<Cylinders, NoCylinders> {
    let nothing = |refused: NoCylinders| NoCylinders::SampledNothing { refused: Box::new(refused) };
    // The kernel's arithmetic is the planner's, absolute f32
    // (`backward::GPU_PLAN_RADIUS`).
    // Under post-symmetry the samples that reach the view lie about every
    // disc a copy of which is the view's.
    let copies = crate::scene::copies::Copies::of(flame);
    let reach = copies.map_or(view.centre[0].hypot(view.centre[1]), |c| c.reach(view.centre, view.radius)).max(1.0);
    // Past it the climb is in offsets (`Deep`), for a flame whose maps
    // have derived differences (`scene::carried`), down to where f64's own
    // references run out.
    let carried = crate::scene::carried::Carried::of(flame, registry);
    let past_f32 = view.radius < crate::scene::backward::GPU_PLAN_RADIUS * reach;
    if view.plotted || (past_f32 && (carried.is_none() || view.radius < DEEP_FLOOR * reach)) {
        return Err(NoCylinders::SampledTooDeep { refused: Box::new(refused) });
    }
    let prior = Prior::of(flame, registry);
    if prior.syms.is_empty() {
        return Err(refused);
    }
    let key = crate::scene::backward::Backward::flame_key(flame);
    // Held for the whole plan, as the walk holds it: one plan at a time.
    let mut planner = gpu.lock().unwrap_or_else(|e| e.into_inner());
    let Some((pg, starts)) = planner.for_ladder(flame, |device, queue| kernel(device, queue, flame, &prior, &mut Lcg(0x5EED_1ADD ^ key))) else {
        return Err(nothing(refused));
    };
    let m = starts.points.len();
    let deep = carried.as_ref().map(|c| Deep { flame, carried: c, points: &starts.points, below: deep_below() * reach });
    // The first disc: under what holds 99% of the start points (an
    // unbounded attractor's far tail is not a level worth a sweep).
    let mut far: Vec<f64> = starts.points.iter().map(|p| crate::scene::copies::nearest(copies.as_ref(), *p, view.centre)).collect();
    far.sort_by(f64::total_cmp);
    let extent = far[(m * 99) / 100];

    let t0 = web_time::Instant::now();
    let cancelled = || opts.cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed));
    // Only a cancel stops a run: the plan's limit is its runs
    // (`PlanOptions::work`), not a time, so the same view of the same
    // flame draws the same plan on a slow machine as on a fast one.
    let stop = || cancelled();
    let work = opts.work;
    // A head length is taken where its words miss under ten of what the
    // plan stops looking at (0.2% and 0.02%, as they were).
    let ok = 10.0 * work.unfound_done;
    // The same view of the same flame draws the same plan.
    let mut rng = Lcg(key ^ view.centre[0].to_bits().rotate_left(17) ^ view.centre[1].to_bits().rotate_left(41) ^ view.radius.to_bits());
    let mut cost = Cost::default();

    // The pilot, whose samples at the view count as found. Words of 32;
    // of 96 where no head short of 32 pins a sample.
    let mut l = WORD;
    let (pilot, sched) = loop {
        let every = Schedule::halving(view.radius, extent, l);
        let pilot = run_with(pg, &prior, &starts, view.centre, &every, Climb { n: POPULATION, l, sweeps: PILOT_SWEEPS, stay: 0, head: l, copies, deep }, &stop, &mut rng, &mut cost);
        if pilot.stopped {
            return Err(NoCylinders::TimedOut { nodes: 0 });
        }
        let sched = schedule_from(&pilot, &every.radii, 0.25, true);
        let top = sched.top.last().copied().unwrap_or(0);
        if (pilot.share > 0.0 && pins(top, l)) || l >= LONG_WORD {
            break (pilot, sched);
        }
        l = WORDS.iter().copied().find(|w| *w > l).unwrap_or(LONG_WORD);
    };
    let top = sched.top.last().copied().unwrap_or(0);
    // Nothing at the view; or no head short of the whole word moves a
    // sample there even at 96 symbols: the flame does not contract enough
    // for a word to pin a point, and a plan of whole words draws nothing
    // (measured on a single expanding linear map: one word of 96, 2% of
    // its samples landing, the picture wrong).
    if !(pilot.share > 0.0) || !pins(top, l) {
        return Err(nothing(refused));
    }
    let head = (top + 8).min(l);
    let cut = |r: Run| {
        let mut heads: HashMap<Vec<u32>, u32> = HashMap::new();
        let mut samples = 0u64;
        for (h, c) in r.found {
            samples += c as u64;
            *heads.entry(h[h.len() - head.min(h.len())..].to_vec()).or_insert(0) += c;
        }
        Found { share: r.share, samples, heads }
    };
    let mut founds = vec![cut(pilot)];
    let mut best: Option<(Cylinders, usize)> = None;
    let mut done = false;
    while founds.len() < work.runs.max(2) {
        let r = run_with(pg, &prior, &starts, view.centre, &sched, Climb { n: POPULATION, l, sweeps: SWEEPS, stay: STAY, head, copies, deep }, &stop, &mut rng, &mut cost);
        if r.stopped {
            break;
        }
        if r.share > 0.0 {
            founds.push(cut(r));
        }
        // Read at the doublings: a reading goes through every head found.
        let k = founds.len();
        if !(k.is_power_of_two() || k == 3 || k == 6 || k == 12 || k == 20 || k >= work.runs) {
            continue;
        }
        let Some((plan, d)) = assemble(&founds, &prior, view, top, head, opts.min_len, ok) else { continue };
        done = d >= (top + 2).min(head) && plan.unfound <= work.unfound_done;
        if !done && plan.unfound <= work.unfound_most && t0.elapsed() >= opts.deliver_after {
            if let Some(deliver) = opts.deliver {
                deliver(plan.clone());
            }
        }
        best = Some((plan, d));
        if done {
            break;
        }
    }
    let spent = format!(
        "ladder plan {:.0} ms: {} runs of {POPULATION}, words of {l}, {} levels, {:.2e} maps in {} batches ({:.2} s); past f32 {} batches ({:.2} s), {} references ({:.2} s), of {} moves {:.2}% not made and {:.2}% out of their piece",
        t0.elapsed().as_secs_f64() * 1e3,
        founds.len(),
        sched.radii.len(),
        cost.maps as f64,
        cost.batches,
        cost.eval,
        cost.deep_batches,
        cost.deep_eval,
        cost.refs,
        cost.deep_refs,
        cost.deep_moves,
        100.0 * cost.unmade as f64 / cost.deep_moves.max(1) as f64,
        100.0 * cost.far as f64 / cost.deep_moves.max(1) as f64
    );
    log::debug!("{spent}");
    // Tests: where a plan's time went.
    #[cfg(test)]
    if std::env::var_os("LADDER_COST").is_some() {
        println!("    {spent}");
    }
    if cancelled() {
        return Err(NoCylinders::TimedOut { nodes: 0 });
    }
    // Whatever the last reading missed of the runs since.
    let last = assemble(&founds, &prior, view, top, head, opts.min_len, ok).or(best);
    match last {
        // Its runs made, and still missing more than it may: refused,
        // with what it missed.
        Some((plan, _)) if plan.unfound > work.unfound_most => {
            log::debug!("the ladder's plan is estimated to miss {:.1}% of the view's light: no plan", plan.unfound * 100.0);
            Err(NoCylinders::SampledIncomplete { unfound: plan.unfound, runs: founds.len(), refused: Box::new(refused) })
        }
        // A plan that stopped at its runs short of what it was looking
        // for says so (`Cylinders::capped`), beside what it misses.
        Some((mut plan, _)) => {
            plan.capped = !done;
            Ok(plan)
        }
        None => Err(nothing(refused)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::transforms::Transform;
    use crate::variations::global_registry;

    /// How many of a word's newest symbols the experiments remember.
    const HEAD: usize = 28;

    /// A run as the experiments make one: `HEAD` remembered, never stopped.
    #[allow(clippy::too_many_arguments)]
    fn run(gpu: &mut PlanGpu, prior: &Prior, m: usize, centre: [f64; 2], sched: &Schedule, n: usize, l: usize, sweeps: usize, stay: usize, rng: &mut Lcg, cost: &mut Cost) -> Run {
        run_with(gpu, prior, &Starts { points: Vec::new(), last: vec![0; m], forgets: Vec::new() }, centre, sched, Climb { n, l, sweeps, stay, head: HEAD, copies: None, deep: None }, &|| false, rng, cost)
    }

    /// Apply word `i` of `words` (each its own length, oldest symbol first)
    /// to start point `start[i]`.
    fn eval_ragged(gpu: &mut PlanGpu, words: &[Vec<u32>], start: &[u32], cost: &mut Cost) -> Vec<Option<[f32; 2]>> {
        let idx: Vec<[u32; 1]> = start.iter().map(|s| [*s]).collect();
        let jobs: Vec<EvalJob> = words.iter().zip(&idx).map(|(w, i)| EvalJob { word: w, points: i }).collect();
        cost.maps += words.iter().map(|w| w.len() as u64).sum::<u64>();
        cost.batches += 1;
        gpu.endpoints(&jobs)
    }

    /// **Start points: a sample of the measure made by the kernel itself.**
    /// `m` scattered seeds, each through its own random 48-symbol word.
    /// Returns the points that came out finite (bad values dropped).
    fn start_points(device: &wgpu::Device, queue: &wgpu::Queue, flame: &Flame, prior: &Prior, m: usize, rng: &mut Lcg) -> Vec<[f64; 2]> {
        let seeds: Vec<[f64; 2]> = (0..m).map(|_| [rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0]).collect();
        let mut gpu = PlanGpu::new(device, queue, flame, &seeds);
        let l = 48;
        let words: Vec<u32> = (0..m * l).map(|_| prior.draw(None, rng)).collect();
        let start: Vec<u32> = (0..m as u32).collect();
        let mut cost = Cost::default();
        eval(&mut gpu, &words, None, l, &start, &mut cost)
            .into_iter()
            .flatten()
            .map(|p| [p[0] as f64, p[1] as f64])
            .filter(|p| p[0].abs() < 1e6 && p[1].abs() < 1e6)
            .collect()
    }

    fn device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .expect("adapter");
        let al = adapter.limits();
        let mut limits = wgpu::Limits::default();
        limits.max_storage_buffers_per_shader_stage = al.max_storage_buffers_per_shader_stage;
        limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
        limits.max_buffer_size = al.max_buffer_size;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("ladder test"),
            required_features: wgpu::Features::CLEAR_TEXTURE,
            required_limits: limits,
            ..Default::default()
        }))
        .expect("device")
    }

    /// The view's square in `g` by `g` blocks; `None` outside it.
    fn block(p: [f32; 2], centre: [f64; 2], radius: f64, g: usize) -> Option<usize> {
        let u = (p[0] as f64 - centre[0] + radius) / (2.0 * radius);
        let v = (p[1] as f64 - centre[1] + radius) / (2.0 * radius);
        (u >= 0.0 && u < 1.0 && v >= 0.0 && v < 1.0).then(|| (v * g as f64) as usize * g + (u * g as f64) as usize)
    }

    /// A mean and its standard error over replicates.
    fn mean_se(v: &[f64]) -> (f64, f64) {
        let n = v.len() as f64;
        let m = v.iter().sum::<f64>() / n;
        let var = v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - 1.0).max(1.0);
        (m, (var / n).sqrt())
    }

    /// **The truth by the plan**, where a planner takes the flame: `draws`
    /// words by their probability, each behind a random older word so every
    /// sample is `l` symbols long (the ladder's prior), applied to start
    /// points. In `reps` replicates: per replicate the view's share and each
    /// block's. Also each plan word's share of the view.
    #[allow(clippy::too_many_arguments)]
    fn plan_truth(gpu: &mut PlanGpu, plan: &Cylinders, prior: &Prior, m: usize, centre: [f64; 2], radius: f64, l: usize, draws: usize, reps: usize, g: usize, rng: &mut Lcg, cost: &mut Cost) -> (Vec<f64>, Vec<Vec<f64>>, Vec<f64>, Vec<Vec<u32>>) {
        let mut acc = 0.0;
        let cdf: Vec<f64> = plan
            .words
            .iter()
            .map(|c| {
                acc += c.prob / plan.mass;
                acc
            })
            .collect();
        let (mut shares, mut blocks) = (Vec::new(), Vec::new());
        let mut by_word = vec![0u64; plan.words.len()];
        // The newest `HEAD` symbols of the samples that landed.
        let mut landed: Vec<Vec<u32>> = Vec::new();
        for _ in 0..reps {
            let picks: Vec<usize> = (0..draws)
                .map(|_| {
                    let u = rng.unit();
                    cdf.partition_point(|c| *c <= u).min(plan.words.len() - 1)
                })
                .collect();
            let words: Vec<Vec<u32>> = picks
                .iter()
                .map(|&a| {
                    let head = &plan.words[a].word;
                    let mut w: Vec<u32> = (0..l.saturating_sub(head.len())).map(|_| prior.draw(None, rng)).collect();
                    w.extend_from_slice(head);
                    w
                })
                .collect();
            let start: Vec<u32> = (0..draws).map(|_| rng.below(m) as u32).collect();
            let pts = eval_ragged(gpu, &words, &start, cost);
            let mut b = vec![0.0; g * g];
            let mut hits = 0u64;
            for (i, p) in pts.iter().enumerate() {
                if inside(p, centre, radius) {
                    hits += 1;
                    by_word[picks[i]] += 1;
                    if landed.len() < 400_000 && words[i].len() >= HEAD {
                        landed.push(words[i][words[i].len() - HEAD..].to_vec());
                    }
                    if let Some(k) = p.and_then(|p| block(p, centre, radius, g)) {
                        b[k] += plan.mass / draws as f64;
                    }
                }
            }
            shares.push(plan.mass * hits as f64 / draws as f64);
            blocks.push(b);
        }
        let total: u64 = by_word.iter().sum();
        (shares, blocks, by_word.iter().map(|h| *h as f64 / total.max(1) as f64).collect(), landed)
    }

    /// **The truth by brute force**: `draws` samples of the prior a
    /// replicate, and what lands.
    #[allow(clippy::too_many_arguments)]
    fn brute_truth(gpu: &mut PlanGpu, prior: &Prior, m: usize, centre: [f64; 2], radius: f64, l: usize, draws: usize, reps: usize, g: usize, rng: &mut Lcg, cost: &mut Cost) -> (Vec<f64>, Vec<Vec<f64>>, Vec<Vec<u32>>) {
        let (mut shares, mut blocks) = (Vec::new(), Vec::new());
        // The newest `HEAD` symbols of the samples that landed.
        let mut landed: Vec<Vec<u32>> = Vec::new();
        const CHUNK: usize = 1 << 18;
        for _ in 0..reps {
            let mut b = vec![0.0; g * g];
            let mut hits = 0u64;
            let mut left = draws;
            while left > 0 {
                let c = left.min(CHUNK);
                left -= c;
                let words: Vec<u32> = (0..c * l).map(|_| prior.draw(None, rng)).collect();
                let start: Vec<u32> = (0..c).map(|_| rng.below(m) as u32).collect();
                for (i, p) in eval(gpu, &words, None, l, &start, cost).iter().enumerate() {
                    if inside(p, centre, radius) {
                        hits += 1;
                        if landed.len() < 400_000 {
                            landed.push(words[(i + 1) * l - HEAD.min(l)..(i + 1) * l].to_vec());
                        }
                        if let Some(k) = p.and_then(|p| block(p, centre, radius, g)) {
                            b[k] += 1.0 / draws as f64;
                        }
                    }
                }
            }
            shares.push(hits as f64 / draws as f64);
            blocks.push(b);
        }
        (shares, blocks, landed)
    }

    /// The ladder's replicates: per run the view's share and each block's
    /// (the run's share over `n`, a survivor).
    fn ladder_blocks(pts: &[[f32; 2]], share: f64, centre: [f64; 2], radius: f64, g: usize, n: usize) -> Vec<f64> {
        let mut b = vec![0.0; g * g];
        for p in pts {
            if let Some(k) = block(*p, centre, radius, g) {
                b[k] += share / n as f64;
            }
        }
        b
    }

    /// **How noisy a block is from run to run, against independent samples.**
    /// For the blocks holding at least a five-hundredth of the view's light: the
    /// spread over runs of the block's share of ITS RUN's light (so the run's
    /// own share of the measure is out of it), over what `samples`
    /// independent samples would give. The median block. 1 is independent.
    fn block_noise(runs: &[Vec<f64>], samples: usize) -> f64 {
        let cells = runs[0].len();
        let totals: Vec<f64> = runs.iter().map(|r| r.iter().sum::<f64>()).collect();
        let mut ratios = Vec::new();
        for k in 0..cells {
            let f: Vec<f64> = runs.iter().zip(&totals).map(|(r, t)| r[k] / t.max(1e-300)).collect();
            let (mean, se) = mean_se(&f);
            if mean < 0.002 {
                continue;
            }
            let sd = se * (runs.len() as f64).sqrt();
            ratios.push(sd / (mean * (1.0 - mean) / samples as f64).sqrt());
        }
        ratios.sort_by(f64::total_cmp);
        ratios.get(ratios.len() / 2).copied().unwrap_or(f64::NAN)
    }

    /// Two sets of block replicates compared: for the blocks either lights,
    /// the difference of the means in standard errors. Returns (blocks
    /// compared, mean z, rms z, worst |z|, share over 3).
    fn compare(a: &[Vec<f64>], b: &[Vec<f64>]) -> (usize, f64, f64, f64, f64) {
        let cells = a[0].len();
        let mut zs = Vec::new();
        for k in 0..cells {
            let (ma, sa) = mean_se(&a.iter().map(|r| r[k]).collect::<Vec<_>>());
            let (mb, sb) = mean_se(&b.iter().map(|r| r[k]).collect::<Vec<_>>());
            let se = (sa * sa + sb * sb).sqrt();
            // A block both light well enough for a standard error to mean it.
            let lit = |r: &[Vec<f64>]| r.iter().filter(|x| x[k] > 0.0).count() * 2 >= r.len();
            if se > 0.0 && lit(a) && lit(b) {
                zs.push((ma - mb) / se);
            }
        }
        let n = zs.len().max(1) as f64;
        let mean = zs.iter().sum::<f64>() / n;
        let rms = (zs.iter().map(|z| z * z).sum::<f64>() / n).sqrt();
        let worst = zs.iter().fold(0.0f64, |m, z| m.max(z.abs()));
        let over = zs.iter().filter(|z| z.abs() > 3.0).count() as f64 / n;
        (zs.len(), mean, rms, worst, over)
    }

    fn affine(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, w: f32) -> Transform {
        let mut t = Transform::default();
        (t.a, t.b, t.c, t.d, t.e, t.f, t.weight) = (a, b, c, d, e, f, w);
        t.variations.clear();
        t.variation_order.clear();
        t.set_variation("linear", 1.0);
        t
    }

    /// The transform with its one variation replaced by a blend.
    fn blend(mut t: Transform, parts: &[(&str, f32)]) -> Transform {
        t.variations.clear();
        t.variation_order.clear();
        for (name, w) in parts {
            t.set_variation(name, *w);
        }
        t
    }

    fn flame_of(ts: Vec<Transform>) -> Flame {
        let mut f = Flame::default();
        f.transforms = ts;
        f
    }

    fn gasket() -> Flame {
        flame_of(vec![affine(0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 1.0), affine(0.5, 0.0, 0.0, 0.5, 0.5, 0.0, 1.0), affine(0.5, 0.0, 0.0, 0.5, 0.25, 0.5, 1.0)])
    }

    /// A gasket of unequal weights and a turn: no symmetry for an error to
    /// hide in.
    fn skew() -> Flame {
        flame_of(vec![affine(0.5, -0.1, 0.1, 0.5, 0.0, 0.0, 2.0), affine(0.45, 0.0, 0.0, 0.55, 0.5, 0.0, 1.0), affine(0.4, 0.2, -0.2, 0.4, 0.25, 0.5, 0.5)])
    }

    /// Deterministic nonlinear maps nobody wrote an inverse for.
    fn nonlinear() -> Flame {
        flame_of(vec![
            blend(affine(0.5, -0.1, 0.1, 0.5, 0.0, 0.0, 2.0), &[("linear", 0.6), ("sinusoidal", 0.4)]),
            blend(affine(0.45, 0.0, 0.0, 0.55, 0.5, 0.0, 1.0), &[("linear", 0.5), ("swirl", 0.3)]),
            blend(affine(0.4, 0.2, -0.2, 0.4, 0.25, 0.5, 0.5), &[("linear", 0.7), ("horseshoe", 0.2)]),
        ])
    }

    /// What a comparison prints and returns: the share's z and the blocks'.
    struct Verdict {
        share_z: f64,
        rms: f64,
        over: f64,
    }

    /// One measurement's settings.
    #[derive(Clone, Copy)]
    struct Setup {
        zoom: f64,
        /// Which start point the view is about, as a share of the list.
        at: f64,
        n: usize,
        runs: usize,
        /// Sweeps at the view past the first population.
        stay: usize,
        /// Brute-force draws a replicate, where no planner takes the flame.
        brute: Option<usize>,
        /// Longer heads beside the best-reaching ones (`schedule_from`).
        longer: bool,
        /// Symbols a word.
        l: usize,
    }

    const G: usize = 16;
    const M: usize = 1 << 16;

    /// **One flame at one view**: a pilot for the schedule, `runs` ladders,
    /// and the truth (the plan's where a planner takes the flame, brute
    /// force where draws are given). Prints the table rows.
    fn measure(device: &wgpu::Device, queue: &wgpu::Queue, name: &str, flame: &Flame, set: Setup) -> Option<Verdict> {
        let Setup { zoom, at, n, runs, stay, brute, l, .. } = set;
        let mut rng = Lcg(0x1ADD_E400 ^ (zoom as u64) ^ ((name.len() as u64) << 32) ^ ((at * 1e6) as u64) << 12);
        let prior = Prior::of(flame, &global_registry());
        let starts = start_points(device, queue, flame, &prior, M, &mut rng);
        let m = starts.len();
        if m < M / 2 {
            println!("{name}: only {m} of {M} start points came out finite");
            return None;
        }
        // The view: a disc about a point of the attractor, of the radius a
        // square frame at this zoom has (`View::of`).
        let centre = starts[((m as f64 * at) as usize).min(m - 1)];
        let view = View::of(zoom, centre, 512, 512);
        let radius = view.radius;
        let mut far: Vec<f64> = starts.iter().map(|p| ((p[0] - centre[0]).powi(2) + (p[1] - centre[1]).powi(2)).sqrt()).collect();
        far.sort_by(f64::total_cmp);
        // The first disc: under what holds 99% of the start points (an
        // unbounded attractor's far tail is not a level worth a sweep).
        let extent = far[(m * 99) / 100];
        let mut gpu = PlanGpu::new(device, queue, flame, &starts);
        let mut cost = Cost::default();

        // The pilot: every head length tried at every level.
        let pilot_sched = Schedule::halving(radius, extent, l);
        let pilot = run(&mut gpu, &prior, m, centre, &pilot_sched, n, l, 12, 0, &mut rng, &mut cost);
        let sched = schedule_from(&pilot, &pilot_sched.radii, 0.25, set.longer);
        let levels = sched.radii.len();
        println!("\n{name} at {zoom:.0e}: view radius {radius:.3e} about ({:.4}, {:.4}), {levels} levels", centre[0], centre[1]);
        println!("  pilot shares {:?}", pilot.shares.iter().map(|s| (s * 100.0).round() / 100.0).collect::<Vec<_>>());
        println!("  heads kept by level {:?}", sched.keeps.iter().map(|k| (k[0], k.iter().copied().max().unwrap_or(0))).collect::<Vec<_>>());
        if pilot.share == 0.0 {
            println!("  the pilot lost every sample: no schedule");
            return None;
        }

        // The runs.
        let mut ladder_cost = Cost::default();
        let t0 = std::time::Instant::now();
        let rs: Vec<Run> = (0..runs).map(|_| run(&mut gpu, &prior, m, centre, &sched, n, l, SWEEPS, stay, &mut rng, &mut ladder_cost)).collect();
        let ladder_time = t0.elapsed().as_secs_f64();
        let shares: Vec<f64> = rs.iter().map(|r| r.share).collect();
        let first: Vec<Vec<f64>> = rs.iter().map(|r| ladder_blocks(&r.pts, r.share, centre, radius, G, n)).collect();
        let blocks: Vec<Vec<f64>> = rs.iter().map(|r| ladder_blocks(&r.stayed, r.share, centre, radius, G, n * r.populations.max(1))).collect();
        let (share, share_se) = mean_se(&shares);
        let spread = share_se * (runs as f64).sqrt() / share.max(1e-300);
        let distinct = rs.iter().map(|r| r.distinct.last().copied().unwrap_or(0) as f64).sum::<f64>() / runs as f64;
        let taken: (u64, u64) = rs.iter().flat_map(|r| r.moves.iter().flatten()).fold((0, 0), |a, m| (a.0 + m.0, a.1 + m.1));
        let at_view: (u64, u64) = rs.iter().flat_map(|r| r.moves.last().into_iter().flatten()).fold((0, 0), |a, m| (a.0 + m.0, a.1 + m.1));
        let lost = rs.iter().filter(|r| r.share == 0.0).count();
        println!(
            "  ladder: share {share:.4e} +- {share_se:.1e} ({runs} runs of {n}, {lost} lost everything); one run's spread {:.0}%; moves taken {:.0}% ({:.0}% at the view); distinct points at the view {distinct:.0} of {n}",
            spread * 100.0,
            taken.1 as f64 / taken.0.max(1) as f64 * 100.0,
            at_view.1 as f64 / at_view.0.max(1) as f64 * 100.0
        );
        let maps_run = ladder_cost.maps as f64 / runs as f64;
        let climb = maps_run - (stay * n * l) as f64;
        let (noise1, noise_all) = (block_noise(&first, n), block_noise(&blocks, n * (stay + 1)));
        // Samples worth: the populations' samples over the square of how much
        // noisier a block is than independent samples would leave it.
        let worth = (n * (stay + 1)) as f64 / (noise_all * noise_all);
        println!(
            "  cost: {maps_run:.2e} maps a run ({climb:.2e} the climb, {:.2}s); a block's noise over independent samples': {noise1:.2} for the first population, {noise_all:.2} for all {}; so {:.0} maps a sample's worth",
            ladder_time / runs as f64,
            stay + 1,
            maps_run / worth
        );
        // Staying at the view: what the first 1, 9, 33, ... populations are
        // worth in first populations. Growing with the stay, a sweep there
        // keeps making samples; levelling off, what a run froze on its way
        // down (its heads) is all it will ever draw.
        if stay >= 32 {
            let frozen = rs.iter().map(|r| r.frozen).sum::<f64>() / runs as f64;
            println!("  samples the stay never moved: {:.1}%", frozen * 100.0);
            let curve: Vec<String> = [1usize, 3, 9, 33, 129, 513]
                .into_iter()
                .filter(|p| *p <= stay + 1)
                .map(|pops| {
                    let b: Vec<Vec<f64>> = rs.iter().map(|r| ladder_blocks(&r.stayed[..(pops * n).min(r.stayed.len())], r.share, centre, radius, G, n * pops)).collect();
                    let noise = block_noise(&b, n * pops);
                    format!("{pops}: {:.1}", pops as f64 / (noise * noise) * noise1 * noise1)
                })
                .collect();
            println!("  staying, populations and what they are worth in first populations: {}", curve.join(", "));
        }

        // The truth.
        let reg = global_registry();
        let plan = Cylinders::plan(flame, &reg, View { centre, radius, plotted: false });
        drop(reg);
        let mut truth_cost = Cost::default();
        let landed: Vec<Vec<u32>>;
        let (t_shares, t_blocks, what) = match (&plan, brute) {
            (Ok(plan), _) => {
                let (s, b, by_word, hit_heads) = plan_truth(&mut gpu, plan, &prior, m, centre, radius, l, n.max(1 << 14), runs, G, &mut rng, &mut truth_cost);
                // The share of the view's light whose plan word some survivor
                // of a run carries as its newest symbols.
                let covered: Vec<f64> = rs
                    .iter()
                    .map(|r| {
                        plan.words
                            .iter()
                            .zip(&by_word)
                            .filter(|(c, _)| r.words.chunks_exact(l).any(|w| c.word.len() <= l && w[l - c.word.len()..] == c.word[..]))
                            .map(|(_, share)| *share)
                            .sum::<f64>()
                    })
                    .collect();
                let (cov, _) = mean_se(&covered);
                let live = by_word.iter().filter(|s| **s > 0.0).count();
                println!(
                    "  plan: {} words ({live} landing), depth {}, mass {:.3e}, efficiency {:.2}; one run's heads carry {:.1}% of the view's light (least {:.1}%)",
                    plan.words.len(),
                    plan.depth,
                    plan.mass,
                    plan.efficiency,
                    cov * 100.0,
                    covered.iter().copied().fold(1.0f64, f64::min) * 100.0
                );
                landed = hit_heads;
                // **Is the plan complete?** Every sample of the ladder is in the
                // view, so if the plan's words are every word that reaches it,
                // each sample's word ends with one of them. The share of the
                // ladder's light whose word ends with none is light the plan
                // does not draw: no statistics in it.
                let words: std::collections::HashSet<&[u32]> = plan.words.iter().map(|c| &c.word[..]).collect();
                let mut lens: Vec<usize> = plan.words.iter().map(|c| c.word.len()).filter(|k| *k <= l).collect();
                lens.sort_unstable();
                lens.dedup();
                let (mut all, mut unreached) = (0.0, 0.0);
                let mut example: Option<(Vec<u32>, [f32; 2])> = None;
                for r in &rs {
                    for (w, p) in r.words.chunks_exact(l).zip(&r.pts) {
                        all += r.share;
                        if !lens.iter().any(|k| words.contains(&w[l - k..])) {
                            unreached += r.share;
                            example.get_or_insert((w[l.saturating_sub(12)..].to_vec(), *p));
                        }
                    }
                }
                println!("  the ladder's light whose word ends with no word of the plan: {:.2}%", unreached / all.max(1e-300) * 100.0);
                if let Some((w, p)) = example {
                    println!("    one such sample: at ({:.6}, {:.6}), {:.2} view radii from the centre, its newest symbols {:?}", p[0], p[1], ((p[0] as f64 - centre[0]).powi(2) + (p[1] as f64 - centre[1]).powi(2)).sqrt() / radius, w);
                }
                (s, b, "plan")
            }
            (Err(e), Some(draws)) => {
                println!("  no plan: {e:?}");
                let (s, b, hit_heads) = brute_truth(&mut gpu, &prior, m, centre, radius, l, draws, runs.min(8), G, &mut rng, &mut truth_cost);
                landed = hit_heads;
                (s, b, "brute force")
            }
            (Err(e), None) => {
                println!("  no plan: {e:?}; and no brute force asked");
                return None;
            }
        };
        let (truth, truth_se) = mean_se(&t_shares);
        let share_z = (share - truth) / (share_se * share_se + truth_se * truth_se).sqrt().max(1e-300);
        let (cells, mean_z, rms, worst, over) = compare(&blocks, &t_blocks);
        println!("  {what}: share {truth:.4e} +- {truth_se:.1e}; the ladder is {share_z:+.2} standard errors off");
        println!("  blocks ({cells} compared): mean z {mean_z:+.2}, rms {rms:.2}, worst {worst:.1}, over 3: {:.1}%", over * 100.0);
        println!(
            "  a sample in the view costs: the chaos game {:.1e} maps; the ladder {:.0}{}",
            1.0 / truth.max(1e-300),
            maps_run / worth,
            plan.as_ref().map_or(String::new(), |p| format!("; the plan {:.0} (its depth over its efficiency)", p.depth as f64 / p.efficiency.max(1e-9)))
        );
        // **The heads as a plan.** Every word's probability is known exactly
        // (its symbols' chances multiplied), so words FOUND by the ladder can
        // be drawn as a plan's are, with no noise in how the light is split
        // among them. What such a plan lacks is a proof that it is complete:
        // so, of the samples the truth landed in the view, the share whose
        // newest `d` symbols are a head some run found, by how many runs'
        // heads are pooled; and the plan's efficiency, the view's share over
        // the found words' probability.
        if !landed.is_empty() {
            let dv = sched.top[levels - 1];
            println!("  the heads as a plan (the view's best-reaching head is {dv} symbols):");
            for d in [dv.saturating_sub(2), dv, dv + 2, dv + 4].into_iter().filter(|d| *d >= 1 && *d <= HEAD.min(l)) {
                let mut row = Vec::new();
                for pooled in [1usize, 4, 12, 24, 48, 96].into_iter().filter(|r| *r <= runs) {
                    let heads: std::collections::HashSet<&[u32]> = rs[..pooled].iter().flat_map(|r| r.found.keys().map(|h| &h[h.len() - d..])).collect();
                    let carried = landed.iter().filter(|w| heads.contains(&w[w.len() - d..])).count() as f64 / landed.len() as f64;
                    let mass: f64 = heads.iter().map(|h| prior.of_word(h)).sum();
                    row.push(format!("{pooled} runs: {} words, {:.2}% of the light, efficiency {:.2}", heads.len(), carried * 100.0, carried * truth / mass.max(1e-300)));
                }
                println!("    heads of {d}: {}", row.join("; "));
            }
        }
        Some(Verdict { share_z, rms, over })
    }

    /// A map that expands near its pole among maps that contract: a
    /// spherical inversion beside two affine maps.
    fn inverting() -> Flame {
        flame_of(vec![
            affine(0.5, -0.1, 0.1, 0.5, 0.3, 0.0, 2.0),
            blend(affine(0.8, 0.0, 0.0, 0.8, 0.6, 0.2, 1.0), &[("spherical", 1.0)]),
            affine(0.4, 0.2, -0.2, 0.4, -0.25, 0.5, 1.0),
        ])
    }

    /// Nothing contracts on average: a sine of a stretched plane, twice.
    fn stretching() -> Flame {
        flame_of(vec![
            blend(affine(2.6, 0.7, -0.7, 2.6, 0.3, 0.1, 1.0), &[("sinusoidal", 1.0)]),
            blend(affine(-1.9, 1.4, 1.4, 1.9, -0.2, 0.4, 1.0), &[("sinusoidal", 1.0)]),
        ])
    }

    /// Maps that overlap: many words reach any view.
    fn overlapping() -> Flame {
        flame_of(vec![affine(0.6, -0.3, 0.3, 0.6, 0.0, 0.0, 1.0), affine(0.6, 0.3, -0.3, 0.6, 0.5, 0.0, 1.0), affine(0.5, 0.0, 0.0, 0.5, 0.25, 0.5, 1.0)])
    }

    /// **E1: is it the measure, where the measure is known?**
    /// (general-deep-zoom.md, section 6.) Flames the forward planner takes,
    /// so the plan is the truth: the ladder's share of the view and its
    /// picture by blocks, against the plan's forced samples through the same
    /// kernel and the same start points.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints"]
    fn e1_the_ladder_is_the_measure_where_a_plan_knows_it() {
        let (device, queue) = device();
        let mut failures = Vec::new();
        for (name, flame) in [("gasket", gasket()), ("skew", skew())] {
            for (zoom, at) in [(1e2, 0.33), (1e3, 0.33), (1e4, 0.33), (1e4, 0.71), (1e5, 0.52)] {
                match measure(&device, &queue, name, &flame, Setup { zoom, at, n: 1 << 14, runs: 24, stay: 8, brute: None, longer: false, l: 32 }) {
                    Some(v) => {
                        if v.share_z.abs() > 3.5 || v.rms > 1.5 || v.over > 0.05 {
                            failures.push(format!("{name} at {zoom:.0e}: share {:+.2} se, blocks rms {:.2}, {:.1}% over 3", v.share_z, v.rms, v.over * 100.0));
                        }
                    }
                    None => failures.push(format!("{name} at {zoom:.0e}: not measured")),
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// **E2: flames no planner takes.** Deterministic nonlinear maps with no
    /// inverse written; a map that expands near its pole; and maps that do
    /// not contract on average, where the moves have nothing small to be.
    /// The truth by brute force.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints"]
    fn e2_the_ladder_draws_flames_no_planner_takes() {
        let (device, queue) = device();
        for (name, flame) in [("nonlinear", nonlinear()), ("inverting", inverting()), ("stretching", stretching())] {
            for (zoom, at, draws) in [(1e2, 0.33, 1 << 20), (1e3, 0.71, 1 << 22), (1e4, 0.52, 1 << 24), (1e4, 0.87, 1 << 24)] {
                measure(&device, &queue, name, &flame, Setup { zoom, at, n: 1 << 14, runs: 24, stay: 8, brute: Some(draws), longer: false, l: 32 });
            }
        }
    }

    /// **E3: does staying at the view keep making samples?** A long stay,
    /// and what its populations are worth as it lengthens.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints"]
    fn e3_what_staying_at_the_view_is_worth() {
        let (device, queue) = device();
        for (name, flame, zoom, at, brute, longer) in [
            ("gasket", gasket(), 1e4, 0.33, None, false),
            ("gasket", gasket(), 1e4, 0.33, None, true),
            ("skew", skew(), 1e5, 0.52, None, false),
            ("nonlinear", nonlinear(), 1e4, 0.52, Some(1 << 22), false),
            ("inverting", inverting(), 1e4, 0.87, None, false),
            ("inverting", inverting(), 1e4, 0.87, None, true),
            ("overlapping", overlapping(), 1e3, 0.52, None, false),
        ] {
            measure(&device, &queue, name, &flame, Setup { zoom, at, n: 1 << 12, runs: 24, stay: 128, brute, longer, l: 32 });
        }
    }

    /// **E4: the pieces a run misses.** Maps that overlap, so that many words
    /// reach a view: how much of the view's light one run's heads carry, by
    /// the size of its population, and whether the picture is still the
    /// plan's.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints"]
    fn e4_the_pieces_a_run_misses() {
        let (device, queue) = device();
        for (zoom, at) in [(1e2, 0.33), (1e3, 0.52), (1e4, 0.71), (1e5, 0.87)] {
            for n in [1 << 10, 1 << 12, 1 << 14] {
                measure(&device, &queue, "overlapping", &overlapping(), Setup { zoom, at, n, runs: 24, stay: 8, brute: None, longer: false, l: 32 });
            }
        }
        // The one view that read 2.55 standard errors low at 4,096, with
        // four times the runs: chance, or a bias.
        measure(&device, &queue, "overlapping", &overlapping(), Setup { zoom: 1e5, at: 0.87, n: 1 << 12, runs: 96, stay: 8, brute: None, longer: false, l: 32 });
    }

    /// A flame of `output/flame-zoom`, in 2D.
    fn corpus(name: &str) -> Option<Flame> {
        let text = ["fae", "fflame"].iter().find_map(|ext| std::fs::read_to_string(format!("output/flame-zoom/{name}.{ext}")).ok())?;
        let cfg: crate::config::FractalConfig = serde_json::from_str(&text).ok()?;
        Some(cfg.flame)
    }

    /// **E5: armed flames, against the inverse walk's plan.** The flames the
    /// walk was built for -- `julian` and `juliascope`, whose draws pick
    /// among several images and whose dominant maps expand -- with each arm
    /// a symbol of the prior, as the replay forces it. The truth is the
    /// walk's plan.
    #[test]
    #[ignore = "needs a GPU; reads output/flame-zoom; an experiment that prints"]
    fn e5_the_ladder_on_armed_flames() {
        let (device, queue) = device();
        for (name, l) in [("grand-julian", 32), ("random1", 32), ("juliascope-arms", 32), ("julian-disc", 96)] {
            let Some(flame) = corpus(name) else {
                println!("no {name} in output/flame-zoom");
                continue;
            };
            for (zoom, at) in [(1e3, 0.33), (1e4, 0.71)] {
                measure(&device, &queue, name, &flame, Setup { zoom, at, n: 1 << 13, runs: 24, stay: 32, brute: Some(1 << 22), longer: true, l });
            }
        }
    }

    /// **E6: the heads as a plan.** How much of a view's light the words the
    /// ladder finds carry, as runs are pooled, on the flames with many words
    /// a view; and the one view of E5 that read two standard errors over its
    /// plan, with four times the runs.
    #[test]
    #[ignore = "needs a GPU; reads output/flame-zoom; an experiment that prints"]
    fn e6_the_heads_as_a_plan() {
        let (device, queue) = device();
        measure(&device, &queue, "overlapping", &overlapping(), Setup { zoom: 1e5, at: 0.87, n: 1 << 13, runs: 48, stay: 16, brute: None, longer: true, l: 32 });
        for (name, zoom, at) in [("grand-julian", 1e4, 0.71), ("random1", 1e4, 0.71), ("juliascope-arms", 1e4, 0.71)] {
            let Some(flame) = corpus(name) else {
                println!("no {name} in output/flame-zoom");
                continue;
            };
            measure(&device, &queue, name, &flame, Setup { zoom, at, n: 1 << 13, runs: 96, stay: 16, brute: None, longer: true, l: 32 });
        }
    }

    /// **E7: is the walk's plan complete?** Where the ladder read more light
    /// than the inverse walk's plan: the ladder's samples whose words end
    /// with no word of the plan.
    #[test]
    #[ignore = "needs a GPU; reads output/flame-zoom; an experiment that prints"]
    fn e7_light_the_plan_does_not_draw() {
        let (device, queue) = device();
        measure(&device, &queue, "overlapping", &overlapping(), Setup { zoom: 1e5, at: 0.87, n: 1 << 13, runs: 24, stay: 0, brute: None, longer: true, l: 32 });
        for (name, zoom, at, l) in [("grand-julian", 1e3, 0.33, 32), ("grand-julian", 1e4, 0.71, 32), ("random1", 1e4, 0.71, 32), ("juliascope-arms", 1e3, 0.33, 32), ("juliascope-arms", 1e4, 0.71, 32), ("julian-disc", 1e3, 0.33, 96)] {
            let Some(flame) = corpus(name) else {
                println!("no {name} in output/flame-zoom");
                continue;
            };
            measure(&device, &queue, name, &flame, Setup { zoom, at, n: 1 << 13, runs: 24, stay: 0, brute: None, longer: true, l });
        }
    }

    /// **E8: a plan for a flame no planner takes.** The nonlinear flame, the
    /// truth by brute force: what the words the ladder finds carry of the
    /// view's light.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints"]
    fn e8_a_plan_for_a_flame_no_planner_takes() {
        let (device, queue) = device();
        for (zoom, at, draws) in [(1e3, 0.71, 1 << 22), (1e4, 0.52, 1 << 25), (1e4, 0.87, 1 << 23)] {
            measure(&device, &queue, "nonlinear", &nonlinear(), Setup { zoom, at, n: 1 << 13, runs: 24, stay: 16, brute: Some(draws), longer: true, l: 32 });
        }
    }
}

#[cfg(test)]
mod gates {
    use super::*;
    use crate::config::FractalConfig;
    use crate::renderer::density_gates::{compare_blocks, print_compared, replicated_blocks};
    use crate::scene::transforms::{RenderMode, Transform};
    use crate::variations::global_registry;

    fn device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .expect("adapter");
        let al = adapter.limits();
        let mut limits = wgpu::Limits::default();
        limits.max_storage_buffers_per_shader_stage = al.max_storage_buffers_per_shader_stage;
        limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
        limits.max_buffer_size = al.max_buffer_size;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("ladder gate"),
            required_features: wgpu::Features::CLEAR_TEXTURE,
            required_limits: limits,
            ..Default::default()
        }))
        .expect("device")
    }

    /// The experiments' nonlinear flame: linear blended with `sinusoidal`,
    /// `swirl` and `horseshoe`. No planner takes it (`NoInvariantBall`).
    fn nonlinear() -> Flame {
        let t = |a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, w: f32, parts: &[(&str, f32)]| {
            let mut t = Transform::default();
            (t.a, t.b, t.c, t.d, t.e, t.f, t.weight) = (a, b, c, d, e, f, w);
            t.variations.clear();
            t.variation_order.clear();
            for (name, v) in parts {
                t.set_variation(name, *v);
            }
            t
        };
        let mut flame = Flame::default();
        flame.transforms = vec![
            t(0.5, -0.1, 0.1, 0.5, 0.0, 0.0, 2.0, &[("linear", 0.6), ("sinusoidal", 0.4)]),
            t(0.45, 0.0, 0.0, 0.55, 0.5, 0.0, 1.0, &[("linear", 0.5), ("swirl", 0.3)]),
            t(0.4, 0.2, -0.2, 0.4, 0.25, 0.5, 0.5, &[("linear", 0.7), ("horseshoe", 0.2)]),
        ];
        flame
    }

    /// A corpus of flames, each named: the bundled presets, the visual
    /// suite's 2D and 3D configs, and whatever `.flame` files are under
    /// `output/` (untracked: a census is of the machine it runs on).
    fn corpus() -> Vec<(String, Flame)> {
        let mut out = Vec::new();
        let is_flame = |c: &FractalConfig| matches!(c.render_mode, RenderMode::TwoD | RenderMode::ThreeD) && !c.flame.transforms.is_empty();
        if let Ok(text) = std::fs::read_to_string("assets/presets.fae") {
            if let Ok(configs) = serde_json::from_str::<Vec<FractalConfig>>(&text) {
                out.extend(configs.into_iter().filter(is_flame).map(|c| (format!("preset/{}", c.flame.name), c.flame)));
            }
        }
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        for dir in ["tests/visual/configs/2d", "tests/visual/configs/3d", "output", "output/jwf-configs", "output/flame-zoom"] {
            files.extend(std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()));
        }
        files.sort();
        for path in &files {
            let stem = format!("{}/{}", path.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy(), path.file_stem().unwrap_or_default().to_string_lossy());
            let Ok(text) = std::fs::read_to_string(path) else { continue };
            if crate::config::is_config_path(path) {
                if let Ok(cfg) = serde_json::from_str::<FractalConfig>(&text) {
                    if is_flame(&cfg) {
                        out.push((stem, cfg.flame));
                    }
                }
            } else if path.extension().and_then(|x| x.to_str()) == Some("flame") {
                let Ok(configs) = crate::flame_xml::parse_flame_xml(&text) else { continue };
                let many = configs.len() > 1;
                for (k, cfg) in configs.into_iter().enumerate() {
                    out.push((if many { format!("{stem}#{k}") } else { stem.clone() }, cfg.flame));
                }
            }
        }
        out
    }

    /// A point of `flame`'s attractor that shows: one of the kernel's
    /// start points.
    fn on_attractor(device: &wgpu::Device, queue: &wgpu::Queue, flame: &Flame, at: f64) -> Option<[f64; 2]> {
        let prior = Prior::of(flame, &global_registry());
        let (_, starts) = kernel(device, queue, flame, &prior, &mut Lcg(0x0A77_AC70))?;
        let from = ((starts.points.len() as f64 * at) as usize).min(starts.points.len() - 1);
        (from..starts.points.len()).find(|&i| flame.shown(starts.last[i] as usize) > 0.0).map(|i| starts.points[i])
    }

    /// **Which flames of the corpus the ladder is what plans** (step 1):
    /// what the proving planners say of each, and whether the ladder takes
    /// it. A census, printed.
    #[test]
    #[ignore = "reads output/*.flame; a census that prints"]
    fn which_flames_the_ladder_plans() {
        let reg = global_registry();
        let (mut sampled, mut proven, mut refused) = (Vec::new(), 0usize, Vec::new());
        for (name, flame) in corpus() {
            let everything = View { centre: [0.0, 0.0], radius: 1e9, plotted: false };
            let opts = PlanOptions { work: crate::scene::cylinder::Work::nodes(4096), ..Default::default() };
            match Cylinders::plan_opts(&flame, &reg, everything, opts) {
                Ok(_) => {
                    proven += 1;
                    if Cylinders::carries_colour(&flame, &reg) {
                        println!("  proven, its colour carried by the replay: {name}");
                    }
                }
                Err(why) if answers(&why) && takes(&flame, &reg) => {
                    sampled.push(format!("{name} ({why:?}{})", if Cylinders::carries_colour(&flame, &reg) { "; colour carried" } else { "" }).chars().take(130).collect::<String>())
                }
                Err(why) => {
                    // What of its maps the ladder does not take: the
                    // variations that draw (and are not armed), those that
                    // keep state, and finals or linked transforms.
                    let mut blocks: Vec<String> = Vec::new();
                    for t in flame.transforms.iter().filter(|t| t.weight > 0.0) {
                        for (v, _) in t.variations.iter().filter(|(_, w)| **w != 0.0) {
                            let Some(info) = reg.get(v) else { continue };
                            let draws = info.has_feature(crate::variations::Feature::NeedsRng) && crate::variations::bound::arms_for(v).is_none();
                            let tag = match (draws, info.state_count > 0) {
                                (true, true) => format!("{v} (draws, state)"),
                                (true, false) => format!("{v} (draws)"),
                                (false, true) => format!("{v} (state)"),
                                _ => continue,
                            };
                            if !blocks.contains(&tag) {
                                blocks.push(tag);
                            }
                        }
                    }
                    if flame.has_attachments() {
                        blocks.push("finals or linked".to_string());
                    }
                    blocks.sort();
                    refused.push(format!("{name}: {} | not taken for: {}", format!("{why:?}").chars().take(48).collect::<String>(), if blocks.is_empty() { "nothing".to_string() } else { blocks.join(", ") }))
                }
            }
        }
        println!("{} planned by a proving planner; {} by the ladder; {} by none:", proven, sampled.len(), refused.len());
        for s in &sampled {
            println!("  ladder: {s}");
        }
        for r in &refused {
            println!("  none:   {r}");
        }
    }

    /// **How many variations have a forward difference derived from their
    /// own Rhai** (general-deep-zoom.md, section 13; a census that
    /// prints). The offset replay carries a sample past f32 through each
    /// map's `F(Z + d) - F(Z)`; `lang::delta::variation_difference` derives
    /// that from a variation's source, and every built-in has a Rhai twin.
    /// Per twin: whether it compiles as a transformation, whether its
    /// difference derives, and whether that lowers to a kernel the replay
    /// could call.
    #[test]
    #[ignore = "a census that prints"]
    fn which_variations_derive_a_difference() {
        let names: Vec<String> = {
            let reg = global_registry();
            let mut names: Vec<String> = reg.names().to_vec();
            names.sort();
            names
        };
        let (mut no_twin, mut not_2d, mut underived, mut unlowered, mut ok): (Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>) = Default::default();
        for name in &names {
            let Some(source) = crate::variations::twins::source(name) else {
                no_twin.push(name.clone());
                continue;
            };
            let Ok(forward) = crate::lang::rhai::transformation(source) else {
                not_2d.push(name.clone());
                continue;
            };
            let Some(diff) = crate::lang::delta::variation_difference(&forward) else {
                underived.push(name.clone());
                continue;
            };
            match crate::lang::wgsl::difference_kernel(&diff, "fd_census_dif").and_then(|w| crate::lang::wgsl::validate_inverse_kernel(&w).map(|_| ())) {
                Ok(()) => ok.push(name.clone()),
                Err(_) => unlowered.push(name.clone()),
            }
        }
        println!("{} variations: {} with a difference the replay could call", names.len(), ok.len());
        println!("  no twin: {}; no 2D transformation in the twin: {}; the difference does not derive: {}; it derives and does not lower: {}", no_twin.len(), not_2d.len(), underived.len(), unlowered.len());
        let show = |what: &str, v: &[String]| println!("  {what}: {}", v.iter().take(60).cloned().collect::<Vec<_>>().join(", "));
        show("derive", &ok);
        show("do not derive", &underived);
        show("do not lower", &unlowered);
        // The corpus's flames the ladder plans, and the experiments': are
        // their variations among them?
        for want in ["linear", "sinusoidal", "swirl", "horseshoe", "spherical", "julia", "julian", "bubble", "disc", "waves", "popcorn", "handkerchief", "heart", "polar", "curl", "exponential", "bent", "fisheye", "eyefish", "cylinder", "tangent", "power", "cosine", "rings", "fan", "blob", "pdj", "cross", "ex", "diamond", "hyperbolic", "spiral"] {
            let state = if ok.iter().any(|n| n == want) { "derives" } else if underived.iter().any(|n| n == want) { "does not derive" } else if unlowered.iter().any(|n| n == want) { "does not lower" } else { "no twin / not 2D" };
            println!("    {want}: {state}");
        }
    }

    /// **Which planned flames could be carried in offsets** (section 13,
    /// counted with item 1; a census that prints): the corpus's flames by
    /// what plans them, and of each kind how many have every variation of
    /// every drawn transform among those whose difference derives
    /// (`variations::derived`) -- and how many `scene::carried` carries,
    /// which also wants no draw, no state and a sum in the normal phase.
    /// The variations that keep the others out, by how many flames each
    /// keeps out, and why each planned flame is not carried.
    #[test]
    #[ignore = "reads output/*.flame; a census that prints"]
    fn which_planned_flames_derive_their_differences() {
        let reg = global_registry();
        let mut derives: std::collections::HashMap<String, bool> = Default::default();
        // (flames, all of whose variations derive)
        let mut by: std::collections::BTreeMap<String, (usize, usize, Vec<String>)> = Default::default();
        let mut carried: std::collections::BTreeMap<String, (Vec<String>, Vec<String>)> = Default::default();
        let mut blockers: std::collections::BTreeMap<String, usize> = Default::default();
        for (name, flame) in corpus() {
            let everything = View { centre: [0.0, 0.0], radius: 1e9, plotted: false };
            let opts = PlanOptions { work: crate::scene::cylinder::Work::nodes(4096), ..Default::default() };
            let how = match Cylinders::plan_opts(&flame, &reg, everything, opts) {
                Ok(p) if Cylinders::walked(&flame) => format!("the walk ({})", if p.composable { "composed" } else { "replayed" }),
                Ok(p) => format!("the forward planner ({})", if p.composable { "composed" } else { "replayed" }),
                Err(why) if answers(&why) && takes(&flame, &reg) => "the ladder".to_string(),
                Err(_) => "none".to_string(),
            };
            let mut missing: Vec<String> = flame
                .transforms
                .iter()
                .filter(|t| t.weight > 0.0)
                .flat_map(|t| t.variations.iter().filter(|(_, w)| **w != 0.0).map(|(n, _)| n.clone()))
                .filter(|n| !*derives.entry(n.clone()).or_insert_with(|| crate::variations::derived::Derived::of(n).is_some()))
                .collect();
            missing.sort();
            missing.dedup();
            match crate::scene::carried::Carried::try_of(&flame, &reg) {
                Ok(_) => carried.entry(how.clone()).or_default().0.push(name.clone()),
                Err(why) => carried.entry(how.clone()).or_default().1.push(format!("{name}: {why}")),
            }
            let e = by.entry(how.clone()).or_default();
            e.0 += 1;
            if missing.is_empty() {
                e.1 += 1;
                e.2.push(name);
            } else if how != "none" {
                for m in missing {
                    *blockers.entry(m).or_default() += 1;
                }
            }
        }
        for (how, (flames, all, names)) in &by {
            println!("{how}: {flames} flames, {all} with every variation's difference derived");
            if how == "the ladder" || how.contains("replayed") {
                println!("    {}", names.join(", "));
            }
        }
        for (how, (yes, no)) in &carried {
            println!("{how}: {} carried: {}", yes.len(), yes.join(", "));
            if how == "the ladder" || how.contains("replayed") {
                for n in no {
                    println!("    not {n}");
                }
            }
        }
        let mut blockers: Vec<(String, usize)> = blockers.into_iter().collect();
        blockers.sort_by(|a, b| b.1.cmp(&a.1));
        println!("of the planned flames, kept out by: {}", blockers.iter().take(30).map(|(n, k)| format!("{n} ({k})")).collect::<Vec<_>>().join(", "));
    }

    /// **What post-symmetry hides** (general-deep-zoom.md, section 12; a
    /// census that prints): the corpus's flames refused for post-symmetry,
    /// each with its symmetry and what would plan it without -- which
    /// planner post-symmetry has to be taught first.
    #[test]
    #[ignore = "reads output/*.flame; a census that prints"]
    fn what_post_symmetry_hides() {
        use crate::scene::transforms::PostSymmetryType;
        let reg = global_registry();
        let mut by: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for (name, flame) in corpus() {
            if flame.post_symmetry.ty == PostSymmetryType::None {
                continue;
            }
            let mut plain = flame.clone();
            plain.post_symmetry.ty = PostSymmetryType::None;
            let everything = View { centre: [0.0, 0.0], radius: 1e9, plotted: false };
            let opts = PlanOptions { work: crate::scene::cylinder::Work::nodes(4096), ..Default::default() };
            let how = match Cylinders::plan_opts(&plain, &reg, everything, opts) {
                Ok(p) if Cylinders::walked(&plain) => format!("the walk ({})", if p.composable { "composed" } else { "replayed" }),
                Ok(p) => format!("the forward planner ({})", if p.composable { "composed" } else { "replayed" }),
                Err(why) if answers(&why) && takes(&plain, &reg) => "the ladder".to_string(),
                Err(why) => format!("none: {}", format!("{why:?}").chars().take(40).collect::<String>()),
            };
            let s = &flame.post_symmetry;
            by.entry(how).or_default().push(format!("{name} ({:?}, order {}, centre ({:.2}, {:.2}), distance {:.2}, rotation {:.0})", s.ty, s.order, s.center_x, s.center_y, s.distance, s.rotation_deg));
        }
        for (how, names) in &by {
            println!("{}: {how}", names.len());
            for n in names {
                println!("    {n}");
            }
        }
    }

    /// **The gate of step 1** (general-deep-zoom.md, section 9): a flame no
    /// proving planner takes, planned by the ladder through
    /// `Cylinders::plan_opts` as the app plans it, and drawn through that
    /// plan, is the untargeted render -- by density, in replicates, block
    /// by block (`density_gates`). The nonlinear flame, and the flames of
    /// `output/` the ladder is what plans.
    #[test]
    #[ignore = "needs a GPU; reads output/*.flame where there are any"]
    fn a_ladder_planned_render_is_the_untargeted_render() {
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut flames = vec![("nonlinear".to_string(), nonlinear())];
        {
            let reg = global_registry();
            flames.extend(corpus().into_iter().filter(|(_, f)| Cylinders::sampled(f, &reg)).take(4));
        }
        let mut failures = Vec::new();
        let mut judged = 0;
        for (name, flame) in &flames {
            // The ladder may refuse a flame of the corpus (one that does
            // not contract); never the flame the experiments drew.
            judged += judge(&device, &queue, &planner, name, flame, if name == "nonlinear" { Must::Plan } else { Must::Nothing }, &mut failures);
        }
        assert!(judged > 0, "nothing was judged");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// **A planned render under xaos is the untargeted render**
    /// (general-deep-zoom.md, step 2). Xaos was refused by every planner: a
    /// word's chance depends on the transform before it. A plan's words
    /// now have the chain's probabilities with the first symbol drawn by
    /// weight, and each forced sample deposits `P(first | the free
    /// orbit's transform) / u(first)` (`ct_xaos_ratio`). Judged as step 1
    /// is, by density against the plain render: an affine flame the
    /// forward planner takes, with a step forbidden and one made rare; the
    /// nonlinear flame, the ladder's, the same; and both with a xaos that
    /// CYCLES (transform 0, then one of the others, then 0), where a
    /// sample's transform is not the stationary law at any one step.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_planned_render_under_xaos_is_the_untargeted_render() {
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let affine = || {
            let mut flame = nonlinear();
            for (t, to) in flame.transforms.iter_mut().zip([[0.0f32, 0.0], [0.5, 0.0], [0.25, 0.5]]) {
                (t.a, t.b, t.c, t.d, t.e, t.f) = (0.5, 0.0, 0.0, 0.5, to[0], to[1]);
                t.variations.clear();
                t.variation_order.clear();
                t.set_variation("linear", 1.0);
            }
            flame
        };
        let mixed = vec![vec![1.0, 0.0, 1.0], vec![1.0, 1.0, 0.2], vec![0.5, 1.0, 1.0]];
        let cycle = vec![vec![0.0, 1.0, 1.0], vec![1.0, 0.0, 0.0], vec![1.0, 0.0, 0.0]];
        let mut flames = Vec::new();
        for (kind, base) in [("affine", affine()), ("nonlinear", nonlinear())] {
            for (how, xaos) in [("xaos", &mixed), ("cycle", &cycle)] {
                let mut flame = base.clone();
                flame.xaos = Some(xaos.clone());
                assert!(flame.has_xaos());
                flames.push((format!("{kind}-{how}"), flame));
            }
        }
        {
            let reg = global_registry();
            assert!(!Cylinders::sampled(&flames[0].1, &reg), "the affine flame is the forward planner's");
            assert!(Cylinders::sampled(&flames[2].1, &reg), "the nonlinear flame is the ladder's, with xaos as without");
        }
        let mut failures = Vec::new();
        let mut judged = 0;
        for (name, flame) in &flames {
            judged += judge(&device, &queue, &planner, name, flame, Must::Plan, &mut failures);
        }
        assert_eq!(judged, 16, "every flame at every zoom");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// **Hidden and half-shown transforms under a plan.** The chaos game
    /// goes through a transform of opacity 0 and plots nothing there; a
    /// forced sample shows as its word's LAST transform does. (It used to
    /// show as the free orbit's did: the user's Penrose tiling, 2026-12-30,
    /// whose shapes are all hidden and whose ten turned copies are drawn,
    /// lost all but a corner of the picture.) One hidden and one half
    /// shown for each planner -- the forward one, the ladder, both with
    /// xaos, the walk -- and a small flame made as the tiling is: hidden
    /// shapes, each shown copy undone by a hidden one after it
    /// (`Chain::folded`).
    /// `FFLAME=path` judges that file's flame instead.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_planned_render_with_hidden_transforms_is_the_untargeted_render() {
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut flames: Vec<(String, Flame)> = Vec::new();
        if let Ok(path) = std::env::var("FFLAME") {
            let cfg: FractalConfig = serde_json::from_str(&std::fs::read_to_string(&path).expect("file")).expect("config");
            flames.push((path, cfg.flame));
        } else {
            let linear = |a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, w: f32, opacity: f32| {
                let mut t = Transform::default();
                (t.a, t.b, t.c, t.d, t.e, t.f, t.weight, t.opacity) = (a, b, c, d, e, f, w, opacity);
                t.variations.clear();
                t.variation_order.clear();
                t.set_variation("linear", 1.0);
                t
            };
            let mut affine = Flame::default();
            affine.transforms = vec![linear(0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 1.0, 1.0), linear(0.5, 0.0, 0.0, 0.5, 0.5, 0.0, 1.0, 0.0), linear(0.5, 0.0, 0.0, 0.5, 0.25, 0.5, 1.0, 0.4)];
            let mut bent = nonlinear();
            bent.transforms[1].opacity = 0.0;
            bent.transforms[2].opacity = 0.4;
            let mixed = vec![vec![1.0, 0.0, 1.0], vec![1.0, 1.0, 0.2], vec![0.5, 1.0, 1.0]];
            for (name, flame) in [("affine", &affine), ("nonlinear", &bent)] {
                flames.push((name.into(), flame.clone()));
                let mut chained = flame.clone();
                chained.xaos = Some(mixed.clone());
                flames.push((format!("{name}-xaos"), chained));
            }
            // Three shapes, and three copies a third of a turn apart.
            let mut tiling = Flame::default();
            tiling.transforms = vec![linear(0.5, 0.0, 0.0, 0.5, 0.6, 0.0, 1.0, 0.0), linear(0.4, 0.3, -0.3, 0.4, 0.9, 0.2, 1.0, 0.0), linear(-0.5, 0.0, 0.0, 0.5, 1.1, 0.5, 1.0, 0.0)];
            for k in 0..3 {
                let (s, c) = (k as f32 * std::f32::consts::TAU / 3.0).sin_cos();
                tiling.transforms.push(linear(c, -s, s, c, 0.0, 0.0, 0.5, 1.0));
                tiling.transforms.push(linear(c, s, -s, c, 0.0, 0.0, 0.5, 0.0));
            }
            // Neither a copy nor its way back changes the colour.
            tiling.transforms[3..].iter_mut().for_each(|t| t.color_speed = 1.0);
            let mut xaos = vec![vec![0.0f32; 9]; 9];
            for (from, row) in xaos.iter_mut().enumerate() {
                match from {
                    // A shape: another, or a copy shown.
                    0..=2 => [0, 1, 2, 3, 5, 7].iter().for_each(|&t| row[t] = 1.0),
                    // A copy: what undoes it, then a shape.
                    f if f % 2 == 1 => row[f + 1] = 1.0,
                    _ => row[..3].fill(1.0),
                }
            }
            tiling.xaos = Some(xaos);
            flames.push(("tiling".into(), tiling));
            // The walk's: a cube root's three arms, whose own points show.
            let mut armed = affine.clone();
            let mut root = linear(1.0, 0.0, 0.0, 1.0, 0.3, 0.2, 1.0, 1.0);
            root.variations.clear();
            root.variation_order.clear();
            root.set_variation("julian", 0.8);
            root.variation_params.insert("julian.power".into(), 3.0);
            root.variation_params.insert("julian.dist".into(), 1.0);
            armed.transforms[0] = root;
            assert!(Cylinders::walks(&armed, crate::scene::cylinder::PlanChoice::Auto));
            flames.push(("armed".into(), armed));
        }
        let mut failures = Vec::new();
        for (name, flame) in &flames {
            let must = if name == "tiling" { Must::Plan } else { Must::Nothing };
            judge(&device, &queue, &planner, name, flame, must, &mut failures);
            // The picture too, Levels and all, where the frame holds the
            // whole flame: Levels measures both renders by one mean
            // (`Cylinders::levels_mean`).
            let mut cfg = FractalConfig { flame: flame.clone(), render_mode: RenderMode::TwoD, zoom: 0.5, max_iterations: 400_000_000, ..Default::default() };
            assert!(cfg.levels_enabled);
            let mut mean = |on: bool| {
                (cfg.cylinder_targeting, cfg.cylinder_always) = (on, on);
                let job = crate::renderer::RenderJob::new(&cfg, 256, 256).with_iterations(cfg.max_iterations);
                let out = pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("render").rgba_data;
                out.chunks(4).map(|p| (0..3).map(|k| f64::from(p[k])).sum::<f64>()).sum::<f64>() / (out.len() as f64 * 0.75)
            };
            let (plain, planned) = (mean(false), mean(true));
            println!("{name}, whole: a mean level of {planned:.2} planned, {plain:.2} plain");
            if (planned / plain - 1.0).abs() > 0.02 {
                failures.push(format!("{name}, whole: a mean level of {planned:.2} planned, {plain:.2} plain"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// **What a word deposits does not change the picture.** A plan's
    /// words may be drawn off their probabilities, each depositing one
    /// over its draw rate (`Cylinder::draw`; the rates a plan learns from
    /// the render are such): the picture is the same whatever the rates.
    /// The nonlinear flame's plan with every other word drawn a twentieth
    /// as often (depositing 20), twenty times as often (0.05), and a third
    /// (3): the view's light and each dense block's against the plain
    /// render, and each dense block's COLOUR, a channel at a time, against
    /// the same plan drawn at its probabilities and against the plain
    /// render -- on a dark palette, where a channel is a few hundredths and
    /// a truncated one shows.
    ///
    /// The colour is what a deposit rounded as a whole made depend on the
    /// word's weight: a view of a Grand Julian at 4e8 drew teal where its
    /// words weighed more and blue where they weighed one (reported
    /// 2026-12-15). Every deposit is now rounded by chance (`deposit`,
    /// docs/archive/projects/colour-deposit.md), so a forced sample's mean is its
    /// weight times the plain render's, colour and all.
    #[test]
    #[ignore = "needs a GPU"]
    fn what_a_word_deposits_does_not_change_the_picture() {
        use crate::renderer::density_gates::{render_blocks, Run};
        const N: u32 = 256;
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut flame = nonlinear();
        for (t, colour) in flame.transforms.iter_mut().zip([0.1f32, 0.5, 0.9]) {
            t.color = colour;
        }
        // The reported view's palette: its colours a few hundredths a
        // channel, as the histogram has them.
        let stop = |position: f32, color: [f32; 3]| crate::scene::palette::ColorStop { position, color };
        let dark = crate::scene::palette::Palette {
            name: "Dark".to_string(),
            stops: vec![stop(0.0, [0.19, 0.21, 0.35]), stop(0.5, [0.21, 0.22, 0.36]), stop(1.0, [0.17, 0.23, 0.33])],
            locked: false,
            built_in: false,
            description: String::new(),
        };
        let on = on_attractor(&device, &queue, &flame, 0.52).expect("start points");
        let mut failures = Vec::new();
        for zoom in [100.0f64, 500.0] {
            let px = View::of(zoom, on, N, N).radius / (N as f64 * std::f64::consts::SQRT_2 / 2.0);
            let centre = [on[0] + 0.37 * px, on[1] + 0.29 * px];
            let mut cfg = FractalConfig::default();
            cfg.flame = flame.clone();
            cfg.render_mode = RenderMode::TwoD;
            cfg.zoom = zoom as f32;
            (cfg.pan_x, cfg.pan_y) = (centre[0], centre[1]);
            cfg.levels_enabled = false;
            cfg.palette = dark.clone();
            let view = View::of(zoom, centre, N, N);
            let plan = {
                let reg = global_registry();
                Cylinders::plan_opts(&flame, &reg, view, PlanOptions { gpu: Some(&planner), ..Default::default() }).expect("a plan")
            };
            // Each block: its light, and its mean colour a channel.
            let read = |plan: Option<&Cylinders>, frames: usize| {
                let b = render_blocks(&device, &queue, &cfg, N, &Run { plan, frames, ..Default::default() });
                let reps = b.density.len() as f64;
                let mean = |v: &[Vec<f64>], k: usize| v.iter().map(|r| r[k]).sum::<f64>() / reps;
                (0..256).map(|k| [mean(&b.density, k), mean(&b.light[0], k), mean(&b.light[1], k), mean(&b.light[2], k)]).collect::<Vec<[f64; 4]>>()
            };
            let plain = read(None, 8);
            let total = |v: &[[f64; 4]]| v.iter().map(|b| b[0]).sum::<f64>();
            let dense: Vec<usize> = (0..256).filter(|&k| plain[k][0] > 0.2 * total(&plain) / 256.0).collect();
            let whole = |v: &[[f64; 4]]| -> [f64; 3] { std::array::from_fn(|c| v.iter().map(|b| b[c + 1]).sum::<f64>() / total(v)) };
            let even = read(Some(&plan), 4);
            let (cp, ce) = (whole(&plain), whole(&even));
            println!("zoom {zoom}: {} words, {} dense blocks; the view's colour: the plain render ({:.4}, {:.4}, {:.4}), the plan ({:.4}, {:.4}, {:.4})", plan.words.len(), dense.len(), cp[0], cp[1], cp[2], ce[0], ce[1], ce[2]);
            println!("  every other word deposits   the view's light   a dense block's light, worst   a dense block's colour against the plan's own, worst (r, g, b), as a share of the channel");
            for deposit in [1.0f64, 20.0, 0.05, 3.0] {
                let mut p = plan.clone();
                for w in p.words.iter_mut().step_by(2) {
                    w.draw = 1.0 / deposit;
                }
                assert!(p.weights_fit(), "the plan's weights fit its table");
                let got = read(Some(&p), 4);
                let light = total(&got) / total(&plain);
                let (mut worst, mut colour) = (0.0f64, [0.0f64; 3]);
                for &k in &dense {
                    worst = worst.max((got[k][0] / plain[k][0] - 1.0).abs());
                    for c in 0..3 {
                        let own = even[k][c + 1] / even[k][0];
                        colour[c] = colour[c].max(((got[k][c + 1] / got[k][0] - own) / own).abs());
                    }
                }
                println!("  {deposit:>25}   {light:>16.4}   {worst:>27.4}   {:.4}, {:.4}, {:.4}", colour[0], colour[1], colour[2]);
                if (light - 1.0).abs() > 0.01 {
                    failures.push(format!("zoom {zoom}, deposit {deposit}: the view's light is {light:.4} of the plain render's"));
                }
                if worst > 0.08 {
                    failures.push(format!("zoom {zoom}, deposit {deposit}: a dense block's light is {worst:.3} off"));
                }
                if colour.iter().any(|c| *c > 0.03) {
                    failures.push(format!("zoom {zoom}, deposit {deposit}: a dense block's colour is off by {colour:?}"));
                }
                let cg = whole(&got);
                if (0..3).any(|c| (cg[c] - cp[c]).abs() > 0.03 * cp[c]) {
                    failures.push(format!("zoom {zoom}, deposit {deposit}: the view's colour {cg:?} is not the plain render's {cp:?}"));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }

    thread_local! {
        /// The planner `judge` asks for on this thread (`PlanChoice`).
        static JUDGED_AS: std::cell::Cell<crate::scene::cylinder::PlanChoice> = const { std::cell::Cell::new(crate::scene::cylinder::PlanChoice::Auto) };
    }

    /// **A chosen planner's render is the untargeted render**
    /// (docs/archive/projects/plan-controls.md). An affine flame, which Auto
    /// gives the forward search, planned by the inverse walk and by
    /// sampling because they were chosen; the nonlinear flame by sampling,
    /// chosen (what Auto does for it); each judged as every plan is, by
    /// density against the plain render. And sampling refuses, by name, a
    /// flame it does not take.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_chosen_planners_render_is_the_untargeted_render() {
        use crate::scene::cylinder::PlanChoice;
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut affine = nonlinear();
        for (t, to) in affine.transforms.iter_mut().zip([[0.0f32, 0.0], [0.5, 0.0], [0.25, 0.5]]) {
            (t.a, t.b, t.c, t.d, t.e, t.f) = (0.5, 0.0, 0.0, 0.5, to[0], to[1]);
            t.variations.clear();
            t.variation_order.clear();
            t.set_variation("linear", 1.0);
        }
        let mut failures = Vec::new();
        let mut judged = 0;
        for (name, flame, choice) in [
            ("affine, the walk chosen", affine.clone(), PlanChoice::Walk),
            ("affine, sampling chosen", affine.clone(), PlanChoice::Sampling),
            ("affine, the forward search chosen", affine.clone(), PlanChoice::Forward),
            ("nonlinear, sampling chosen", nonlinear(), PlanChoice::Sampling),
        ] {
            JUDGED_AS.with(|p| p.set(choice));
            judged += judge(&device, &queue, &planner, name, &flame, Must::Plan, &mut failures);
        }
        JUDGED_AS.with(|p| p.set(PlanChoice::Auto));
        assert_eq!(judged, 16, "every flame at every zoom");
        // A blur draws: sampling does not take it, and says so.
        let mut blurred = affine.clone();
        blurred.transforms[0].set_variation("blur", 0.3);
        let reg = global_registry();
        let view = View::of(100.0, [0.3, 0.2], 256, 256);
        let refused = Cylinders::plan_opts(&blurred, &reg, view, PlanOptions { gpu: Some(&planner), planner: PlanChoice::Sampling, ..Default::default() });
        assert_eq!(refused, Err(NoCylinders::Chosen { planner: PlanChoice::Sampling, why: Some(Box::new(NoCylinders::NotSampled)) }));
        // The nonlinear flame has no bound: the forward search, chosen,
        // refuses it and nothing plans in its place.
        let none = Cylinders::plan_opts(&nonlinear(), &reg, view, PlanOptions { gpu: Some(&planner), planner: PlanChoice::Forward, ..Default::default() });
        assert!(matches!(none, Err(NoCylinders::Chosen { planner: PlanChoice::Forward, why: Some(_) })), "{none:?}");
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }

    /// **Deep pictures to look at** (section 13): the nonlinear flame
    /// through the ladder's plan at 1e5, 1e8 and 1e10, tone-mapped, written
    /// to `output/ladder/`. The gates say the samples land where f64 puts
    /// them; this is for seeing that what they draw is a picture.
    #[test]
    #[ignore = "needs a GPU; writes pictures to output/ladder"]
    fn deep_pictures_to_look_at() {
        const N: u32 = 512;
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut flame = nonlinear();
        for (t, colour) in flame.transforms.iter_mut().zip([0.1f32, 0.5, 0.9]) {
            t.color = colour;
        }
        // A point of the attractor to f64's digits (the kernel's start
        // points are f32's: at 1e10 a view about one is beside the set).
        let on = {
            let carried = crate::scene::carried::Carried::of(&flame, &global_registry()).expect("carried");
            let seeds = carried.seeds(64);
            seeds[seeds.len() * 3 / 4]
        };
        std::fs::create_dir_all("output/ladder").expect("output dir");
        for zoom in [1e5f64, 1e8, 1e10] {
            let mut cfg = FractalConfig::default();
            cfg.flame = flame.clone();
            cfg.render_mode = RenderMode::TwoD;
            cfg.zoom = zoom as f32;
            (cfg.pan_x, cfg.pan_y) = (on[0], on[1]);
            let view = View::of(zoom, on, N, N);
            let plan = {
                let reg = global_registry();
                Cylinders::plan_opts(&flame, &reg, view, PlanOptions { gpu: Some(&planner), ..Default::default() }).expect("a plan")
            };
            let (_, image) = replicated_blocks(&device, &queue, &cfg, Some(&plan), N, 1024, 16, 1);
            let path = format!("output/ladder/nonlinear-{zoom:.0e}.png");
            image::save_buffer(&path, &image, N, N, image::ColorType::Rgba8).expect("written");
            println!("  wrote {path}: {} words of {}, {} with references", plan.words.len(), plan.depth, plan.refs.iter().flatten().count());
        }
    }

    /// **Deep, the ladder's plan holds a proven plan's light** (section 13,
    /// item 6, gate b). An affine flame, which the forward planner proves
    /// at any depth and f64 plays exactly; the ladder made to plan it
    /// (`plan`, called past the proving planners). The truth is drawn from
    /// the proven plan: a word of it by its probability, forced on a point
    /// of the game whose own symbols are kept, and where that lands in the
    /// view its newest symbols are a sample of the view's light. The share
    /// of those samples whose symbols end in a word of the ladder's plan
    /// is what the ladder found -- against what it says it missed
    /// (`unfound`).
    #[test]
    #[ignore = "needs a GPU"]
    fn deep_the_ladders_plan_holds_a_proven_plans_light() {
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let maps = [[0.0f64, 0.0], [0.5, 0.0], [0.25, 0.5]];
        let weights = [2.0f64, 1.0, 0.5];
        let mut flame = nonlinear();
        for (t, to) in flame.transforms.iter_mut().zip(maps) {
            (t.a, t.b, t.c, t.d, t.e, t.f) = (0.5, 0.0, 0.0, 0.5, to[0] as f32, to[1] as f32);
            t.variations.clear();
            t.variation_order.clear();
            t.set_variation("linear", 1.0);
        }
        let step = |z: [f64; 2], t: usize| [0.5 * z[0] + maps[t][0], 0.5 * z[1] + maps[t][1]];
        let mut state = 0x0DEE_9000_0000_0001u64;
        let mut unit = move || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((state >> 11) as f64) / ((1u64 << 53) as f64)
        };
        let draw = |unit: &mut dyn FnMut() -> f64| {
            let u = unit() * 3.5;
            if u < 2.0 { 0 } else if u < 3.0 { 1 } else { 2 }
        };
        // A point of the attractor, to f64's last digit: a long word's.
        let mut centre = [0.0f64, 0.0];
        for _ in 0..80 {
            centre = step(centre, draw(&mut unit));
        }
        let _ = weights;
        let mut failures = Vec::new();
        for zoom in [1e4f64, 1e6, 1e8, 1e10] {
            let view = View::of(zoom, centre, 256, 256);
            let reg = global_registry();
            let proven = Cylinders::plan(&flame, &reg, view).expect("the forward planner proves an affine flame");
            let t0 = std::time::Instant::now();
            let laddered = match plan(&planner, &flame, &reg, view, PlanOptions { gpu: Some(&planner), ..Default::default() }, NoCylinders::NoInvariantBall) {
                Ok(p) => p,
                Err(why) => {
                    failures.push(format!("{zoom:.0e}: the ladder made no plan: {why:?}"));
                    continue;
                }
            };
            let took = t0.elapsed();
            let found: std::collections::HashSet<&[u32]> = laddered.words.iter().map(|w| &w.word[..]).collect();
            let mut lengths: Vec<usize> = laddered.words.iter().map(|w| w.word.len()).collect();
            lengths.sort_unstable();
            lengths.dedup();
            // The proven plan's words by probability.
            let total: f64 = proven.words.iter().map(|w| w.prob).sum();
            let mut acc = 0.0;
            let cdf: Vec<f64> = proven.words.iter().map(|w| { acc += w.prob / total; acc }).collect();
            let (mut in_view, mut held) = (0u64, 0u64);
            for _ in 0..400_000 {
                let w = &proven.words[cdf.partition_point(|c| *c < unit()).min(cdf.len() - 1)].word;
                let mut symbols: Vec<u32> = Vec::with_capacity(64 + w.len());
                let mut z = [0.0f64, 0.0];
                for _ in 0..64 {
                    let t = draw(&mut unit);
                    symbols.push(t as u32);
                    z = step(z, t);
                }
                for &s in w {
                    symbols.push(s);
                    z = step(z, sym_transform(s) as usize);
                }
                if (z[0] - centre[0]).hypot(z[1] - centre[1]) > view.radius {
                    continue;
                }
                in_view += 1;
                held += lengths.iter().any(|&h| h <= symbols.len() && found.contains(&symbols[symbols.len() - h..])) as u64;
            }
            let share = held as f64 / in_view.max(1) as f64;
            println!(
                "  {zoom:.0e}: the proven plan {} words of {}; the ladder's {} of {} in {took:.2?}, says it misses {:.3}%; of {in_view} samples of the view's light its words hold {:.3}%",
                proven.words.len(),
                proven.depth,
                laddered.words.len(),
                laddered.depth,
                100.0 * laddered.unfound,
                100.0 * share
            );
            if in_view < 2000 {
                failures.push(format!("{zoom:.0e}: only {in_view} samples in view"));
            } else if share < 0.99 - 2.0 * laddered.unfound {
                failures.push(format!("{zoom:.0e}: the ladder's words hold {:.2}% of the view's light", 100.0 * share));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }

    /// **Which render is right at a nonlinear flame's edges** (section 13,
    /// item 6; an experiment that prints). The flame with a post-affine and
    /// `curl`, whose plan made in offsets and plain render differ in
    /// eleven blocks at 3000 with the nine about each the same. Its game
    /// played in f64 by the interpreter's maps (`Carried::census`), each
    /// block's share of the view's light, against: the plan climbed in
    /// offsets, the plan climbed in f32, each drawn with its references;
    /// the f32-climbed plan drawn without them; and the plain render.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints; a minute of CPU"]
    fn which_render_is_right_at_a_nonlinear_flames_edges() {
        const N: u32 = 256;
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut flame = nonlinear();
        flame.transforms[0].post_affine_enabled = true;
        {
            let t = &mut flame.transforms[0];
            (t.post_a, t.post_b, t.post_c, t.post_d, t.post_e, t.post_f) = (0.9, 0.2, -0.2, 0.9, 0.05, -0.1);
        }
        flame.transforms[1].set_variation("curl", 0.2);
        flame.transforms[1].variation_params.insert("curl.c1".into(), 0.3);
        let carried = crate::scene::carried::Carried::of(&flame, &global_registry()).expect("carried");
        let on = on_attractor(&device, &queue, &flame, 0.52).expect("start points");
        for zoom in [3000.0f64] {
            let px = View::of(zoom, on, N, N).radius / (N as f64 * std::f64::consts::SQRT_2 / 2.0);
            let centre = [on[0] + 0.37 * px, on[1] + 0.29 * px];
            let mut cfg = FractalConfig::default();
            cfg.flame = flame.clone();
            cfg.render_mode = RenderMode::TwoD;
            cfg.zoom = zoom as f32;
            (cfg.pan_x, cfg.pan_y) = (centre[0], centre[1]);
            cfg.levels_enabled = false;
            let view = View::of(zoom, centre, N, N);
            let planned = |below: Option<f64>| {
                DEEP_BELOW_IS.with(|c| c.set(below));
                let reg = global_registry();
                let p = Cylinders::plan_opts(&flame, &reg, view, PlanOptions { gpu: Some(&planner), ..Default::default() }).expect("a plan");
                DEEP_BELOW_IS.with(|c| c.set(None));
                p
            };
            let (in_offsets, in_f32) = (planned(Some(1e9)), planned(Some(0.0)));
            let mut bare = in_f32.clone();
            bare.refs.clear();
            bare.offset_rows.clear();
            bare.derived = false;
            let half = view.radius / std::f64::consts::SQRT_2;
            let cell = move |z: [f64; 2]| {
                let (x, y) = ((z[0] - centre[0]) / half, (z[1] - centre[1]) / half);
                (x.abs() < 1.0 && y.abs() < 1.0).then(|| {
                    let (bx, by) = ((((x + 1.0) * 0.5 * N as f64).floor() as usize / 16).min(15), (((y + 1.0) * 0.5 * N as f64).floor() as usize / 16).min(15));
                    by * 16 + bx
                })
            };
            let t0 = std::time::Instant::now();
            let blocks = carried.census(if zoom > 1000.0 { 1_200_000_000 } else { 300_000_000 }, 256, &cell);
            let total: u64 = blocks.iter().sum();
            let share = |reps: &[Vec<f64>]| -> Vec<f64> {
                let mean: Vec<f64> = (0..256).map(|b| reps.iter().map(|r| r[b]).sum::<f64>() / reps.len() as f64).collect();
                let all: f64 = mean.iter().sum();
                mean.iter().map(|m| m / all).collect()
            };
            let render = |plan: Option<&Cylinders>| share(&replicated_blocks(&device, &queue, &cfg, plan, N, 1024, if plan.is_some() { 4 } else { 8 }, 8).0);
            let renders = [render(Some(&in_offsets)), render(Some(&in_f32)), render(Some(&bare)), render(None)];
            println!("zoom {zoom}: {total} of the game's steps in view ({:.0?}); words: climbed in offsets {}, in f32 {}", t0.elapsed(), in_offsets.words.len(), in_f32.words.len());
            for (how, p) in [("in offsets", &in_offsets), ("in f32", &in_f32)] {
                let without: Vec<&Cylinder> = p.words.iter().zip(&p.refs).filter(|(_, r)| r.is_none()).map(|(w, _)| w).collect();
                let light = |ws: &mut dyn Iterator<Item = &Cylinder>| ws.map(|w| w.prob * w.eff).sum::<f64>();
                println!("  climbed {how}: {} of {} words without references, {:.3}% of the plan's light; chains a word {:.2}", without.len(), p.words.len(), 100.0 * light(&mut without.iter().copied()) / light(&mut p.words.iter()), p.refs.iter().flatten().map(|r| r.chains.len()).sum::<usize>() as f64 / p.refs.iter().flatten().count().max(1) as f64);
            }
            println!("  block      f64 game    +- its noise | climbed in offsets   climbed in f32   the same, no references   plain render  (each less the game's, in the game's noise)");
            let mut worst = [0.0f64; 4];
            let mut over = [0usize; 4];
            for b in 0..256 {
                let truth = blocks[b] as f64 / total as f64;
                let noise = (blocks[b] as f64).sqrt().max(1.0) / total as f64;
                let z: Vec<f64> = renders.iter().map(|r| (r[b] - truth) / noise).collect();
                for k in 0..4 {
                    worst[k] = worst[k].max(z[k].abs());
                    over[k] += (z[k].abs() > 4.0) as usize;
                }
                if blocks[b] >= 50 && z.iter().any(|z| z.abs() > 4.0) {
                    println!("  ({:2}, {:2})  {truth:.6e} +- {noise:.1e} | {:+8.1}  {:+8.1}  {:+8.1}  {:+8.1}", b % 16, b / 16, z[0], z[1], z[2], z[3]);
                }
            }
            println!("  the worst block: {:.1}, {:.1}, {:.1}, {:.1}; blocks past 4: {:?}", worst[0], worst[1], worst[2], worst[3], over);
        }
    }

    /// **A climb in offsets is the untargeted render** (general-deep-zoom.md,
    /// section 13, item 6, gate a). The ladder's levels tested in offsets
    /// from the first (`DEEP_BELOW_IS` set past every radius), at zooms the
    /// plain render still reaches: the nonlinear flame, the same under
    /// xaos, and one with a post-affine and parameters, each planned so and
    /// judged as every ladder plan is. What the climb in offsets changes
    /// is which moves are made; this is whether it still finds the words.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_climb_in_offsets_is_the_untargeted_render() {
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        DEEP_BELOW_IS.with(|c| c.set(Some(1e9)));
        let mut xaos = nonlinear();
        xaos.xaos = Some(vec![vec![1.0, 0.0, 1.0], vec![1.0, 1.0, 0.2], vec![0.5, 1.0, 1.0]]);
        let mut bounded = nonlinear();
        bounded.transforms[0].post_affine_enabled = true;
        {
            let t = &mut bounded.transforms[0];
            (t.post_a, t.post_b, t.post_c, t.post_d, t.post_e, t.post_f) = (0.9, 0.2, -0.2, 0.9, 0.05, -0.1);
        }
        bounded.transforms[1].set_variation("curl", 0.2);
        bounded.transforms[1].variation_params.insert("curl.c1".into(), 0.3);
        let mut failures = Vec::new();
        let mut judged = 0;
        for (name, flame) in [("nonlinear, in offsets", nonlinear()), ("nonlinear-xaos, in offsets", xaos), ("post-affine and curl, in offsets", bounded)] {
            assert!(crate::scene::carried::Carried::of(&flame, &global_registry()).is_some(), "{name}: carried");
            judged += judge(&device, &queue, &planner, name, &flame, Must::Plan, &mut failures);
        }
        DEEP_BELOW_IS.with(|c| c.set(None));
        assert_eq!(judged, 12, "every flame at every zoom");
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }

    /// **Which render is right at a block's edge** (general-deep-zoom.md,
    /// section 13; an experiment that prints). A plan carried in offsets
    /// (`scene::carried`) and the plain render differ in a few blocks by
    /// far more than their noise, the view's light the same. The affine
    /// flame under the xaos that cycles, whose game f64 plays exactly: each
    /// block's share of the view's light from 4e8 steps of it on the CPU,
    /// against the plan's render with its references, the same plan's
    /// without them (the f32 replay), and the plain render -- at the
    /// blocks where the renders part.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints"]
    fn which_render_is_right_at_a_blocks_edge() {
        const N: u32 = 256;
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut flame = nonlinear();
        let to = [[0.0f64, 0.0], [0.5, 0.0], [0.25, 0.5]];
        for (t, to) in flame.transforms.iter_mut().zip(to) {
            (t.a, t.b, t.c, t.d, t.e, t.f) = (0.5, 0.0, 0.0, 0.5, to[0] as f32, to[1] as f32);
            t.variations.clear();
            t.variation_order.clear();
            t.set_variation("linear", 1.0);
        }
        flame.xaos = Some(vec![vec![0.0, 1.0, 1.0], vec![1.0, 0.0, 0.0], vec![1.0, 0.0, 0.0]]);
        let on = on_attractor(&device, &queue, &flame, 0.52).expect("start points");
        for (zoom, nudged) in [(100.0f64, false), (500.0, false), (500.0, true), (3000.0, true)] {
            let px = View::of(zoom, on, N, N).radius / (N as f64 * std::f64::consts::SQRT_2 / 2.0);
            let centre = if nudged { [on[0] + 0.37 * px, on[1] + 0.29 * px] } else { on };
            let mut cfg = FractalConfig::default();
            cfg.flame = flame.clone();
            cfg.render_mode = RenderMode::TwoD;
            cfg.zoom = zoom as f32;
            (cfg.pan_x, cfg.pan_y) = (centre[0], centre[1]);
            cfg.levels_enabled = false;
            let view = View::of(zoom, centre, N, N);
            let plan = {
                let reg = global_registry();
                Cylinders::plan_opts(&flame, &reg, view, PlanOptions { gpu: Some(&planner), ..Default::default() }).expect("a plan")
            };
            let mut bare = plan.clone();
            bare.refs.clear();
            bare.offset_rows.clear();
            bare.derived = false;
            // The game in f64: after transform 0, 1 or 2 by their weights
            // (1 : 0.5); after either, 0.
            let mut blocks = vec![0u64; 256];
            let mut state = 0x1234_5678_9ABC_DEFFu64;
            let (mut z, mut prev) = ([0.3f64, 0.3], 0usize);
            let half = view.radius / std::f64::consts::SQRT_2;
            for i in 0..400_000_000u64 {
                let t = if prev == 0 {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    if ((state >> 11) as f64) / ((1u64 << 53) as f64) < 2.0 / 3.0 { 1 } else { 2 }
                } else {
                    0
                };
                prev = t;
                z = [0.5 * z[0] + to[t][0], 0.5 * z[1] + to[t][1]];
                if i < 64 {
                    continue;
                }
                let (x, y) = ((z[0] - centre[0]) / half, (z[1] - centre[1]) / half);
                if x.abs() < 1.0 && y.abs() < 1.0 {
                    let (bx, by) = ((((x + 1.0) * 0.5 * N as f64).floor() as usize / 16).min(15), (((y + 1.0) * 0.5 * N as f64).floor() as usize / 16).min(15));
                    blocks[by * 16 + bx] += 1;
                }
            }
            let total: u64 = blocks.iter().sum();
            let share = |reps: &[Vec<f64>]| -> Vec<f64> {
                let mean: Vec<f64> = (0..256).map(|b| reps.iter().map(|r| r[b]).sum::<f64>() / reps.len() as f64).collect();
                let all: f64 = mean.iter().sum();
                mean.iter().map(|m| m / all).collect()
            };
            let (with, _) = replicated_blocks(&device, &queue, &cfg, Some(&plan), N, 1024, 4, 8);
            let (without, _) = replicated_blocks(&device, &queue, &cfg, Some(&bare), N, 1024, 4, 8);
            let (plain, _) = replicated_blocks(&device, &queue, &cfg, None, N, 1024, 8, 8);
            let (with, without, plain) = (share(&with), share(&without), share(&plain));
            println!("zoom {zoom}{}: {} words, {} with references; {total} of the game's steps in view", if nudged { ", off the corner" } else { "" }, plan.words.len(), plan.refs.iter().flatten().count());
            println!("  block      f64 game    +- its noise | with references   without   plain render  (each less the game's, in the game's noise)");
            let (mut worst_with, mut worst_without, mut worst_plain) = (0.0f64, 0.0f64, 0.0f64);
            for b in 0..256 {
                let truth = blocks[b] as f64 / total as f64;
                let noise = (blocks[b] as f64).sqrt().max(1.0) / total as f64;
                let z = |x: f64| (x - truth) / noise;
                worst_with = worst_with.max(z(with[b]).abs());
                worst_without = worst_without.max(z(without[b]).abs());
                worst_plain = worst_plain.max(z(plain[b]).abs());
                if (with[b] - plain[b]).abs() > 5.0 * noise && truth > 0.0 {
                    println!("  ({:2}, {:2})  {truth:.6e} +- {noise:.1e} | {:+8.1}  {:+8.1}  {:+8.1}", b % 16, b / 16, z(with[b]), z(without[b]), z(plain[b]));
                }
            }
            println!("  the worst block, in the game's noise: with references {worst_with:.1}, without {worst_without:.1}, the plain render {worst_plain:.1}");
        }
    }

    /// **A planned render of a flame whose maps draw is the untargeted
    /// render** (general-deep-zoom.md, step 3). The ladder samples such a
    /// flame with a seed for every step; its plan is words of symbols,
    /// replayed with draws of their own. Judged as step 1 is: the
    /// nonlinear flame with a jitter (`gaussian_blur` beside its maps),
    /// with a noise before its maps (`pre_blur`), and with a transform
    /// that is a blur alone; and the corpus's flames with draws that the
    /// ladder is what plans.
    #[test]
    #[ignore = "needs a GPU; reads output/*.flame where there are any"]
    fn a_planned_render_with_draws_is_the_untargeted_render() {
        TAKES_DRAWS.store(true, std::sync::atomic::Ordering::Relaxed);
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let mut jitter = nonlinear();
        jitter.transforms[1].set_variation("gaussian_blur", 0.05);
        let mut before = nonlinear();
        before.transforms[2].set_variation("pre_blur", 0.05);
        let mut blob = nonlinear();
        let mut t = Transform::default();
        (t.a, t.b, t.c, t.d, t.e, t.f, t.weight) = (0.3, 0.0, 0.0, 0.3, 0.2, 0.1, 0.4);
        t.variations.clear();
        t.variation_order.clear();
        t.set_variation("blur", 1.0);
        blob.transforms.push(t);
        let mut flames = vec![("jitter".to_string(), jitter), ("pre-blur".to_string(), before), ("blob".to_string(), blob)];
        let synthetic = flames.len();
        {
            let reg = global_registry();
            for (_, f) in &flames {
                assert!(draws(f, &reg) && Cylinders::sampled(f, &reg), "a flame with draws is the ladder's");
            }
            let only = std::env::var("DRAWS_ONLY").ok();
            flames.extend(corpus().into_iter().filter(|(n, f)| draws(f, &reg) && Cylinders::sampled(f, &reg) && only.as_ref().is_none_or(|o| n.contains(o.as_str()))).take(6));
        }
        let mut failures = Vec::new();
        let mut judged = 0;
        let _ = synthetic;
        for (name, flame) in &flames {
            // A view may have no plan (a blur alone lights it), and a plan
            // may be worth less than the plain render, which the app then
            // draws: neither is judged.
            judged += judge(&device, &queue, &planner, name, flame, Must::BeWorthIt, &mut failures);
        }
        assert!(judged > 0, "nothing was judged");
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }

    /// **Which steps forget their input, and whether two draws pin them**
    /// (general-deep-zoom.md, step 3b; an experiment that prints). For
    /// each transform of the corpus's flames with draws and no state: the
    /// same draws on two points (the same output: the step forgets what
    /// came before); the spread of its output over draws; and that spread
    /// with the first two draws held to a cell a 64th of the unit square
    /// on a side, over the free spread -- about 1/64 where those two draws
    /// are what places the output, about 1 where they are not.
    #[test]
    #[ignore = "needs a GPU; an experiment that prints"]
    fn which_steps_forget_and_what_pins_them() {
        TAKES_DRAWS.store(true, std::sync::atomic::Ordering::Relaxed);
        let (device, queue) = device();
        let reg = global_registry();
        let mut rng = Lcg(0xE9);
        let spread = |pts: &[Option<[f32; 2]>]| -> Option<f64> {
            let good: Vec<[f64; 2]> = pts.iter().flatten().map(|p| [p[0] as f64, p[1] as f64]).collect();
            if good.len() < pts.len() / 2 {
                return None;
            }
            let n = good.len() as f64;
            let (mx, my) = (good.iter().map(|p| p[0]).sum::<f64>() / n, good.iter().map(|p| p[1]).sum::<f64>() / n);
            Some((good.iter().map(|p| (p[0] - mx).powi(2) + (p[1] - my).powi(2)).sum::<f64>() / n).sqrt())
        };
        println!("flame | transform: variations | draws | forgets | spread | held to a 64th: spread over free");
        for (name, flame) in corpus() {
            if !draws(&flame, &reg) || !takes(&flame, &reg) {
                continue;
            }
            let prior = Prior::of(&flame, &reg);
            let Some((mut gpu, starts)) = kernel(&device, &queue, &flame, &prior, &mut Lcg(0x0A77_AC70)) else {
                println!("{name}: no kernel or no start points");
                continue;
            };
            let _ = starts;
            for &sym in &prior.syms {
                let t = &flame.transforms[sym_transform(sym) as usize];
                let mut vars: Vec<String> = t.variations.iter().filter(|(_, w)| **w != 0.0).map(|(v, w)| format!("{v} {w:.2}")).collect();
                vars.sort();
                // The same draws on two points.
                let ds: Vec<u32> = (0..256).map(|_| (rng.unit() * 4_294_967_296.0) as u32).collect();
                let words: Vec<[u32; 2]> = ds.iter().map(|d| [sym, *d]).collect();
                let at = |point: u32, words: &[[u32; 2]], gpu: &mut PlanGpu| -> Vec<Option<[f32; 2]>> {
                    let idx = [point];
                    let jobs: Vec<EvalJob> = words.iter().map(|w| EvalJob { word: &w[..], points: &idx[..] }).collect();
                    gpu.endpoints_drawn(&jobs)
                };
                let (a, b) = (at(0, &words, &mut gpu), at(1, &words, &mut gpu));
                let Some(free) = spread(&a) else {
                    println!("{name} | {sym}: {} | bad values", vars.join(", "));
                    continue;
                };
                let apart = a.iter().zip(&b).filter_map(|(x, y)| Some(((x.as_ref()?[0] - y.as_ref()?[0]) as f64).hypot((x.as_ref()?[1] - y.as_ref()?[1]) as f64))).fold(0.0f64, f64::max);
                let forgets = apart <= 1e-5 * free.max(1e-9);
                // The first two draws held to a cell.
                let mut ratios = Vec::new();
                for _ in 0..7 {
                    let (c1, c2) = (rng.below(64) as u32, rng.below(64) as u32);
                    let cell: Vec<[u32; 2]> = (0..128).map(|_| [sym, (((c1 << 10) | rng.below(1024) as u32) << 16) | (c2 << 10) | rng.below(1024) as u32]).collect();
                    if let Some(s) = spread(&at(0, &cell, &mut gpu)) {
                        ratios.push(s / free.max(1e-300));
                    }
                }
                ratios.sort_by(f64::total_cmp);
                let held = ratios.get(ratios.len() / 2).copied().unwrap_or(f64::NAN);
                println!("{name} | {sym}: {} | {} | {} | {free:.3e} | {held:.3}", vars.join(", "), if free > 0.0 { "draws" } else { "-" }, if forgets { "FORGETS" } else { "-" });
            }
        }
    }

    /// **A planned render under post-symmetry is the untargeted render**
    /// (general-deep-zoom.md, section 12). Post-symmetry was refused by
    /// every planner: its copies of a forced sample leave the view the
    /// plan was made for. A plan now holds the words some COPY of whose
    /// image reaches the view (`scene::copies`), and the kernel plots each
    /// forced sample through every copy as it plots any sample. An affine
    /// flame (the forward planner's) and the nonlinear one (the ladder's),
    /// each turned about a point and mirrored in an axis with a shift and
    /// a turn, judged as step 1 is -- about where the first copy of a
    /// point of the attractor is plotted.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_planned_render_under_post_symmetry_is_the_untargeted_render() {
        use crate::scene::transforms::{PostSymmetry, PostSymmetryType};
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let affine = || {
            let mut flame = nonlinear();
            for (t, to) in flame.transforms.iter_mut().zip([[0.0f32, 0.0], [0.5, 0.0], [0.25, 0.5]]) {
                (t.a, t.b, t.c, t.d, t.e, t.f) = (0.5, 0.0, 0.0, 0.5, to[0], to[1]);
                t.variations.clear();
                t.variation_order.clear();
                t.set_variation("linear", 1.0);
            }
            flame
        };
        let turned = PostSymmetry { ty: PostSymmetryType::Point, order: 3, center_x: 0.3, center_y: 0.25, distance: 0.0, rotation_deg: 0.0 };
        let mirrored = PostSymmetry { ty: PostSymmetryType::XAxis, order: 3, center_x: 0.2, center_y: 0.3, distance: 0.4, rotation_deg: 20.0 };
        let mirrored_y = PostSymmetry { ty: PostSymmetryType::YAxis, order: 3, center_x: -0.1, center_y: 0.1, distance: -0.3, rotation_deg: -15.0 };
        let mut flames = Vec::new();
        for (kind, base) in [("affine", affine()), ("nonlinear", nonlinear())] {
            for (how, sym) in [("point", &turned), ("x axis", &mirrored), ("y axis", &mirrored_y)] {
                let mut flame = base.clone();
                flame.post_symmetry = sym.clone();
                flames.push((format!("{kind}, {how}"), flame));
            }
        }
        {
            let reg = global_registry();
            assert!(!Cylinders::sampled(&flames[0].1, &reg), "the affine flame is the forward planner's");
            assert!(Cylinders::sampled(&flames[3].1, &reg), "the nonlinear flame is the ladder's, with post-symmetry as without");
        }
        let mut failures = Vec::new();
        let mut judged = 0;
        for (name, flame) in &flames {
            let copies = crate::scene::copies::Copies::of(flame).expect("its symmetry");
            judged += judge_about(&device, &queue, &planner, name, flame, Must::Plan, &mut failures, &|p| copies.copy(p, 0));
        }
        assert_eq!(judged, 24, "every flame at every zoom");
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }

    /// What `judge` asks of a flame at each zoom.
    #[derive(Clone, Copy, PartialEq)]
    enum Must {
        /// A zoom with no plan is a failure.
        Plan,
        /// A zoom with no plan is skipped.
        Nothing,
        /// A zoom with no plan is skipped, and so is a plan the app would
        /// not draw (`TargetingState::NotWorthIt`: a speedup of one or
        /// less) -- so few of its samples land that 8 replicates of it say
        /// nothing block by block.
        BeWorthIt,
    }

    /// `flame` planned as the app plans it and drawn through the plan,
    /// against the plain render by density, at four zooms about a point of
    /// its attractor; what differs goes to `failures`. Returns how many
    /// zooms were judged.
    fn judge(device: &wgpu::Device, queue: &wgpu::Queue, planner: &std::sync::Mutex<GpuPlanner>, name: &str, flame: &Flame, must: Must, failures: &mut Vec<String>) -> usize {
        judge_about(device, queue, planner, name, flame, must, failures, &|p| p)
    }

    /// [`judge`], the views about `about` of a point of the attractor:
    /// where a flame plots its points elsewhere than they are.
    #[allow(clippy::too_many_arguments)]
    fn judge_about(device: &wgpu::Device, queue: &wgpu::Queue, planner: &std::sync::Mutex<GpuPlanner>, name: &str, flame: &Flame, must: Must, failures: &mut Vec<String>, about: &dyn Fn([f64; 2]) -> [f64; 2]) -> usize {
        let must_plan = must == Must::Plan;
        const N: u32 = 256;
        let mut judged = 0;
        {
            let Some(on) = on_attractor(device, queue, flame, 0.52).map(about) else {
                println!("{name}: no start points");
                if must_plan {
                    failures.push(format!("{name}: no start points"));
                }
                return 0;
            };
            for zoom in [20.0f64, 100.0, 500.0, 3000.0] {
                // **A fraction of a pixel off the point.** The frame's
                // centre is a corner of four blocks, and a point of the
                // attractor is where its mass gathers: under a xaos that
                // cycles nearly all of a block's is within a hundredth of
                // a pixel of it. The plain render plots in f32, 0.005 to
                // 0.05 px off at these zooms; a plan carried in offsets
                // (`scene::carried`) plots where f64 does
                // (`a_derived_offset_replay_holds_per_sample`). With the
                // corner on the point the two put that mass in different
                // blocks, each right by its own arithmetic -- measured,
                // 0.13% of the view's light in the block across the
                // corner. Off it by more than the plain render's error,
                // the blocks compare what they are for.
                let px = View::of(zoom, on, N, N).radius / (N as f64 * std::f64::consts::SQRT_2 / 2.0);
                let centre = [on[0] + 0.37 * px, on[1] + 0.29 * px];
                let mut cfg = FractalConfig::default();
                cfg.flame = flame.clone();
                cfg.render_mode = RenderMode::TwoD;
                cfg.zoom = zoom as f32;
                (cfg.pan_x, cfg.pan_y) = (centre[0], centre[1]);
                cfg.levels_enabled = false;
                let view = View::of(zoom, centre, N, N);
                let t0 = std::time::Instant::now();
                let plan = {
                    let reg = global_registry();
                    Cylinders::plan_opts(flame, &reg, view, PlanOptions { gpu: Some(planner), planner: JUDGED_AS.with(|p| p.get()), ..Default::default() })
                };
                let plan = match plan {
                    Ok(p) => p,
                    Err(why) => {
                        println!("{name} at {zoom}: no plan: {why:?}");
                        if must_plan {
                            failures.push(format!("{name} at {zoom}: no plan"));
                        }
                        continue;
                    }
                };
                println!(
                    "{name} at {zoom}: {} words of {}, mass {:.3e}, efficiency {:.2}, unfound {:.3}%, speedup {:.1}, planned in {:.2}s",
                    plan.words.len(),
                    plan.depth,
                    plan.mass,
                    plan.efficiency,
                    plan.unfound * 100.0,
                    plan.speedup(),
                    t0.elapsed().as_secs_f64()
                );
                if must == Must::BeWorthIt && plan.speedup() <= 1.0 {
                    println!("  not worth it: the app draws the plain render");
                    continue;
                }
                // Matched roughly on samples in the view: the plain render
                // lands its share of them.
                let frames_ref = ((2.0e5 / (plan.mass * plan.efficiency).max(1e-9) / 1.6e7).ceil() as usize).clamp(8, 96);
                let (tgt, _) = replicated_blocks(device, queue, &cfg, Some(&plan), N, 1024, 4, 8);
                let (plain, _) = replicated_blocks(device, queue, &cfg, None, N, 1024, frames_ref, 8);
                let c = compare_blocks(&tgt, &plain, &plain);
                print_compared(&format!("{name} at {zoom}, the ladder's plan against the plain render ({frames_ref} frames)"), &c);
                judged += 1;
                // The blocks far off, as they are; counted, but for those
                // the plain render lit in no replicate where the plan's
                // light is under ten of its samples in all (a block it
                // could not have seen: zero against something is no
                // difference).
                //
                // **And a block is far off only where its neighbourhood
                // is.** The plain render plots in f32, 0.005 to 0.05 px
                // from where f64 does at these zooms, and a plan carried
                // in offsets (`scene::carried`) plots where f64 does:
                // where the attractor's light gathers at a block's edge
                // the two put it in neighbouring blocks. Measured against
                // the affine flame's game played in f64
                // (`which_render_is_right_at_a_blocks_edge`): the carried
                // plan within 2 of the game's noise in every block, the
                // plain render 19 to 35 off at such an edge. Light moved
                // across an edge leaves the nine blocks about it as
                // bright; light a plan misses does not. Where the light
                // lands to a tenth of a pixel is the per-sample gate's
                // (`a_derived_offset_replay_holds_per_sample`).
                let plain_samples = frames_ref as f64 * 256.0 * 64.0 * 1024.0 * 8.0;
                let about = |reps: &[Vec<f64>], b: usize| -> Vec<f64> {
                    let (bx, by) = ((b % 16) as i32, (b / 16) as i32);
                    reps.iter()
                        .map(|r| {
                            let mut sum = 0.0;
                            for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                                let (x, y) = (bx + dx, by + dy);
                                if (0..16).contains(&x) && (0..16).contains(&y) {
                                    sum += r[(y * 16 + x) as usize];
                                }
                            }
                            sum
                        })
                        .collect()
                };
                let mut far_off = 0usize;
                for b in 0..tgt[0].len() {
                    let col = |reps: &[Vec<f64>]| reps.iter().map(|r| r[b]).collect::<Vec<_>>();
                    let ((x, sx), (y, sy)) = (crate::renderer::density_gates::mean_se(&col(&tgt)), crate::renderer::density_gates::mean_se(&col(&plain)));
                    let se = (sx * sx + sy * sy).sqrt();
                    if se > 0.0 && ((x - y) / se).abs() > 5.0 {
                        let hits = |reps: &[Vec<f64>]| reps.iter().filter(|r| r[b] > 0.0).count();
                        let ((nx, nsx), (ny, nsy)) = (crate::renderer::density_gates::mean_se(&about(&tgt, b)), crate::renderer::density_gates::mean_se(&about(&plain, b)));
                        let nse = (nsx * nsx + nsy * nsy).sqrt();
                        let around = if nse > 0.0 { (nx - ny) / nse } else { 0.0 };
                        let moved = around.abs() <= 3.0;
                        far_off += (!moved && (hits(&plain) > 0 || x * plain_samples >= 10.0)) as usize;
                        println!(
                            "    block {b} ({}, {}): plan {x:.3e} +- {sx:.1e} (lit in {} of 8), plain {y:.3e} +- {sy:.1e} (lit in {} of 8); the nine about it {around:+.1}{}",
                            b % 16,
                            b / 16,
                            hits(&tgt),
                            hits(&plain),
                            if moved { ": light moved across an edge" } else { "" }
                        );
                    }
                }
                // The whole view as bright, and its dense blocks: within half
                // a percent, what the plan says it misses twice over, and
                // the comparison's own noise. And no more than a block in
                // fifty far off (below).
                for tier in &c.pooled[..2] {
                    let (name_t, blocks, x, sx, y, sy, _) = *tier;
                    if blocks == 0 {
                        continue;
                    }
                    let ratio = x / y.max(f64::MIN_POSITIVE);
                    let noise = sx / x.max(1e-300) + sy / y.max(1e-300);
                    if (ratio - 1.0).abs() > 0.005 + 2.0 * plan.unfound.max(0.0) + 3.0 * noise {
                        failures.push(format!("{name} at {zoom}: {name_t} ratio {ratio:.4}"));
                    }
                }
                // One block may be: of 8 replicates a block in six hundred
                // reads past 5 by chance.
                if far_off > (c.judged / 50).max(1) {
                    failures.push(format!("{name} at {zoom}: {far_off} of {} blocks over 5", c.judged));
                }
            }
        }
        judged
    }

    /// **In the app a sampled flame is planned in the background**
    /// (general-deep-zoom.md, section 9): the app's frame loop -- sync, a
    /// compute pass, a wait -- on the nonlinear flame with background
    /// planning, held at each zoom. A plan lands, the state is a plan
    /// drawn that says what it is estimated to miss, and no frame waited
    /// on the ladder.
    #[test]
    #[ignore = "needs a GPU"]
    fn the_app_plans_a_sampled_flame_in_the_background() {
        use std::time::{Duration, Instant};
        let (device, queue) = device();
        let flame = nonlinear();
        let centre = on_attractor(&device, &queue, &flame, 0.52).expect("start points");
        let mut cfg = FractalConfig::default();
        cfg.flame = flame;
        cfg.render_mode = RenderMode::TwoD;
        cfg.cylinder_targeting = true;
        (cfg.pan_x, cfg.pan_y) = (centre[0], centre[1]);
        {
            let reg = global_registry();
            assert!(Cylinders::sampled(&cfg.flame, &reg), "the nonlinear flame is the ladder's to plan");
        }
        let mut r = crate::renderer::FlameRenderer::with_palette_size(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1280, 720, &cfg.flame, cfg.palette_size);
        r.set_background_planning(true);
        {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("app load") });
            r.load_config(&device, &mut enc, &queue, &cfg, &cfg.palette, 1, 0);
            queue.submit(Some(enc.finish()));
        }
        println!("  zoom   plans landed  frames planning  frames  slowest frame  state");
        for zoom in [500.0f32, 3000.0, 20000.0] {
            cfg.zoom = zoom;
            let t0 = Instant::now();
            let (mut landed, mut planning, mut frames, mut slowest) = (0usize, 0usize, 0usize, Duration::ZERO);
            let (mut at, mut idle_from) = (Vec::new(), None);
            while t0.elapsed() < Duration::from_secs(12) {
                let t = Instant::now();
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("app frame") });
                if r.sync_cylinders(&device, &queue, &cfg) {
                    r.load_config(&device, &mut enc, &queue, &cfg, &cfg.palette, 1, 0);
                }
                r.compute_pass(
                    &mut enc, &queue, &device, 64, 256, 0, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                    cfg.speed_factor, false, false,
                );
                queue.submit(Some(enc.finish()));
                let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
                frames += 1;
                if r.take_plan_arrived() {
                    landed += 1;
                    at.push(format!("{:.2}", t0.elapsed().as_secs_f64()));
                }
                planning += r.plans_running() as usize;
                if r.plans_running() {
                    idle_from = None;
                } else if idle_from.is_none() {
                    idle_from = Some(t0.elapsed().as_secs_f64());
                }
                // The first frames compile the shader; a plan landing
                // recompiles it. Neither is the ladder.
                if frames > 3 && !r.plans_running() {
                    slowest = slowest.max(t.elapsed());
                }
            }
            let state = format!("{:?}", r.targeting_state());
            println!("  {zoom:>6}  {landed:>12}  {planning:>15}  {frames:>6}  {:>10.1} ms  {state}", slowest.as_secs_f64() * 1e3);
            println!("          plans landed at {at:?} s; planning stopped at {:?} s", idle_from.map(|t| (t * 100.0).round() / 100.0));
            assert!(landed >= 1, "no plan landed at {zoom}");
            assert!(planning >= 1, "the plan at {zoom} was not made in the background");
            assert!(state.starts_with("Active"), "at {zoom} the state is {state}");
        }
    }

    /// The nonlinear flame as a config to open in the app: 2D, Focused
    /// Rendering on, about a point of its attractor (`output/ladder/`).
    /// And the same flame with xaos (step 2): one step forbidden, one made
    /// rare.
    #[test]
    #[ignore = "needs a GPU; writes output/ladder/nonlinear.fae and nonlinear-xaos.fae"]
    fn write_the_nonlinear_flame_to_try() {
        let (device, queue) = device();
        for (file, name, xaos) in [
            ("nonlinear", "Ladder: nonlinear", None),
            ("nonlinear-xaos", "Ladder: nonlinear, xaos", Some(vec![vec![1.0, 0.0, 1.0], vec![1.0, 1.0, 0.2], vec![0.5, 1.0, 1.0]])),
        ] {
            let mut cfg = FractalConfig::default();
            cfg.flame = nonlinear();
            cfg.flame.name = name.to_string();
            cfg.flame.xaos = xaos;
            for (t, colour) in cfg.flame.transforms.iter_mut().zip([0.1f32, 0.5, 0.9]) {
                t.color = colour;
            }
            cfg.render_mode = RenderMode::TwoD;
            cfg.cylinder_targeting = true;
            let centre = on_attractor(&device, &queue, &cfg.flame, 0.52).expect("start points");
            (cfg.pan_x, cfg.pan_y) = (centre[0], centre[1]);
            cfg.zoom = 2.0;
            std::fs::create_dir_all("output/ladder").expect("output dir");
            let path = format!("output/ladder/{file}.fae");
            std::fs::write(&path, serde_json::to_string_pretty(&cfg).expect("json")).expect("written");
            println!("wrote {path}, about ({:.6}, {:.6})", centre[0], centre[1]);
        }
    }

    /// **A planned render keeps a colour its variations write**
    /// (general-deep-zoom.md, step 2). A flame with an active
    /// `WritesColor` variation was refused by every planner: a word's
    /// colour is then no fold of two coefficients. The replay carries it
    /// through each symbol instead (`CYLINDER_COLOUR`,
    /// `ct_apply_symbol_coloured`), so the render through a plan is the
    /// plain render in each colour channel's light as well as in density.
    /// Three flames: the gasket with `dc_linear` (the forward planner's),
    /// the nonlinear flame with `dc_linear` and `dc_bubble` (the ladder's),
    /// and the visual suite's `swirl3D_wf` in 2D.
    #[test]
    #[ignore = "needs a GPU; reads tests/visual/configs"]
    fn a_planned_render_keeps_a_colour_its_variations_write() {
        use crate::renderer::density_gates::{render_blocks, Run};
        const N: u32 = 256;
        let (device, queue) = device();
        let planner = std::sync::Mutex::new(GpuPlanner::new(&device, &queue));
        let coloured = |mut flame: Flame, adds: &[(usize, &str, f32)]| {
            for (i, (t, colour)) in flame.transforms.iter_mut().zip([0.05f32, 0.5, 0.95]).enumerate() {
                t.color = colour;
                t.color_speed = 0.3;
                for (k, name, w) in adds {
                    if *k == i {
                        t.set_variation(name, *w);
                    }
                }
            }
            flame
        };
        let gasket = {
            let mut f = nonlinear();
            for (t, (e, g)) in f.transforms.iter_mut().zip([(0.0f32, 0.0f32), (0.5, 0.0), (0.25, 0.5)]) {
                (t.a, t.b, t.c, t.d, t.e, t.f, t.weight) = (0.5, 0.0, 0.0, 0.5, e, g, 1.0);
                t.variations.clear();
                t.variation_order.clear();
                t.set_variation("linear", 0.5);
            }
            coloured(f, &[(0, "dc_linear", 0.5), (1, "dc_linear", 0.5), (2, "dc_linear", 0.5)])
        };
        let mut flames = vec![
            ("gasket + dc_linear".to_string(), gasket),
            ("nonlinear + dc".to_string(), coloured(nonlinear(), &[(0, "dc_linear", 0.2), (2, "dc_bubble", 0.15)])),
        ];
        if let Ok(text) = std::fs::read_to_string("tests/visual/configs/3d/swirl3D_wf-smoke.fae") {
            if let Ok(cfg) = serde_json::from_str::<FractalConfig>(&text) {
                flames.push(("swirl3D_wf".to_string(), cfg.flame));
            }
        }
        let mut failures = Vec::new();
        let mut judged = 0;
        for (name, flame) in &flames {
            {
                let reg = global_registry();
                assert!(Cylinders::carries_colour(flame, &reg), "{name} has no colour-writing variation");
            }
            let Some(centre) = on_attractor(&device, &queue, flame, 0.52) else {
                println!("{name}: no start points");
                continue;
            };
            for zoom in [30.0f64, 300.0] {
                let mut cfg = FractalConfig::default();
                cfg.flame = flame.clone();
                cfg.render_mode = RenderMode::TwoD;
                cfg.zoom = zoom as f32;
                (cfg.pan_x, cfg.pan_y) = (centre[0], centre[1]);
                cfg.levels_enabled = false;
                // A palette that moves in every channel, so a colour index
                // off anywhere shows in some channel's light.
                let stop = |position: f32, color: [f32; 3]| crate::scene::palette::ColorStop { position, color };
                cfg.palette = crate::scene::palette::Palette {
                    name: "Three".to_string(),
                    stops: vec![stop(0.0, [1.0, 0.1, 0.0]), stop(0.5, [0.1, 1.0, 0.2]), stop(1.0, [0.0, 0.2, 1.0])],
                    locked: false,
                    built_in: false,
                    description: String::new(),
                };
                let plan = {
                    let reg = global_registry();
                    Cylinders::plan_opts(flame, &reg, View::of(zoom, centre, N, N), PlanOptions { gpu: Some(&planner), ..Default::default() })
                };
                let plan = match plan {
                    Ok(p) => p,
                    Err(why) => {
                        println!("{name} at {zoom}: no plan: {why:?}");
                        failures.push(format!("{name} at {zoom}: no plan"));
                        continue;
                    }
                };
                println!(
                    "{name} at {zoom}: {} words of {}, composable {}, efficiency {:.2}, unfound {:.3}%, speedup {:.1}",
                    plan.words.len(),
                    plan.depth,
                    plan.composable,
                    plan.efficiency,
                    plan.unfound * 100.0,
                    plan.speedup()
                );
                assert!(!plan.composable, "{name}: a flame that carries colour is replayed");
                let frames_ref = ((2.0e5 / (plan.mass * plan.efficiency).max(1e-9) / 1.6e7).ceil() as usize).clamp(8, 96);
                let tgt = render_blocks(&device, &queue, &cfg, N, &Run { plan: Some(&plan), frames: 4, reps: 8, ..Default::default() });
                let plain = render_blocks(&device, &queue, &cfg, N, &Run { plan: None, frames: frames_ref, reps: 8, ..Default::default() });
                judged += 1;
                let mut check = |what: &str, x: &[Vec<f64>], y: &[Vec<f64>]| {
                    let c = compare_blocks(x, y, y);
                    let (_, _, mx, sx, my, sy, z) = c.pooled[0];
                    // A channel neither render lights (the palette has none
                    // of it where this flame's colours fall) says nothing.
                    if mx == 0.0 && my == 0.0 {
                        println!("    {what:<8} unlit in both");
                        return;
                    }
                    let ratio = mx / my.max(f64::MIN_POSITIVE);
                    let noise = sx / mx.max(1e-300) + sy / my.max(1e-300);
                    println!("    {what:<8} plan over plain {ratio:.4} (z {z:+.1}); blocks over 5: {} of {}", c.over_5, c.judged);
                    if (ratio - 1.0).abs() > 0.005 + 2.0 * plan.unfound.max(0.0) + 3.0 * noise || c.over_5 * 25 > c.judged.max(1) {
                        failures.push(format!("{name} at {zoom}: {what} ratio {ratio:.4}, {} of {} blocks over 5", c.over_5, c.judged));
                    }
                };
                check("density", &tgt.density, &plain.density);
                for (channel, what) in ["red", "green", "blue"].iter().enumerate() {
                    check(what, &tgt.light[channel], &plain.light[channel]);
                }
            }
        }
        assert!(judged > 0, "nothing was judged");
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }
}
