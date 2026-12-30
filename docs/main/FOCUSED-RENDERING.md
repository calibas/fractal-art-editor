# Focused Rendering

**Overview:** Deep zoom for 2D flames. A **plan** lists the *words* --
sequences of the flame's transforms -- whose images reach the view.
Every sample then runs the ordinary chaos game's free orbit and is
plotted *forced* through a word drawn from the plan, so it lands in
frame at zooms where the plain chaos game lands almost none. The
picture is the unbiased render's: only how fast it arrives changes.

It is **opt-in**, **2D only**, and works for a **narrow range of
flames**: affine IFS, the families the inverse walk can plan, and, on
the desktop, flames neither takes whose words the **ladder** finds by
sampling ([general-deep-zoom.md](../projects/general-deep-zoom.md),
being built: the work in progress and its order are there). The older
coverage items are in the tracker.

| In the UI | In the code and design docs |
| --- | --- |
| Focused Rendering | cylinder targeting (`cylinder_targeting`, `scene::cylinder`) |
| a path | a word: transforms (and arms) in the order the chaos game applies them |
| the Paths panel | the Words panel, sometimes the Pieces panel (`PanelType::Paths`) |

> **Not the escape engine's deep zoom.** Escape-time fractals zoom deep
> by perturbation: a reference orbit computed in fixed point, each
> pixel iterated as a delta from it, and bivariate linear approximation
> to skip iterations (`src/escape/reference.rs`, `fixedpoint.rs`,
> `bla.rs`). That is a different engine and unrelated code; see
> [ESCAPE.md](ESCAPE.md). The only thing the two share is the IFS
> analysis (`scene::ifs_analysis`, `variations::inverse`), which the
> escape engine's IFS distance mode also reads.

**See also:**
- [RENDERER.md](RENDERER.md) — the flame pipeline this sits inside
- [SHADERS.md](SHADERS.md) — template flags and the shader builder
- [BUFFERS.md](BUFFERS.md) — the bindings, including the plan table
- [COLOR.md](COLOR.md) — the PathMap colour mode, which draws through a plan
- [TONE-MAPPING.md](TONE-MAPPING.md) — `sample_density`, Levels, auto exposure
- [VARIATIONS.md](VARIATIONS.md) / [TRANSFORMS.md](TRANSFORMS.md) — what a word is made of
- [EXPORT.md](EXPORT.md) — the tiled exporter, which plans once per export
- [UI.md](UI.md) — the View panel and the panel system

**Design record** (history, measurements, and the open work):
- [deep-zoom-tracker.md](../archive/deep-zoom/deep-zoom-tracker.md) —
  **start here**: status, measurements, agreed order of work
- [flame-deep-zoom.md](../archive/deep-zoom/flame-deep-zoom.md) — the
  stages, and why a forced sample keeps the picture unbiased
- [inversive-targeting.md](../archive/deep-zoom/inversive-targeting.md)
  — the inverse walk and its completeness; family M
- [gpu-cylinder-planning.md](../archive/deep-zoom/gpu-cylinder-planning.md)
  — planning on the GPU, and on the web
- [deep-zoom-precision.md](../archive/deep-zoom/deep-zoom-precision.md)
  — past f32: the replay in offsets
- [forward-bounds.md](../archive/deep-zoom/forward-bounds.md) — bounds
  derived from a variation's WGSL
- [word-editing.md](../archive/deep-zoom/word-editing.md) — trim,
  removals, solo, the Paths panel, PathMap by path
- [ifs-general.md](../archive/deep-zoom/ifs-general.md) — the shared IFS
  machinery (`InverseDef`)
- Superseded: [ifs-measure-by-inverse-walk.md](../archive/projects/ifs-measure-by-inverse-walk.md),
  [ifs-perturbation-delta.md](../archive/projects/ifs-perturbation-delta.md)

**Code locations:**
- [src/scene/cylinder.rs](../../src/scene/cylinder.rs) — `Cylinders`
  (the plan), `NoCylinders` (why not), the forward planner, `pack` /
  `pack_words` (the shader's table), `iteration_scale`
- [src/scene/backward.rs](../../src/scene/backward.rs) — the inverse
  walk; `PlanOptions`, reference orbits for offsets
- [src/scene/plan_gpu.rs](../../src/scene/plan_gpu.rs) — the walk's
  questions answered on the GPU
- [src/scene/word_tree.rs](../../src/scene/word_tree.rs) — trim,
  removals, solo, the Paths panel's tree, PathMap colours
- [src/scene/final_map.rs](../../src/scene/final_map.rs) — final
  transforms pulled back for the walk
- [src/scene/mobius.rs](../../src/scene/mobius.rs) — family M (Möbius flames)
- [src/scene/ladder.rs](../../src/scene/ladder.rs) — the ladder: a view's
  words found by sampling, and the experiments that measured it
- [src/scene/ifs_ball.rs](../../src/scene/ifs_ball.rs),
  [src/variations/bound.rs](../../src/variations/bound.rs),
  [src/variations/derive.rs](../../src/variations/derive.rs) — forward
  bounds: by hand, and derived from WGSL by interval arithmetic
- [src/variations/inverse.rs](../../src/variations/inverse.rs) — the
  inverses the walk uses (`INVERSES`)
- [src/scene/forward_delta.rs](../../src/scene/forward_delta.rs) — the
  CPU's forward difference forms (offsets)
- [shaders/core/main_template.wgsl](../../shaders/core/main_template.wgsl)
  — the forced prefix; [replay.wgsl](../../shaders/core/replay.wgsl),
  [replay_delta.wgsl](../../shaders/core/replay_delta.wgsl);
  [plan_eval.wgsl](../../shaders/core/plan_eval.wgsl),
  [plan_gather.wgsl](../../shaders/core/plan_gather.wgsl),
  [plan_offsets.wgsl](../../shaders/core/plan_offsets.wgsl) (the GPU planner)
- [src/renderer/compute_kernel.rs](../../src/renderer/compute_kernel.rs)
  — `FlameRenderer::sync_cylinders`, the plan job, the standby, `plan_view`
- [src/ui/paths_panel.rs](../../src/ui/paths_panel.rs) — the switch,
  its status line, and the Paths panel
- [src/renderer/density_gates.rs](../../src/renderer/density_gates.rs) —
  comparing renders by density (tests)

---

## What it does, and why

A flame's picture is its **invariant measure** `μ`, which satisfies
`μ = Σ_i p_i (S_i)_* μ`. Unrolled along a complete antichain of words
`A` (a prefix-free set every infinite path passes through once),

```text
μ = Σ_{a ∈ A} p_a · (S_a)_* μ,     p_a = ∏ p(symbol)
```

Restricted to the view `V`, every word whose image misses `V`
contributes nothing. So drawing a word `a` from the words that reach
the view, with probability `p_a / P(A_V)`, applying it to a point
`x ~ μ` from the true chaos game, and plotting `S_a(x)` has expectation
`μ` restricted to the view -- **exactly**, for any set of words built
this way. A loose plan admits words whose image misses the view; their
samples land outside the frame and are discarded. That costs
efficiency, never correctness.

The plain chaos game's share of a small view falls off polynomially
with the zoom. A forced sample costs the word's length, which grows
like `log(1/zoom)`. `Cylinders::speedup` is the ratio,
`1 / (mass · (depth + 1))`, and it grows without bound as the view
shrinks.

**One sample:**

1. The thread's free orbit steps as the ordinary chaos game does. It is
   the persistent orbit ([RENDERER.md](RENDERER.md)), so its point is a
   sample of `μ`.
2. At plot time a word is drawn from the plan by its cumulative
   probability (`ct_pick`).
3. The word is applied to the orbit's point -- one composed matrix, or
   a replay of its symbols (below) -- and the colour coordinate is
   carried through the word's colour fold.
4. The forced point goes through the rest of the plot path as any
   point does: the final transforms, the depth effects, the deposit.
5. The free orbit's point and colour are restored, and it carries on.
   The forced prefix draws from its own RNG stream (`ct_rng`), so it
   never disturbs the free orbit.

### Choosing the planner, and what a plan may take

Both are the flame's, saved with it and set in the Paths panel
([plan-controls.md](../archive/projects/plan-controls.md)).

**`cylinder_planner`** (`PlanChoice`): Auto is the planners in their
order. Forward, Inverse walk and Sampling are that planner or its
refusal with the choice named (`NoCylinders::Chosen`) -- never another
in its place. The forward search refuses a flame with arms or finals;
the walk, chosen, also reads a flame without arms (the analysis leaves
those to the forward search otherwise) and still refuses xaos and
post-symmetry; sampling refuses a flame the ladder does not take, and
where there is no GPU planner (the web).

**`cylinder_completeness`** (Draft, Normal, Thorough) sets what a plan
may take, **counted in what the planner does** (`cylinder::Work`):

| | Draft | Normal | Thorough |
|---|---|---|---|
| the walk: points pulled back | 4.2 million | 67 million | 268 million |
| the forward search: nodes expanded | 65,536 | 1,048,576 | 4,194,304 |
| sampling: runs | 8 | 24 | 96 |
| sampling stops when it estimates it misses under | 0.2% | 0.02% | 0.002% |
| sampling refuses a plan estimated to miss over | 2% | 1% | 0.2% |

It was a time (20 s), which made a plan the machine's -- and for the
ladder the picture too, since its plan lacked words by how slow the
machine was. Counted, the same flame and view give the same plan
anywhere; the clock only cancels a plan when the view moves on. A plan
stopped at its limit is marked (`capped`) and the panel says so. The
walk's largest plan in the corpus pulls back 10.5 million points
(`what_plans_take_in_nodes`), so Normal is a net, not a cut.

**On this machine** (`SystemSettings::focused`, the Rendering panel's
Deep Zoom section): how far beyond the view a plan in reserve reaches
(2 radii), whether a wide plan is kept ahead of the view, how long the
view rests before its exact plan is made (3 s), whether the render gives
way to planning, whether a plan learns its draw rates from the render,
the heaviest a sample may be (20: the planners' own rates; 1: even),
whether a plan replaced keeps the picture, and whether a video's frames
share a plan and draw to even grain through it. None changes a finished
picture but the heaviest sample's cap, by what it withholds.

**A run of a video's frames shares a plan**
([video-plans.md](../archive/projects/video-plans.md); `VideoPlans`, on by
default). `scene::runs::schedule` groups consecutive frames whose views
one disc holds within the plan margin of the smallest, from the views
alone; `FlameRenderer::set_plan_disc` makes `load_config` plan for that
disc once and draw every frame of the run through it. A composed plan is
each frame's own. A frame through a shared plan lands fewer of its
samples, by the area of its view in the plan's disc, so it draws that
many times more (`RenderJob::run_budget`): it lands what its own plan
would have, and the grain does not breathe through a run.

**Past f32, a plan the walk did not make** is carried as the walk's are,
by references ([carried.rs](../../src/scene/carried.rs)): a transform as
its affines about a weighted sum of variations, each variation's forward
difference derived from its Rhai twin
([derived.rs](../../src/variations/derived.rs); 377 of the registry's
647 derive one). Carried: a flame every drawn transform of which sums
variations that draw nothing, keep no state and do not write the colour,
with no final, linked transform or post-symmetry. Such a plan's rows are
kernel 10, a sum of derived differences, spliced into the shader only
then (`cylinder_derived`). The forward planner's plans go as deep as it
plans (an affine flame under xaos: 0.013 px at 1e12). The ladder climbs
in offsets too: a level under 1.28e-4 of the plane's reach tests its
samples from references made of its own population
([ladder.rs](../../src/scene/ladder.rs), `Deep`;
`ladder_offsets.wgsl`), so it plans a carried flame to about 1e12, where
f64 ends -- in 2 to 7 s at 1e8 to 1e12 on the test flames, longer where
the plan is many long words. A flame that is not carried is still
refused past 2e6 (`SampledTooDeep`).

**Under post-symmetry** each sample is plotted several times, turned or
mirrored ([copies.rs](../../src/scene/copies.rs)). A plan holds the words
some copy of whose image reaches the view, and the kernel plots a forced
sample through every copy as it plots any. Such a plan is always
replayed, in the world's coordinates (so to f32).

**Under xaos** the game draws a transform by the one before it, so a
word's chance depends on the transform `s` the free orbit last took. A
plan gives a word the probability it has with its first symbol drawn by
weight alone ([chain.rs](../../src/scene/chain.rs)), and each forced
sample deposits `P(first | s) / u(first)` (`ct_xaos_ratio`): the ratio of
the first symbol's chance after `s` to its chance by weight. An xaos plan
is always replayed. The inverse walk and family M do not plan xaos flames;
the forward planner and the ladder do.

**Hidden transforms.** The game goes through a transform of opacity 0 and
plots nothing there; so a plan holds only the words whose *last* transform
shows, each at its probability times that transform's opacity
(`Flame::shown`, which also hides what a solo hides), and the kernel plots
every forced sample without a draw of its own. Until 2026-12-30 it drew
against the *free orbit's* transform's opacity, which says nothing of the
point plotted: a flame most of whose transforms are hidden kept only the
words that could follow a visible one.

**Copies that are undone** (`Chain::folded`). A tiling is often made of a
few hidden shapes and, beside them, pairs of transforms joined by xaos: one
that turns the point into its place in the picture and shows it, and a
hidden one after it that turns it back. A turn shrinks nothing, so the
forward planner refused such a flame, and the ladder met every word again
with any number of pairs in it. A pair whose maps undo each other to 1e-6,
affine, both leaving the colour alone (`color_speed` 1), the copy followed
by its way back only and the way back hidden and reached from nowhere else,
is now a step of nothing: the chain is summed over any number of them, the
shapes alone have to shrink, and a copy is a word's last symbol or none of
it. The user's Penrose tiling -- 5 shapes, 10 copies, 10 ways back -- plans
at once, at any zoom, where the ladder took 8 to 17 seconds and refused it
by 3,000.

**A plan learns its rates from the render**
([plan-reuse.md](../archive/projects/plan-reuse.md), part D; the desktop app). A
plan holds every word that reaches the view's disc, and most of what it
draws misses the frame: measured on Julian Disc, a tight plan landed 11%
to 24% of its samples and a wide one 3% to 6%, over half the probability
in words that landed nothing. Under `CYLINDER_RATES` the kernel counts
each word's landings; the renderer reads the counts and draws each word
by what they show (`Rates::learn`), in place of any draw rate the plan
set itself, never multiplied with it:

- a word that lands, whose light matters: at the root of its landing
  share, no less than one over the heaviest sample;
- a word that has landed nothing yet: no more often than the plan drew
  it;
- a word whose light is negligible (those under two thousandths of the
  picture's together, each counted at its upper bound;
  `cylinder::NEGLIGIBLE_LIGHT`): at the root of what its draws have
  shown, ever less often as it lands nothing.

On Julian Disc at 3,000 that lands 2.9 times the samples for a tight
plan and 6.0 for a wide one; on a Grand Julian at 4.5 million, whose
plan has four words with nearly all of its probability that land
nothing, 0.17 to 0.21 of the samples where the plan as made lands
0.017.

**The heaviest sample** (`FocusedSettings::heaviest`, 20 by default: the
planners' own rates; `Cylinders::evened`). A word drawn at a rate under
one deposits one over it, and the part of the picture it carries is made
of fewer, heavier hits: the same light, grainier until it has had that
many times the samples -- a picture stopped at its iteration limit shows
it as a patch of another shade
([plan-reuse.md](../archive/projects/plan-reuse.md), *The wedge again*). Lower,
a word that lands is drawn at no less than one over it: at 1, its
probability, the grain even and fewer samples landing (1.1 times the
plan as made on Julian Disc, against 2.9 and 6.0).

**It is also the most any sample deposits** (`Cylinders::heaviest`): a
word whose light is negligible or not measured is drawn rarely and its
deposit is HELD to the setting, where a long probe's word once deposited
1,448. That withholds light, by a bound and reported
(`FlameRenderer::rate_held`: 0.0008% on the view it was reported on).

**A forced sample's weight is not always one**: a word drawn off its
probability deposits `1 / draw`, a word at a learned rate one over the
rate, and under xaos the ratio above. Every deposit is rounded to whole
hundredths by chance, a forced sample's as a plain one's (`deposit`;
[COLOR.md](COLOR.md)), so its mean is its weight times the sample,
colour and all. (Before the plain render rounded so, 2026-12-16, a
forced sample had its own rounding, `ct_round`, matched to the plain
render's truncation: truncating the product dimmed a sample weighing
0.2258 by 2.6%, and rounding the scale and truncating the channels
under it made the colour depend on the weight -- a dark palette drew
teal under heavy words and blue under the others.)

---

## Brightness

A forced sample's true weight is `P(A_V)`, the plan's **mass** -- the
share of the measure the view holds. Deposited directly it would be
lost to the u32 histogram's quantisation (at a zoom of 2^20 it is about
2.6e-9). So each forced sample deposits **one**, and the tone map is
told the render did `N / P(A_V)` iterations instead of `N`.

| Piece | What it does |
| --- | --- |
| `Cylinders::iteration_scale` | `1 / (mass · draw_scale)`: the factor the tone map's sample count is multiplied by (`FlameRenderer::refresh_sample_density`; the tiled exporter uses the same expression) |
| `Cylinder::draw` | A word drawn off its probability -- `prob · draw` -- deposits `1 / draw` per sample, so the picture is unchanged and fewer samples go where few land |
| `Cylinders::draw_scale` | The probability-weighted mean draw rate `S`. It is 1 when every word is drawn at its probability, or when the replay table has no room for the per-word weights (`weights_fit`) |
| `levels_density` | Levels measures against the frame's *real* mean, `sample_density / iteration_scale`, written beside it from the same expression |
| `Cylinders::levels_mean` | What that mean is multiplied by so that both renders count it alike: the plain one counts hidden transforms' samples too, and under xaos a forced sample deposits other than 1 on average. 1 for an opaque flame without xaos |

Two consequences:

- **Editing keeps brightness.** Trim, removals and solo take a subset of
  the plan's words and recompute its mass (`word_tree::subset`), so
  what remains is as bright as it was.
- **A whole plan in place of a whole plan keeps the picture.** The
  buffer counts each dispatch at what it stood for -- its samples times
  the scale of the plan it was drawn with (`equivalent_in_buffer`) -- so
  the standby's samples stay good when the tight plan lands
  ([plan-reuse.md](../archive/projects/plan-reuse.md), part A; this was
  considered and dropped as tracker P7, and is measured there against
  that entry's reasons). A proving planner's plan on the way is a whole
  plan too, and keeps it. The picture still restarts
  (`FlameRenderer::take_picture_restart`) where the buffer holds part of
  a view -- a sampled planner's plan on the way, an older view's plan --
  where the shader changes, where no plan is drawn after, under PathMap
  and under auto exposure.

**Auto exposure** (`FractalConfig::auto_exposure`, the Rendering panel's
Deep Zoom section) is a separate switch. It counts plot attempts and
in-frame landings in the shader (`FRAME_COVERAGE`) and scales the
tone map's count by the measured coverage, so a deep *untargeted* view
does not fade. For a targeted render the two factors cancel: every
forced sample lands in frame, so its coverage is 1. In the app the
coverage is an exponential moving average; the tiled exporter reads
the counters with each dispatch.

---

## Which flames it works for

`Cylinders::plan` refuses some flames before any planner runs, and each
planner refuses others. Every refusal is a `NoCylinders` value, and the
status line prints it.

**Refused before planning** (`Cylinders::plannable`):

| `NoCylinders` | Why |
| --- | --- |
| `Empty` | No transforms, or every weight is zero |
| `Xaos` | Xaos lets nothing follow one of the flame's transforms (the game then takes transform 0 whatever its weight). Any other xaos is planned (below) |
| `PostSymmetry` | The flame has post-symmetry and is the inverse walk's, which pulls one disc back; the forward planner and the ladder plan such a flame (below) |

**Not planned at all:** 3D. The planners ask whether a word's image
meets a disc in the plane; in 3D what reaches the frame depends on the
camera and on `z`. The renderer reports `TargetingState::NotPlanar`, and
`visibility::Control::FocusedRendering` greys the switch. A `.flame`
import loads in 3D by design, so it must be switched to 2D first.

**The planners**, chosen per flame:

| Planner | Takes | Where |
| --- | --- | --- |
| Forward, composed | Every transform affine. A word composes to one 2×2 and a translation on the CPU | `Cylinders::plan_inner`, `pack` |
| Forward, bounded | Transforms that are not affine but have a forward bound: a disc that contains the image of a disc. The kernel replays the word | `plan_inner`, `ifs_ball::Bounder`, `pack_words` |
| Inverse walk | A flame with an **armed** variation (one whose draw picks among several images), or with final or linked transforms. The only planner for those | `backward.rs` |
| Family M | Möbius flames: similarities with `linear` and `spherical` (the Schottky flames). Cylinders are keyed by composed map, not by word | `Cylinders::plan_mobius`, `mobius.rs`; gated by `mobius::ENABLED` |
| The ladder | A flame the three above refuse for want of a bound, an invariant ball or contraction, whose maps are deterministic given a symbol (no draws but a variation's arm; no finals or linked transforms). Desktop, with the GPU planner; to the kernel's f32 | `scene::ladder`, tried last by `Cylinders::plan_inner` |

**The forward planner** pushes an invariant disc through each word and
keeps the words whose image meets the view, breadth first. It needs:

- an origin-centred disc every map sends into itself
  (`NoInvariantBall`);
- every map to shrink that disc (`NotContractive`);
- a bound for every active variation (`Unbounded`, naming the
  transform and the variation);
- at most `MAX_WORDS` (4096) words (`TooManyWords`), and at most
  `MAX_DEPTH` (96) symbols a word. A word that reaches the depth cap is
  kept as it is, which is sound;
- some word to reach the view (`ViewIsEmpty`).

**The forward search has a limit of work, as the inverse walk has**
(`PlanOptions::work`: nodes expanded, counted -- see *Choosing the
planner, and what a plan may take* below; on the web, where it plans on
the page's thread, it is also cut after 1.5 s). Past it, every word not
yet expanded is kept as it stands, as the depth cap keeps its frontier:
the plan is complete and says so (`Cylinders::capped`), its unexpanded
words larger than the view and so less efficient. It is checked between
words and not before the first level; a frontier the table cannot hold
is still `TooManyWords`; a cancel (the view has moved on) stops it.
Measured on `jac_asn`, whose bound is a loop: it used to search 47 s to
refuse with too many words, and now plans inside its limit
([rhai-one-form.md](../archive/projects/rhai-one-form.md), where the
limit was a time).

Forward bounds come from three places (`ifs_ball::derived`). Five are
written by hand (`bound::BOUNDS`: `spherical`, `bubble`, `julian`,
`pre_blur`, `blur`) and come first. Any other is derived by interval
arithmetic, retried once on a subdivided input before refusing:

- a **built-in's on the desktop**, from its shipped WGSL over naga IR
  (`variations::derive`);
- a **Rhai variation's**, from its own code (`variations::rhai_bound`,
  the same rules over `lang::ir`), on every platform; on the desktop its
  compiled WGSL is the fallback where that refuses;
- a **built-in's on the web**, which has no WGSL front end, from its
  twin's code: 640 of the 647 have one. The 7 without are unbounded
  there.

Both evaluators share `variations::interval`. Over the twins the tree's
bound is the WGSL's at the median and within 6% at the 99th percentile
([rhai-one-form.md](../archive/projects/rhai-one-form.md), step 2).

**The inverse walk** pulls the view back through the maps' inverses,
guided by an indexed sample of the attractor, instead of pushing a disc
forward. It plans flames whose dominant maps *expand* over the
attractor, where no forward bound can contract. It needs every
transform readable as maps it can invert:

- **Armed variations** (`bound::ARMED`): `julian` and `juliascope`. Each
  arm (branch of the draw) is its own symbol, packed as
  `transform | arm << 8` (`cylinder::sym_of`), at most `MAX_ARMS` (64)
  per variation.
- **Kernels with inverses** (`variations::inverse::INVERSES`): the
  affine roles, then `julia`, `julian`, `spherical`, `bubble`,
  `hemisphere`, `disc`, `blob`, and the walk-only `elliptic`, `splits`,
  `cylinder` and `juliascope`.
- **A Rhai variation with its own inverse** (`fn inverse`;
  [rhai-planners.md](../archive/projects/rhai-planners.md), Part C): its arms
  read off its forward map, each named by a draw on a grid of 256
  (`user_inverse::UserKernel::arms`), which a replay build forces
  (`bound::force_arms`); one that draws makes the flame the walk's.
  Its offset replay runs through a forward difference derived from its
  body (`lang::delta::variation_difference`), kernel 9 of the rows,
  spliced per flame (`forward_delta::replay_delta_wgsl`).
- **Blurs**: a `pre_blur` that is its transform's only pre-phase
  variation, and a transform whose one variation ignores its input (a
  free blur).
- **Final transforms** that are affine, or `bipolar` between the
  affine and post-affine, one `bipolar` at most (`final_map.rs`). The
  walk plans in the attractor's own space, through the finals.
- **Linked transforms** are refused, with the reason, as are final
  transforms attached to some transforms and not others.

A flame the walk refuses is refused outright (`Unbounded`, "the inverse
walk cannot plan this flame: ..."). The forward planner is not tried in
its place.

**The ladder** ([general-deep-zoom.md](../projects/general-deep-zoom.md))
proves nothing about a flame: it finds the words that reach a view by
sampling, with the render's own forward maps (`PlanGpu::endpoints`). A
sample is a word of 32 symbols applied to a point of the measure; a
population of 8,192 is held to discs halving down to the view, each
sample moved by redrawing its oldest symbols and kept only where it
stays in the disc. The words the samples at the view end with, cut to
one length, are the plan, each with its exact probability, drawn by the
replay arm as any plan's. Several runs are pooled until the plan's head
is long enough to waste few samples and the light its words are
estimated to miss (`Cylinders::unfound`: the share of each run's samples
whose word no other run found) is under 0.02%; it hands over plans on
the way as the walk does. It refuses a view where no sample arrives or no
head pins one (`SampledNothing`: off the attractor, or a flame that does
not contract on average), and a view past f32 (`SampledTooDeep`).
`Cylinders::sampled` says whether a flame is the ladder's, which is what
makes the app plan it in the background. Its plan is not proven
complete: the status line gives the estimate.

**Family M** walks probability increments to maps rather than words,
because a Möbius flame's alphabet holds each generator and its inverse.
Its budget is `MOBIUS_TIME_BUDGET` (1 s) and `MAX_NODES`; what it cannot
follow is charged to `Cylinders::lost` and shown.

**Not declined, but wrong:** see [Known gaps](#known-gaps-and-open-work)
for Speed colour mode and variations that hide points.

---

## The plan

`Cylinders` is the plan; each `Cylinder` is one word.

| `Cylinder` field | Meaning |
| --- | --- |
| `word` | Symbols in the order the chaos game applies them, oldest first |
| `prob` | `p_a`, the word's true probability |
| `eff` | The share of its forced samples that land in the view, from the walk's replays; 1 where the planner does not measure it |
| `draw` | How often it is drawn relative to its probability (see Brightness) |
| `cond` | A blur drawn where it lands: the blur's draw restricted to what the rest of the word sends into the view |
| `seeds` | Points the walk found landing in the view, where reference orbits start |

| `Cylinders` field | Meaning |
| --- | --- |
| `mass` | `P(A_V)`, the sum of the kept words' probabilities |
| `lost` | Measure the planner could not account for. Zero for every flame that targets normally; non-zero, the status line says "MISSING" with the percentage |
| `sampling_leak` | Attractor a sampled cover never covered (family M) |
| `unfound` | The share of the VIEW's light a sampled plan's words are estimated to miss (the ladder). Zero from the planners that prove their plans; non-zero, the status line says how much |
| `efficiency` | Probability-weighted share of forced samples landing in frame. Below 1 is waste, not error |
| `capped` | The plan stopped at its limit of work (`PlanOptions::work`): the walk forced its frontier and the forward search kept its own -- complete, less efficient; the ladder stopped at its runs short of what it was looking for (`unfound` says by how much) |
| `composable` | Every map affine: one matrix a word |
| `view_centre` | The view it was made for; packing is relative to it |
| `refs`, `offset_rows`, `final_rows` | Reference orbits and map rows for the replay in offsets |

**Budgets.** A plan's limit is work, not time (below). The walk stops
when it has pulled back `Work::points` points; hitting it **forces the
frontier as it stands**: the plan is complete, only less efficient. Its
words are replayed into a table of at most
`TABLE_FLOATS` (2^25 floats, 128 MiB, one storage binding); the walk
forces its frontier early rather than make words no table could hold
(`FRONTIER_FLOATS`).

**The GPU planner.** Most of the walk's time is one question: apply a
word to sample points and say which land in the view. `plan_gpu.rs`
answers it in batches with the flame's own WGSL plus
`plan_eval.wgsl`, and does the candidate gathers there too
(`plan_gather.wgsl`). The replay is `ct_apply_symbol` in `replay.wgsl`,
**the same function the render's replay arm calls**, so the planner and
the picture cannot disagree about where a word sends a point.

- The planner's arithmetic is absolute f32. Below `GPU_PLAN_RADIUS`
  (2e-6, relative to the view centre's distance from the origin)
  `Backward::gpu_resolves` says no. Then, on the desktop, the CPU checks
  in f64 and the GPU runs the replays in offsets (`plan_offsets.wgsl`);
  on the web the CPU plans.
- Background plans use the GPU by default. `FAE_PLAN_CPU` set in the
  environment plans on the CPU instead (desktop).

---

## The shader

Four template flags, all off unless a plan is drawn. With targeting
off the WGSL is byte-identical to a build without the feature
(`cylinder_targeting_off_is_byte_identical`). Entering or leaving
targeting, or changing arm, is a shader change: `sync_cylinders`
returns `true`, and the caller follows with a full `load_config`.

| Flag | When | What it adds |
| --- | --- | --- |
| `CYLINDER_TARGETING` | A plan is drawn | The table at `@binding(15)`, the word draw, the forced prefix |
| `CYLINDER_REPLAY` | The plan is not `composable` | The symbol walk instead of one matrix; `replay.wgsl` |
| `CYLINDER_RELATIVE` | Packing relative to the view is safe (below) | `world_to_pixel` stops subtracting the pan: the point arrives as an offset from the view centre |
| `CYLINDER_OFFSETS` | Replay with reference orbits | The deep steps as offsets (`replay_delta.wgsl`) |
| `CYLINDER_COLOUR` | Replay, and a variation of the flame writes colour (`Cylinders::carries_colour`) | The colour carried through the word (`ct_apply_symbol_coloured`) |
| `CYLINDER_RATES` | Replay, and the plan learns its rates (`FlameRenderer::set_rate_learning`) | A counter a word of the samples landing in the frame; words picked from the table's run of chances. Brings `FRAME_COVERAGE` |

PathMap adds `PATH_TRACKING` (the per-pixel path id and the Origin
styles), and auto exposure `FRAME_COVERAGE`.

**The composed arm.** Every map is affine, so `pack` folds each word
into one affine map on the CPU, 12 floats a word: the 2×2 and its
translation, the colour fold `H, G`, the cumulative probability, and the
word count in word 0's spare float (`COUNT_AT`). Forcing a word of any
length costs one matrix multiply.

**The replay arm.** `pack_words` writes an eight-float header (stride,
count, where the map rows and reference blocks start, the shift, the
weights, the finals), then one record a word: `[cdf, H, G, len, sym0,
sym1, ...]`, at a uniform stride set by the longest word.

- `ct_apply_symbol` runs each symbol's transform exactly as the chaos
  game does: affine, variations, post-affine. For an armed symbol it
  sets `ct_forced_arm`, and the armed variation's draw -- wrapped by
  the shader builder under `CYLINDER_REPLAY` only (`ArmedDef::forced`)
  -- takes that arm.
- **One word per 32 threads.** Samples in a group of 32 share a draw
  (a hash of the group and the iteration), so a warp walks one word.
  Each sample still draws with the plan's probability.
- A blur drawn where it lands (`cond`) is a negative weight naming its
  block; the sample starts from a point of the restricted draw.

**A colour a variation writes** (`WritesColor`, `WritesRgb`) is no fold:
such a flame used to be refused (`ColourNotAffine`). Its plan is replayed,
never composed, and each replayed symbol runs the iteration's own colour
flow -- the base, the register the variations write, the direct-colour
blend -- on the sample's colour (`ct_apply_symbol_coloured`); the plot
takes an RGB the word's last symbol wrote, and that transform's direct
colour. The packed fold is then the identity (`pack_words_carried`), which
PathMap's recolouring still overrides. Every step of such a word is
absolute: an offset step runs a map's difference form, which has no colour
in it, so these flames resolve to f32 (`relative_is_safe_for`).

**The colour fold.** flam3's colour rule, `c ← c·h + g` per transform,
is affine in `c`, so a whole word is `c ← c·H + G`. The composed and
replayed arms both apply the CPU's `H, G`, so the colour is exact
whatever the position map does.

**Precision.** A forced sample in absolute f32 world coordinates snaps
to f32's grid once its spacing is a sizeable fraction of a pixel, and
pixel columns get unequal shares of it: stripes.

- **Relative** (`CYLINDER_RELATIVE`). The composed arm's translations
  are packed with the view centre subtracted in f64, so the point
  arrives already relative to the view. The replay arm does the same
  where its plan carries references. `relative_is_safe_for` turns it
  off for post-symmetry, an active analytic blur, and finals the plan
  did not carry into its offsets; the picture is the same, it only stops
  resolving sooner.
- **Offsets** (`CYLINDER_OFFSETS`). The CPU runs reference orbits in
  f64 (`Backward::reference_chains`). A word replays in absolute f32 up
  to step `m` -- the last step whose f32 error, carried through the
  rest of the word, stays within `PLOT_TOLERANCE` (a twentieth of a
  pixel on a 4K frame) -- then carries the sample as an offset from a
  reference through each map's forward difference form. The forms are `replay_delta.wgsl`, held to
  the CPU's (`forward_delta.rs`) by
  `the_shader_forward_forms_are_the_cpu_ones`. A chain holds its
  first reference as the world's point, which the sample's offset is
  taken from, and every later one **in its step's kernel frame**
  (`cylinder::framed`: `pre · z + t`, formed in f64). Formed in the
  shader from an f32 base, that point's distance from a root's branch
  cut was wrong by an f32 ulp of the point, differently for every word,
  and the samples within it of the cut were sent an arm away: a dark
  line along the cut's image, a pixel wide at 4.5e6
  (`what_lands_beside_a_seam` measures it). Final transforms run in
  offsets too (`FinalMap::rows`). The table's shift -- the plan's
  centre less the view's, formed in f64 -- is rewritten every frame, so
  a plan still drawing after a pan stays where it belongs.

---

## In the app

`FlameRenderer::sync_cylinders` runs every frame for a flame, not only
while iterating, so a plan made in the background is picked up even
when the render it restarts had finished. The plan is keyed by the
view (zoom, pan, size), the flame (`flame_key`: only live variations),
the removals, whether a plan is kept where it does not pay, the opened
paths, and PathMap's minimum word length.

**Inline or in the background.** The forward planners cost well under a
millisecond and plan inline, every frame the key changes. A flame the
inverse walk or family M plans (armed, with finals or linked
transforms, or Möbius) waits for the view to hold still for 250 ms
(`targeting_settle_delay`), then plans in the background:

| | Desktop | Web |
| --- | --- | --- |
| Runs on | A worker thread (`cylinder-plan`), cancelled when the view moves on | A future polled each frame for `WEB_PLAN_SLICE` (6 ms) or until it waits on the GPU |
| While it runs | The plan on screen keeps drawing; the status line shows the time | Same |

**Plans on the way** (tracker P8). From `PLAN_ON_THE_WAY` (250 ms), and
at each doubling of the time since, a tight plan hands over a complete
plan of what it has so far: the words kept and the frontier forced. One
is shown only where nothing on screen covers the view (a long pan, a
first plan, a zoom past the standby) or what is shown is an earlier
plan on the way. The final plan is the plan made without them, word for
word.

**The standby** (`STANDBY_MARGIN` = 2). Once a tight plan lands, a second
plan is made for a disc of twice the view's radius and held. When the
view leaves the plan on screen but stays inside the standby's disc -- a
pan of up to one view radius, a zoom out of up to 2× -- the standby is
swapped in on that frame. A plan for the view itself is never made with
a margin: that would cost the picture you stop on its efficiency.

**A move a wide plan covers starts no tight plan at once**
([plan-reuse.md](../archive/projects/plan-reuse.md), part B). While a plan made
for a disc up to 2.5 times the view's radius draws all of the view, the
tight plan waits until the view has been still for `TIGHTEN_AFTER` (3 s),
and replaces the wide one without a restart. Meanwhile, if neither the
plan on screen nor a standby has room left around the view (the view
inside three quarters of its radius, `WIDE_ROOM`), the next wide plan is
made around the view, before the one on screen is left.

**The governor cap** (tracker P10). The planner submits to the render's
own GPU queue, so each of its round trips waits behind the dispatch
queued ahead of it. While a plan the view waits for is made -- a tight
plan, or a wide plan made ahead of the view
(`FlameRenderer::plan_caps_the_render`) -- the dispatch is capped at the
shortest dispatch length (`Batch::while_planning`, and `Batch::fixed`
with the governor switched off) and the governor holds rather than
reading the planner's work as the render's cost. A standby made behind a
tight plan is not capped.

**Auto, Always, kept.** In Auto the renderer declines a plan where
`speedup ≤ 1` (`TargetingState::NotWorthIt`): zoomed out, the ordinary
chaos game already lands its samples in frame. A plan is kept anyway
(`keeps_plan`) with Always (`cylinder_always`), with a trim or a
removal, and in PathMap colour mode.

**The zoom cap.** View controls clamp the zoom at
`FractalConfig::max_view_zoom`: 10,000 normally, 1e30 with targeting on.

**The status line** (`paths_panel::focused_rendering`, in the Rendering
panel's Deep Zoom section and at the top of the Paths panel) prints the
`TargetingState`:

| State | Shown as |
| --- | --- |
| `Off` | Not running |
| `NotPlanar` | 2D only |
| `Declined(NoCylinders)` | Not available, and why |
| `NotWorthIt { speedup }` | Not used at this zoom |
| `Active { words, depth, speedup, lost }` | Running, with the plan's size; a separate clause if `lost > 0` |

---

## Headless renders and export

`FlameRenderer` plans inline unless background planning is switched on,
which only the app does. So `render_with` -- CLI export, thumbnails,
video -- plans in `load_config`, and its first sample already uses the
plan.

The tiled exporter (`HighResExporter`) renders the whole image from one
stream of dispatches and only scatters the samples per tile, so it has
**one view to plan** however it is tiled. `compute_kernel::plan_view`
makes the renderer's decisions once -- removals, PathMap's minimum word
length, the not-worth-it test, trim -- and returns the table, the
shader flags and the iteration scale. Gate:
`a_targeted_export_is_the_targeted_render`.

What `plan_view` leaves out is what the app adds for its panels: opened
paths, solo, and PathMap's per-path colours.

---

## Editing the picture by its paths

A word is exactly one piece of the picture, so removing a word removes
that piece and nothing else. The **Paths panel** (`PanelType::Paths`,
[src/ui/paths_panel.rs](../../src/ui/paths_panel.rs)) shows the plan as
a tree (`word_tree::Tree`), grouped by last-applied maps -- depth 1 by
the last map, depth 2 by the last two -- each branch with its share of
the view (`prob · eff`).

| Control | Config | What it does |
| --- | --- | --- |
| Off / Auto / Always | `cylinder_targeting`, `cylinder_always` | The switch, one undo point |
| Trim | `cylinder_trim` (0 = off) | Drops branches whose share is under this times their largest sibling's, within `cylinder_trim_levels` (default 2) levels of the view. Removes real parts of the picture, on purpose, for slivers that flicker in an animation. Retrims without replanning |
| Remove | `word_removals` | A pattern of maps matched against a word's last-applied maps. The walk makes no word ending with one, and refines a word that holds one |
| Restore | `word_removals` | Takes a pattern off the list |
| Solo (held) | none | Draws one branch alone, restarting the picture |
| Opening a path | none | Splits that word in the plan (`FlameRenderer::request_split`, at most 256 a flame, forgotten when the flame changes) |

A removal is stored as text, maps in the order the chaos game applies
them, the map nearest the view last: `"t1a1 t1a0"` is transform 1 arm 1,
then transform 1 arm 0 (`word_tree::parse_pattern`; 0-based, where the
panel labels the same path `T2·2 > T2·1`). Removals are drawn only
where a plan is: with Focused Rendering on, in 2D.

**PathMap** colours each part of the picture by its path, so it needs a
plan: with Focused Rendering off, or in 3D, it is the palette, bit for
bit. The Path, Path (distinct) and Depth styles colour each word on the
CPU (`word_tree::path_colours`) and pack the colour as the word's fold
with `H = 0` (`word_tree::recolour`), so the kernel needs no change. The
Origin styles read the point each sample started from, in the shader.
A path style reads `path_map_level` maps (default 2), so the planner
splits every shorter word (`PlanOptions::min_len`). Right-clicking the
viewport in PathMap shows the pixel's path and offers to remove it at
several lengths. See [COLOR.md](COLOR.md) for the styles.

---

## Related mechanisms

- **Auto exposure** -- see Brightness above.
- **Importance-sampled selection** (stage 1 of
  [flame-deep-zoom.md](../archive/deep-zoom/flame-deep-zoom.md);
  `FractalConfig::importance`, [src/scene/importance.rs](../../src/scene/importance.rs),
  the `IMPORTANCE_SAMPLING` flag). Biased transform selection with a
  windowed likelihood-ratio correction. A config-only mechanism: it has
  no `ConfigPath` and no UI.

---

## Testing

**Compare pictures by density, not by the tone map.** A tone map lifts
faint light and darkens sparse light, so of two renders of the same
measure the sparser reads darker -- and an untargeted reference is
sparse exactly in a deep view's faint regions. The gates read the
accumulator instead:

- `FlameRenderer::read_density_blocking`: each pixel's weighted count
  per equivalent iteration of the unbiased chaos game (the count over
  `samples_in_buffer · cylinder_iteration_scale`).
- `density_gates::replicated_blocks`: independent replicates summed in
  16×16 blocks, so each block has a mean and a standard error.
- `density_gates::compare_blocks`: two renders compared per block in
  standard errors, and pooled in dense, middle and faint tiers.

| Gate | Holds |
| --- | --- |
| `cylinder_targeting_off_is_byte_identical` | Off is the shader without the feature |
| `a_targeted_grand_julian_render_is_the_untargeted_render` | An armed flame targeted against the plain render |
| `a_plan_on_the_way_draws_the_same_picture` | Plans on the way against the landed plan, by density |
| `a_targeted_export_is_the_targeted_render` | The tiled exporter against `FlameRenderer` |
| `the_offset_replay_holds_per_sample` | The offset replay against f64, per sample |
| `the_shader_forward_forms_are_the_cpu_ones` | `replay_delta.wgsl` against `forward_delta.rs` |
| `bounds_contain_the_real_wgsl` | Every forward bound contains the shipped shader's output |
| `every_working_flame_loses_nothing` | `lost` stays zero |
| `pathmap_colours_by_path` | PathMap styles; off equals the palette |
| `a_dispatch_while_planning_is_short` | The governor cap's shape |
| `a_ladder_planned_render_is_the_untargeted_render` | A render through the ladder's plan against the plain render, by density |
| `a_planned_render_keeps_a_colour_its_variations_write` | A colour-writing flame through a plan against the plain render, by each channel's light |
| `the_app_plans_a_sampled_flame_in_the_background` | A sampled flame's plan lands without a frame waiting on it |
| `a_plan_replaced_mid_picture_keeps_the_picture` | A wide plan then the tight one, nothing restarted, against the tight plan throughout: by density, and the tone-mapped picture with Levels on |
| `a_plan_learns_its_rates_from_the_render` | A plan drawn with rates learned from the render against the plan as made, by density; and the share of samples landing |
| `a_plan_on_the_way_keeps_the_picture` | A plan on the way then the landed plan, nothing restarted, against the landed plan throughout, by density |
| `a_moved_view_starts_its_rates_again` | Rates learned of one view are not drawn with at another |
| `a_runs_frame_is_its_own_plans_frame` | A frame drawn through its run's plan (`set_plan_disc`) against the frame through its own, by density; one plan a run; a composed plan each frame's own |
| `what_a_run_saves_a_zoom` | The plans a zoom's frames make with a schedule and without, and their time |
| `a_shared_plans_frame_lands_what_its_own_would` | A frame through its run's plan with the frame's budget lands what its own plan lands; without it, a quarter |
| `a_zoom_exports_with_a_plan_a_run` (`animation::export`) | A zoom exported to `output/` with a plan a frame, a plan a run, and the frame's budget; plans and time. Needs ffmpeg |
| `a_covered_move_waits_to_tighten` | A pan the standby covers is lit, restarts nothing and starts no plan; held still, the tight plan replaces it |
| `what_a_move_of_the_view_costs` | A measurement that prints: the app's loop through pans and zooms, what was on screen when and what was thrown away |
| `what_a_word_deposits_does_not_change_the_picture` | A plan with every other word depositing 20, 0.05 and 3, on a dark palette: light and colour against the plain render |
| `a_chosen_planners_render_is_the_untargeted_render` | An affine flame planned by the walk, by sampling and by the forward search because each was chosen, by density against the plain render; the refusals by name |
| `a_plan_stopped_at_its_work_is_the_same_twice` | The forward search stopped at a count of nodes: marked, complete, and the same plan made again |
| `a_derived_offset_replay_holds_per_sample` | A forward-planned or ladder plan's words in offsets through derived differences, on the GPU, against f64 per sample |
| `deep_the_ladders_plan_holds_a_proven_plans_light` | Past f32, the ladder made to plan an affine flame: the share of a proven plan's light its words hold |
| `a_climb_in_offsets_is_the_untargeted_render` | The ladder's levels forced into offsets at zooms the plain render reaches, judged by density |
| `the_ladders_pass_in_offsets_is_f64s` | The ladder's GPU pass in offsets against f64 per sample |
| `which_render_is_right_at_a_blocks_edge` | Experiment: a carried plan, the same without references and the plain render against an affine flame's game in f64, block by block |
| `a_planned_render_under_post_symmetry_is_the_untargeted_render` | Flames turned about a point and mirrored in an axis (the forward planner's and the ladder's) through a plan against the plain render, by density |
| `a_planned_render_under_xaos_is_the_untargeted_render` | Xaos flames (the forward planner's and the ladder's, one with a chain that cycles) through a plan against the plain render, by density |
| `a_planned_render_with_hidden_transforms_is_the_untargeted_render` | Flames with a hidden and a half-shown transform for each planner, and a small tiling of undone copies, against the plain render: by density at four zooms, and by the picture, Levels on, where the frame holds it all. `FFLAME=path` judges a file's flame |
| `a_folded_chain_sums_the_copies_it_leaves_out`, `only_a_copy_undone_is_folded`, `a_plan_holds_what_shows` | On the CPU: the folded chain against every way walked, what is a pair and what is not, and a plan's words under opacity and solo (not ignored) |
| `a_plans_deposits_under_xaos_are_the_games` | On the CPU: a plan's words forced on the game's points with the xaos deposit, against the game itself (not ignored) |

Most are GPU tests marked `#[ignore]`, so run them deliberately. Many
read their flames from `output/flame-zoom/`, which is under the
gitignored `output/` directory: they run only where those files exist.

---

## Known gaps and open work

The open items, their measurements and their order are in
[deep-zoom-tracker.md](../archive/deep-zoom/deep-zoom-tracker.md). The
ones a user can meet:

- **Variations that hide points** (`CanHide`, the `cut_*` family). A
  forced sample is hidden by the free iteration's own flag, not by its
  word's last step's ([replay.wgsl](../../shaders/core/replay.wgsl)).
  Nothing declines such a flame.
- **Undone copies are folded for the forward planner only**, so a tiling
  whose shapes need the ladder still meets the words' many spellings there;
  and a copy that is its own way back is not told.
- **Speed colour mode** (C17). The forced sample wears the free orbit's
  step's speed colour, which says nothing of the point it plots.
  Nothing declines it.
- **GPU planner holes at 1e5–1e6** (C16). Down to `GPU_PLAN_RADIUS` the
  GPU planner's absolute f32 can misjudge a child as landing nothing,
  and drop it where its region is unseen. Measured, not yet fixed.
- **Finals** other than affine and `bipolar` are not pulled back (C13);
  RNG-bearing maps need one refinement mechanism (C14).
- **The per-kernel difference forms are needed.** Carrying an offset by
  the reference's Jacobian instead (P9) was measured on 2026-12-09 and
  is hundreds of pixels off: where the absolute replay stops, the
  offsets are still far too large for a first-order carry.
- **The ladder** is the desktop's, covers maps deterministic given a
  symbol, and stops at f32: the web, draws inside variations, finals,
  and the climb in offsets are the next steps of
  [general-deep-zoom.md](../projects/general-deep-zoom.md). Its plans are
  estimated complete, not proven.
- **Xaos** wastes the forced samples whose first symbol cannot follow
  the free orbit's transform (they deposit nothing), and a plan's `mass`,
  `lost` and speedup are figured with the first symbol drawn by weight,
  so they are approximate there.
- **3D** is not planned (E2, an idea).
- **Other platforms.** The planner's kernel has not been run on Metal,
  where fast-math has broken shaders before, nor in Firefox (O1).

---

## Gotchas

**Declined is the common case.** Most flames are refused, and most
views of the flames that are not are too shallow to pay. Read the
status line before assuming the feature is working.

**A `.flame` import is 3D.** Switch it to 2D under Mode before
targeting it.

**Trim and removals change the picture on purpose.** They are artistic
edits saved in the config, not quality settings.

**A plan's arrival restarts the picture only where it must**: where the
first plan takes over from the plain game (a shader change), after an
older view's plan lit part of the frame, and for the ladder's plans on
the way. A whole plan replacing a whole plan does not, and the walk's
plans on the way are whole.
