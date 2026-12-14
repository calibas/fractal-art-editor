//! **The ladder: a view's samples by conditioning the word**
//! (docs/projects/general-deep-zoom.md, section 4). Experiments only:
//! everything here is test code, and nothing in the app calls it.
//!
//! A sample of a flame's measure is `x = f_w(s)`: a word `w` of `L`
//! symbols drawn by the weights, applied to a point `s` of the measure.
//! The view is a rare event of that product prior. Discs
//! `D_1 > D_2 > ... > D_K = V` about the view's centre are levels a
//! population of samples is held to in turn: keep those in the next
//! disc, refill by copying, and move each copy by redrawing its OLDEST
//! symbols and its start from the prior, taking the move only if the new
//! point is still in the disc. With the levels fixed in advance, the
//! survivors weighted by the product of the shares kept are an unbiased
//! estimate of the measure in the view (sequential Monte Carlo for a
//! static rare event: Cerou, Del Moral, Furon & Guyader 2012; the move
//! is Gobet & Liu's partial shaking with rejection, 2015).
//!
//! It asks one thing of a flame, that the planner's kernel builds for it
//! (`PlanGpu::endpoints`: any word applied to any points by the render's
//! own maps). No inverse, no bound, no contraction.
#![cfg(test)]

use crate::scene::cylinder::{Cylinders, View};
use crate::scene::plan_gpu::{EvalJob, PlanGpu};
use crate::scene::transforms::{Flame, Transform};
use crate::variations::global_registry;

/// A small deterministic stream.
struct Lcg(u64);
impl Lcg {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.unit() * n as f64) as usize).min(n.saturating_sub(1))
    }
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

/// The prior over one symbol: the live transforms by weight.
struct Prior {
    syms: Vec<u32>,
    cdf: Vec<f64>,
    /// Each symbol's chance.
    chance: std::collections::HashMap<u32, f64>,
}

impl Prior {
    /// The flame's symbols -- its transforms, arm by arm -- each with the
    /// chance the chaos game draws it (`word_tree::alphabet`).
    fn of(flame: &Flame) -> Prior {
        let reg = global_registry();
        let alphabet = crate::scene::word_tree::alphabet(flame, &reg);
        let mut acc = 0.0;
        let cdf = alphabet
            .iter()
            .map(|l| {
                acc += l.1;
                acc
            })
            .collect();
        Prior { syms: alphabet.iter().map(|l| l.0).collect(), cdf, chance: alphabet.iter().copied().collect() }
    }

    /// A word's probability: the product of its symbols' chances.
    fn of_word(&self, w: &[u32]) -> f64 {
        w.iter().map(|s| self.chance.get(s).copied().unwrap_or(0.0)).product()
    }

    fn draw(&self, rng: &mut Lcg) -> u32 {
        let u = rng.unit();
        let k = self.cdf.iter().position(|c| u < *c).unwrap_or(self.syms.len() - 1);
        self.syms[k]
    }
}

/// Map evaluations made, for the cost of a run.
#[derive(Default)]
struct Cost {
    maps: u64,
    batches: u64,
}

/// Apply word `i` of `words` (each `len(i)` long, oldest symbol first) to
/// start point `start[i]`; where each lands, in f32 as the render has it.
fn eval_ragged(gpu: &mut PlanGpu, words: &[Vec<u32>], start: &[u32], cost: &mut Cost) -> Vec<Option<[f32; 2]>> {
    let idx: Vec<[u32; 1]> = start.iter().map(|s| [*s]).collect();
    let jobs: Vec<EvalJob> = words.iter().zip(&idx).map(|(w, i)| EvalJob { word: w, points: i }).collect();
    cost.maps += words.iter().map(|w| w.len() as u64).sum::<u64>();
    cost.batches += 1;
    gpu.endpoints(&jobs)
}

/// The same for `n` words of one length `l`, flat.
fn eval(gpu: &mut PlanGpu, words: &[u32], l: usize, start: &[u32], cost: &mut Cost) -> Vec<Option<[f32; 2]>> {
    let idx: Vec<[u32; 1]> = start.iter().map(|s| [*s]).collect();
    let jobs: Vec<EvalJob> = words.chunks_exact(l).zip(&idx).map(|(w, i)| EvalJob { word: w, points: i }).collect();
    cost.maps += words.len() as u64;
    cost.batches += 1;
    gpu.endpoints(&jobs)
}

fn inside(p: &Option<[f32; 2]>, centre: [f64; 2], radius: f64) -> bool {
    p.is_some_and(|p| {
        let (dx, dy) = (p[0] as f64 - centre[0], p[1] as f64 - centre[1]);
        dx * dx + dy * dy <= radius * radius
    })
}

/// **Start points: a sample of the measure made by the kernel itself.**
/// `m` scattered seeds, each through its own random 48-symbol word.
/// Returns the points that came out finite (bad values dropped).
fn start_points(device: &wgpu::Device, queue: &wgpu::Queue, flame: &Flame, prior: &Prior, m: usize, rng: &mut Lcg) -> Vec<[f64; 2]> {
    let seeds: Vec<[f64; 2]> = (0..m).map(|_| [rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0]).collect();
    let mut gpu = PlanGpu::new(device, queue, flame, &seeds);
    let l = 48;
    let words: Vec<u32> = (0..m * l).map(|_| prior.draw(rng)).collect();
    let start: Vec<u32> = (0..m as u32).collect();
    let mut cost = Cost::default();
    eval(&mut gpu, &words, l, &start, &mut cost)
        .into_iter()
        .flatten()
        .map(|p| [p[0] as f64, p[1] as f64])
        .filter(|p| p[0].abs() < 1e6 && p[1].abs() < 1e6)
        .collect()
}

/// The levels, and at each the head lengths a move may keep.
#[derive(Clone, Debug)]
struct Schedule {
    /// The discs' radii, largest first; the last is the view's.
    radii: Vec<f64>,
    /// `keeps[k]`: how many of the newest symbols a move at level `k` may
    /// keep, drawn uniformly. Fixed before the run, never read off it.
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

/// What one run of the ladder gives.
struct Run {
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
    /// The newest `HEAD` symbols of every sample of every population at
    /// the view: the heads this run found.
    found: std::collections::HashSet<Vec<u32>>,
    /// The first population's words, flat (`l` each, oldest symbol first).
    words: Vec<u32>,
    /// Per level, per head length: moves proposed, moves taken, and the
    /// taken moves' squared distances summed, in the level's radius.
    moves: Vec<Vec<(u64, u64, f64)>>,
    /// Per level: distinct points in the population after its sweeps.
    distinct: Vec<usize>,
}

/// **One run.** `n` samples, words of `l` symbols, `sweeps` moves a
/// level, and `stay` more sweeps at the view, each one's population
/// kept: once the population is at the view, a sweep there is `n` more
/// samples of it for `n` words. `m` start points are uploaded to `gpu`.
#[allow(clippy::too_many_arguments)]
fn run(gpu: &mut PlanGpu, prior: &Prior, m: usize, centre: [f64; 2], sched: &Schedule, n: usize, l: usize, sweeps: usize, stay: usize, rng: &mut Lcg, cost: &mut Cost) -> Run {
    let levels = sched.radii.len();
    let mut words: Vec<u32> = (0..n * l).map(|_| prior.draw(rng)).collect();
    let mut start: Vec<u32> = (0..n).map(|_| rng.below(m) as u32).collect();
    let mut pts = eval(gpu, &words, l, &start, cost);
    let mut out = Run {
        shares: Vec::new(),
        share: 1.0,
        pts: Vec::new(),
        stayed: Vec::new(),
        populations: 0,
        frozen: 0.0,
        found: Default::default(),
        words: Vec::new(),
        moves: vec![vec![(0, 0, 0.0); l + 1]; levels],
        distinct: Vec::new(),
    };
    for k in 0..levels {
        let radius = sched.radii[k];
        let alive: Vec<usize> = (0..n).filter(|i| inside(&pts[*i], centre, radius)).collect();
        let share = alive.len() as f64 / n as f64;
        out.shares.push(share);
        out.share *= share;
        if alive.is_empty() {
            return out;
        }
        // Refill: `n` copies drawn from the survivors (multinomial).
        let mut w2 = Vec::with_capacity(n * l);
        let mut s2 = Vec::with_capacity(n);
        let mut p2 = Vec::with_capacity(n);
        for _ in 0..n {
            let i = alive[rng.below(alive.len())];
            w2.extend_from_slice(&words[i * l..(i + 1) * l]);
            s2.push(start[i]);
            p2.push(pts[i]);
        }
        (words, start, pts) = (w2, s2, p2);
        // Move: keep the newest `d` symbols, redraw the older ones and the
        // start from the prior; take it only where it stays in the disc.
        let last = k + 1 == levels;
        let mut moved = vec![false; n];
        for sweep in 0..sweeps + if last { stay } else { 0 } {
            // The view's first population, then one a sweep past it.
            if last && sweep >= sweeps {
                if sweep == sweeps {
                    out.pts = pts.iter().flatten().copied().collect();
                    out.words = words.clone();
                }
                out.stayed.extend(pts.iter().flatten());
                out.populations += 1;
                out.found.extend(words.chunks_exact(l).map(|w| w[l - HEAD.min(l)..].to_vec()));
            }
            let mut prop = words.clone();
            let mut pstart = Vec::with_capacity(n);
            let mut kept = Vec::with_capacity(n);
            for i in 0..n {
                let d = sched.keeps[k][rng.below(sched.keeps[k].len())];
                for s in prop[i * l..(i + 1) * l - d].iter_mut() {
                    *s = prior.draw(rng);
                }
                pstart.push(rng.below(m) as u32);
                kept.push(d);
            }
            let ppts = eval(gpu, &prop, l, &pstart, cost);
            for i in 0..n {
                let d = kept[i];
                out.moves[k][d].0 += 1;
                if inside(&ppts[i], centre, radius) {
                    out.moves[k][d].1 += 1;
                    if let (Some(a), Some(b)) = (pts[i], ppts[i]) {
                        let (dx, dy) = ((a[0] - b[0]) as f64 / radius, (a[1] - b[1]) as f64 / radius);
                        out.moves[k][d].2 += dx * dx + dy * dy;
                    }
                    words[i * l..(i + 1) * l].copy_from_slice(&prop[i * l..(i + 1) * l]);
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
    let mut words_last = Vec::new();
    if out.populations == 0 {
        out.pts = pts.iter().flatten().copied().collect();
        out.words = words;
    } else {
        words_last = words;
    }
    out.stayed.extend(pts.iter().flatten());
    out.populations += 1;
    out.found.extend(out_words_of(&out.words, &words_last, l));
    out
}

/// The heads of the last population (its words, or the first
/// population's where there was no stay).
fn out_words_of(first: &[u32], last: &[u32], l: usize) -> Vec<Vec<u32>> {
    let w = if last.is_empty() { first } else { last };
    w.chunks_exact(l).map(|w| w[l - HEAD.min(l)..].to_vec()).collect()
}

/// How many of a word's newest symbols a run remembers as its head.
const HEAD: usize = 28;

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
                let mut w: Vec<u32> = (0..l.saturating_sub(head.len())).map(|_| prior.draw(rng)).collect();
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
            let words: Vec<u32> = (0..c * l).map(|_| prior.draw(rng)).collect();
            let start: Vec<u32> = (0..c).map(|_| rng.below(m) as u32).collect();
            for (i, p) in eval(gpu, &words, l, &start, cost).iter().enumerate() {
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
const SWEEPS: usize = 4;

/// **One flame at one view**: a pilot for the schedule, `runs` ladders,
/// and the truth (the plan's where a planner takes the flame, brute
/// force where draws are given). Prints the table rows.
fn measure(device: &wgpu::Device, queue: &wgpu::Queue, name: &str, flame: &Flame, set: Setup) -> Option<Verdict> {
    let Setup { zoom, at, n, runs, stay, brute, l, .. } = set;
    let mut rng = Lcg(0x1ADD_E400 ^ (zoom as u64) ^ ((name.len() as u64) << 32) ^ ((at * 1e6) as u64) << 12);
    let prior = Prior::of(flame);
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
    let mut landed: Vec<Vec<u32>> = Vec::new();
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
                let heads: std::collections::HashSet<&[u32]> = rs[..pooled].iter().flat_map(|r| r.found.iter().map(|h| &h[h.len() - d..])).collect();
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
