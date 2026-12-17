# A general approach to flame deep zoom: research and experiments

**Merged 2026-12-16** (PR #197, with `plan-reuse` and `deep-zoom-symmetry`); what is left is in [BACKLOG.md](BACKLOG.md) (*Flame deep zoom*). **Status 2026-12-14:** literature searched (the report is
[general-deep-zoom-literature.md](general-deep-zoom-literature.md)); one
candidate that needs nothing per variation, **the ladder** (section 4),
measured in eight experiments (section 7). **It works as a planner**:
on every flame tested that contracts on average -- affine, nonlinear with
no inverse written, armed with expanding maps -- one run finds words
carrying 97.5% to 100% of a view's light, and the picture is unbiased.
What it does not do, what is untested, and what to build next are in
section 8. **Step 1 is built** (section 9): the ladder is the third
planner of Focused Rendering on the desktop, for flames the proving
planners refuse whose maps are deterministic given a symbol; renders
through its plans are the plain render by density, and in the app they
land in about a second. Branch `general-deep-zoom`, unmerged, not yet
seen in the app by the user.

## 1. What was asked

Focused Rendering ([FOCUSED-RENDERING.md](../main/FOCUSED-RENDERING.md))
works for a narrow range of flames, and each variation it takes had to be
taught to it: a forward bound, or an inverse with its branches, and a
forward difference form for the replay past f32. Carrying offsets by the
reference's Jacobian (the tracker's P9) was to make the last general and
measured hundreds of pixels off. The Flame Attractor
([ESCAPE.md](../main/ESCAPE.md), mode D) needs the same inverses per
pixel. Asked (2026-12-14): is there a general approach, in the literature
or otherwise; did the earlier attempts make mistakes or miss something;
and if there is none, the fallback is to keep converting variations.

## 2. What the literature has

Five searches, their notes in `output/research_notes/` (gitignored) and
the synthesis in the report. In brief:

- **Nobody has published this.** No method, formal or informal, renders a
  deep-zoom window of a general nonlinear, non-contractive IFS, and none
  at all for flames. flam3 multiplies the sample count by `4^zoom`;
  Cuburn and Chaotica say they are brute force. The two classical methods
  that localise to a window are the ancestors of what is built: the
  pruned word tree (needs a contraction or Lipschitz bound per map) and
  escape time (needs every map's inverse, all branches). Lawlor (2011),
  the one paper that takes non-contractive flame maps, needed analytic
  inverses and Jacobians and found easy inverses for 13 of Draves' first
  20 variations.
- **Set-oriented methods** (subdivision, Ulam's method, GAIO) are
  forward-only and general, and global: none resolves one small window. A
  uniform grid stops near a zoom of 10 to 100.
- **Numeric inverses.** A search that provably misses no preimage needs
  only an interval extension of the forward code, which the engine has
  (`variations::interval`). Proving how many preimages a box holds needs
  a non-singular interval Jacobian and cannot be had at a fold. Costs are
  unbounded near folds; the one general algorithm for the branch
  structure of a planar map (Lagrange, Delanoue & Jaulin 2008) took an
  hour on a 2D example. No published GPU renderer finds every inverse
  branch of a non-polynomial map per pixel.
- **Precision.** The supported general technique is the one the engine
  half has: a difference form derived per PRIMITIVE, not per map
  ("computational divided differencing", Reps & Rall; Vavasis), which is
  what `lang::delta` does for the twins. Double-single arithmetic is a
  weak option here: WGSL guarantees neither the rounding nor the
  association an error-free transformation needs, Metal is no better,
  and no double-single function library exists for WGSL. A Taylor carry
  of any order fails where the offset nears the point's distance from a
  singularity, which is where P9 measured it.
- **Forward-only sampling of a rare event** is established, with proofs,
  and has not been applied to the chaos game. That is the candidate
  (section 4).

## 3. The earlier attempts, read again

1. **"A forward-only substitute does not work" was tested in two forms
   only** (the tracker's review, 2026-09-28). Stage 1 biased each step's
   choice of transform and corrected by a likelihood ratio: 4 to 6 times
   noisier. That is the textbook result -- a product of per-step weights
   has `E(w²) = Π(1 + Var w_j)`, exponential in the steps biased (Owen) --
   so the measurement was sound and the mechanism wrong. Splitting was
   judged to have "nothing to steer by", a point's distance to the view
   not being monotone along its orbit. True of splitting along the
   forward orbit. It does not touch conditioning the WORD: a sample is
   `x = f_{i_1} ∘ … ∘ f_{i_L}(s)`, the word and the start are independent
   draws, and redrawing the oldest of them moves `x` a little (wherever
   the newer maps contract). Nested discs around the view are then levels
   a sample can be held to. Nobody tried it.
2. **P9's measurement stands, and its conclusion was narrower than it
   read.** The linear carry fails because the offsets begin where the
   region is still large, and a Taylor carry of any order has the same
   wall at a singularity. But "the forward forms are needed per kernel"
   is true only of hand-written ones: derived per primitive they are
   general already, for every variation with a twin (640 of 647). What is
   left per variation in the precision path is nothing, where the
   derivation takes the body.
3. **Most of the corpus is refused for reasons that are not inverses.**
   Of the 43 flames the census found neither planned nor converted
   ([gpu-cylinder-planning.md](../archive/deep-zoom/gpu-cylinder-planning.md)
   section 15): a colour-writing variation 20, xaos 8, no bound or
   inverse 10, the word cap 3, no invariant ball 1, a timeout 1.
   `Cylinders::plannable` refuses the first two before any planner runs.
   The colour refusal is the composed arm's (a word's colour folds into
   two coefficients); the replay arm re-runs each transform, and
   `ct_apply_symbol` already computes the colour register and discards
   it. Xaos is refused because a word's first symbol depends on the free
   orbit's last. Both are open whatever comes of the rest.
4. **Experiment 2 of [planner-experiments.md](../experimental/planner-experiments.md)**
   (inverses by Newton from the sample) named its own flaw, a branch with
   no seed near it is a hole. The literature's answer is an interval
   cover first (complete by construction) and Newton inside it; it also
   says what that costs.

## 4. The candidate: a ladder of samples

**The idea.** A sample of the measure is `x = f_w(s)`: a word `w` of `L`
transforms (and arms), applied to a point `s` of the measure. The word's
symbols are independent draws by the weights, `s` an independent draw
from the free orbit: a product prior. The view is a rare event of it.
Take discs `D_1 ⊃ D_2 ⊃ … ⊃ D_K = V` about the view's centre, each a
fixed factor smaller, so that a sample in `D_k` is in `D_{k+1}` with a
probability near 0.1 to 0.3 whatever the zoom. Then:

1. draw `N` samples from the prior; keep those in `D_1`;
2. refill to `N` by copying survivors, and MOVE each copy: keep its
   newest `d` symbols, redraw the older ones and the start from the
   prior, and take the move only if the new point is still in `D_k`;
3. keep those in `D_{k+1}`; repeat to `V`.

The share kept at each level, multiplied, is the view's share of the
measure; the survivors at the bottom, each weighted by that product over
`N`, are samples of the measure in the view.

**Why it is the picture and not an approximation of it.** This is
sequential Monte Carlo for a static rare event (Cérou, Del Moral, Furon
& Guyader 2012; Botev & Kroese 2012; Au & Beck's subset simulation).
With the levels FIXED in advance, the unnormalised estimate -- the
weighted survivors, so every pixel and the total -- is unbiased for any
`N` (Del Moral 2004; L'Ecuyer, Botev & Kroese 2018). The move is Gobet &
Liu's "partial shaking with rejection" (2015): redraw a block of
independent coordinates from the prior, accept iff still in the level;
proven to leave the prior restricted to the level invariant. No weight
but the product of shares is ever carried, so there is no weight
variance of stage 1's kind. Levels chosen from the run's own quantiles
would bias it at `O(1/N)`: a pilot run sets them, the runs that draw
use them fixed.

**What it needs of a flame: that the shader builds.** No inverse, no
bound, no invariant ball, no contraction. The forward code is the
render's own (`ct_apply_symbol`), so colour-writing variations, finals,
linked transforms, arms and 3D (levels in screen space) are whatever the
render does. Xaos puts a ratio of two transition probabilities in the
move's acceptance. A draw inside a variation is one more coordinate of
the prior, to be redrawn or kept with its step.

**What a kept head is.** After a move that keeps `d` symbols, the sample
is its head -- the word of its newest `d` symbols -- applied to a fresh
point of the measure. That is a forced sample of Focused Rendering,
through a word found by sampling instead of by proof. The survivors'
heads are a plan drawn in proportion to each word's share of the VIEW,
which is the draw the plans approximate (`Cylinder::draw`, P3).

**What it does not promise, and the risks.**

- *Not a complete plan.* A piece of the picture with a small share at
  some level can be absent from one run; it is right on average over
  runs (unbiased), and a single run can look as if it were missing light
  ("apparent bias", Bréhier et al.). Whether that reads as noise or as
  flicker of whole pieces is the first thing to measure.
- *Heads mix only through the population.* A move that keeps the head
  never changes it; one that does not is rarely accepted deep down.
  L'Ecuyer et al. name the limit case ("one-way resampling"): unbiased,
  the survivors of a run sharing what was never redrawn.
- *Expanding maps.* Where the newest maps expand, redrawing the past is
  a large move and is seldom accepted. The scheme then tends to plain
  rejection from the last level: slower, never wrong. The coding itself
  (`x = f_w(s)`, `s` from the measure) is exact by stationarity; it is
  only the smallness of the moves that needs contraction on average
  (Diaconis & Freedman 1999; Stenflo 2012).
- *Cost.* A level costs `N` words of `L` maps a sweep. The literature's
  figure is a cost growing as `(log p)²`, against the chaos game's `1/p`
  and a plan's `log(1/p)` per sample once the plan is made.
- *Precision.* Past f32 a sample must be held as an offset from a
  reference, as the replay holds it. The references are per head; the
  difference forms are the derived ones. Not in the first experiments.
- *The Flame Attractor.* The ladder samples the measure; it gives no
  distance. What it could give mode D is points of the attractor in any
  view at any depth, to measure a distance from (experiment 1 of
  planner-experiments.md, which had only the frame's own samples).

## 5. The other approaches, ranked

| | Approach | General? | Guarantee | Standing |
|---|---|---|---|---|
| 1 | The ladder (section 4) | any flame the shader builds | unbiased; not complete per run | the candidate; experiments below |
| 2 | Colour and xaos through the replay arm (section 3, item 3) | n/a: lifts two refusals | as the plans | independent of the rest; 28 of the corpus's 43 refusals |
| 3 | Difference forms per primitive, for every body | every variation the deriver reads | exact, as today's | built for the twins; the 7 without, and the built-ins' hand forms, are what is left |
| 4 | Inverses by interval cover, then Newton | any map with an interval extension | no branch missed; unresolved at folds; cost unbounded there | research; only if the ladder fails and the walk is kept |
| 5 | A distance for mode D from sampled points | any flame | none (not a bound) | after the ladder; planner-experiments 1 |
| - | Double-single arithmetic on the GPU | yes | none on WGSL or Metal | not pursued |
| - | A Taylor carry of higher order | yes | fails at singularities | not pursued (P9) |
| - | Set-oriented methods | yes | global only | not pursued |
| - | Metropolis alone | yes | picture up to scale; start-up bias | not pursued: the ladder gives the scale |

**If the ladder fails its experiments**, what remains general is 2 and 3;
inverses stay per variation, and converting them one at a time is the
informed fallback, with 4 as the research item.

**Where this differs from the report's ranking, and why.** The report was
written from the literature alone, without the engine. It ranks
differencing per primitive first and interval enclosures as the planner's
bounds second, and the ladder fourth, for the one thing it cannot give:
completeness. Its first two are built. `lang::delta` is the differencing
transformation over the twins' bodies, and `variations::derive` /
`rhai_bound` are the interval enclosures, with the limit the report names
for them: a plan terminates only where the words' images shrink, which is
the forward planner's refusal of expanding maps. So they are where the
engine is, not a way past it; what the report adds to them is specific
(centred forms or affine arithmetic for tighter enclosures; a two-float
reference and re-referencing; the branch-cut rules) and is listed under
3 above. The ladder is the only item that reaches a flame today's
planners refuse, and it reaches the structural refusals (colour, xaos,
finals, 3D) as well as the missing inverses. Its missing guarantee is
real and is what E4 measures.

**The Flame Attractor.** The report is plain that escape time has no
general form: off the attractor an inverse orbit escapes because the
inverses of contractions expand, so where a map expands the method fails
whatever supplies the inverse, and nobody has published a per-pixel
search for every inverse branch on a GPU. For that engine converting
variations one at a time is the informed choice; item 5 is a different
picture, not a replacement.

## 6. Experiments

All as ignored tests in `src/scene/ladder.rs` (test-only code until an
experiment says otherwise), on the GPU planner's kernel
(`PlanGpu::endpoints`: any word applied to any points, for any flame the
shader builds), in f32, so at zooms of 1e2 to 1e4. The prior's start
points are a sample of the measure made by the kernel itself (scattered
seeds through long random words).

**E1. Is it the measure, where the measure is known?** An affine gasket
and a contractive nonlinear flame the forward planner takes, at 1e2,
1e3, 1e4. The truth is the plan's: words drawn by probability, applied
to the same start points, the share landing times the plan's mass.
  - the view's share: the mean over runs against the truth, in standard
    errors (unbiased: within 3); the spread of one run against the
    formula `m(1 - p0)/(N p0)`;
  - the picture: the survivors pooled over runs, by 16 by 16 blocks,
    against the plan's forced samples, in standard errors per block
    (as `density_gates::compare_blocks` reads two renders).

**E2. Does it draw a flame no planner takes?** Flames refused today: a
colour-writing variation, a variation with no bound and no inverse
(`rays`, `cross`), a flame with expanding maps. The truth by brute force
at 1e2 (and 1e3 where it can be afforded); at 1e4 two independent
ladders against each other.

**E3. What it costs.** Map evaluations per sample landed in the view,
against brute force (`1/p`) and against a plan's forced samples
(`L / eff`), by zoom; the acceptance of a move by the symbols kept and
the level; how many sweeps a level needs before the survivors stop
looking like their parents (distinct points, distinct heads).

**E4. The pieces a run misses.** On E1's flames: the share of the plan's
mass that one run's heads cover, by `N`; and the spread of each block's
light from run to run against what independent samples would give. This
is the measurement that says whether a single run is a picture or only
the average of many is.

Bars: E1 is pass or fail (unbiased or not). E2 to E4 are measurements;
what they would have to say for the ladder to go further is that a flame
no planner takes is drawn at 1e4 for less than brute force by a factor
that grows with the zoom, and that the run-to-run spread of a piece
falls with `N` as noise does.

**After them, if they hold:** the draws inside variations as
coordinates (the planner's kernel seeds its generator by entry, which
no move can hold fixed: a per-step seed); xaos; the offsets (a reference
per head); and the design question the experiments are for -- whether
the ladder is a planner (its heads a plan the existing kernel draws,
which then needs the plan's completeness back) or the sampler itself (a
conveyor of levels in the compute kernel, unbiased as it stands).

## 7. Results

The harness is `src/scene/ladder.rs` (test code). Populations of 16,384
samples, words of 32 symbols, 65,536 start points, four sweeps a level,
24 runs a view; a pilot run with every head length allowed sets, for each
level, the head lengths whose moves were taken 8% to 85% of the time, and
the runs that are measured use them fixed. Views are discs about a start
point, of the radius a square frame has at the zoom. A view's picture is
read in 16 by 16 blocks. Logs in `output/ladder/`.

### E1: it is the measure (2026-12-14)

`e1_the_ladder_is_the_measure_where_a_plan_knows_it`. Two affine flames
the forward planner takes (the gasket, and a gasket of unequal weights
with a turn), five views each, zooms 1e2 to 1e5. The truth is the plan's
forced samples through the same kernel and start points.

| | over the ten views |
|---|---|
| the view's share, ladder against plan | -1.59 to +1.68 standard errors |
| blocks: rms of the difference in standard errors (1 is noise) | 0.73 to 1.14 |
| blocks over 3 standard errors | 0 to 2.2% |
| one run's spread on the share | 2 to 6% |
| moves taken | 42 to 57% |
| a block's noise in the first population, over independent samples' | 0.95 to 1.23 |
| share of the view's light one run's heads carry | 100% (plans of 2 to 8 words) |
| maps a run | 1.5e7 to 3.8e7 (0.26 to 0.64 s on the GTX 1660) |

**Unbiased, as the theory says, and the first population at the view is
as good as independent samples.** These views are easy for a planner: a
handful of words each. E4 is the hard case.

### E2: flames no planner takes (2026-12-14)

`e2_the_ladder_draws_flames_no_planner_takes`. The truth by brute force
(up to 1.3e8 draws a view).

- **Nonlinear** (linear blended with `sinusoidal`, `swirl`,
  `horseshoe`; the forward planner: `NoInvariantBall`; no inverses
  exist). Four views, 1e2 to 1e4: the share -0.40 to +2.06 standard
  errors from brute force, blocks rms 0.86 to 1.29, none over 3 but one
  block in one view. At 1e4 a sample's worth costs the ladder about 680
  maps against the chaos game's 58,000 (and 3,600 at a dense spot).
- **Inverting** (a `spherical` beside two affine maps). The forward
  planner takes it after all (8 to 30 words), so the plan is the truth:
  share -0.57 to +0.61 standard errors, blocks rms 0.88 to 1.10.
- **Stretching** (two sines of a stretched plane: nothing contracts on
  average). **Fails, as section 4 said it would.** No move is taken at
  the view (0%), the population collapses to copies (611 distinct points
  of 16,384 at 1e2, 3 at 1e3), one run's spread is 12% then 306%, and at
  1e4 every run loses every sample. Where it can be read it is still
  unbiased (+0.24 and +0.20 standard errors), which is no use. The
  planner refuses it too (`TooManyWords`). A flame like this has no
  words to find: its measure at depth is the chaos game's to draw.

**What this says so far.** The ladder draws a flame nobody wrote
anything for, and its picture is the chaos game's. A sample costs
hundreds of maps where a plan's costs its depth (5 to 16): the climb is
most of a run. Whether staying at the view brings that down is E3.

### The schedule, corrected (2026-12-14)

The first schedule kept, at each level, the head lengths whose moves were
TAKEN 8% to 85% of the time. On the inverting flame that kept only moves
too small to matter (the newest maps contract hard there: every move
taken, none going anywhere), and 129 populations at the view were worth
2.4. The schedule now keeps the head lengths whose PROPOSED moves cover
the most squared distance (a refused move covers none), within a quarter
of the best at the level -- the usual measure for a Metropolis move.
E3 on are with it. Still set by the pilot and fixed for the runs.

### E3: staying at the view (2026-12-14)

`e3_what_staying_at_the_view_is_worth`. Populations of 4,096, and 128
more sweeps at the view once it is reached, each sweep's population
kept. What the first 1, 9, 33 and 129 populations are worth, in first
populations, by a block's noise from run to run:

| flame, zoom | words in the plan | 9 | 33 | 129 | maps a sample's worth at 129 |
|---|---|---|---|---|---|
| gasket, 1e4 | 5 | 3.3 | 10.2 | 37.3 | 170 |
| skew, 1e5 | 8 | 3.8 | 11.3 | 48.2 | 122 |
| nonlinear, 1e4 | none: no plan | 3.6 | 11.1 | 40.1 | 168 |
| overlapping, 1e3 | 145 | 2.9 | 7.5 | 19.4 | 304 |
| inverting, 1e4 | 9 | 2.2 | 3.2 | 3.8 | 2,361 |

- **Where few words reach the view and they share their newer symbols,
  a stay keeps paying**: about three sweeps a fresh population (a sweep
  moves half the samples), no floor in sight at 129.
- **Where the words that reach the view share nothing recent, it does
  not.** On the inverting flame no sample is stuck (0.0% never moved in
  the stay; longer heads beside the best raise 3.8 to 6.0 and no
  further), yet the populations stop being worth more. What a run froze
  on its way down is how its samples are SPLIT among the pieces of the
  view: a sample crosses from one piece to another only by redrawing
  nearly everything, which is never taken. The split is right on average
  over runs and noisy in any one. The overlapping flame, with 145 words,
  is on its way to the same floor.

### E4: the pieces a run misses (2026-12-14)

`e4_the_pieces_a_run_misses`. The overlapping flame (three affine maps
whose images overlap), where 74 to 502 words reach a view, by the size
of the population. The truth is the plan's.

| zoom | words (landing) | samples | light one run's heads carry (least run) | one run's spread | share, standard errors off | blocks rms |
|---|---|---|---|---|---|---|
| 1e2 | 74 (50) | 1,024 | 99.3% (98.1%) | 12% | +1.13 | 0.98 |
| | | 4,096 | 99.9% (99.6%) | 6% | +2.06 | 1.07 |
| | | 16,384 | 100.0% (100.0%) | 4% | +1.28 | 1.03 |
| 1e3 | 145 (105) | 1,024 | 98.0% (95.7%) | 13% | +0.74 | 0.93 |
| | | 4,096 | 99.8% (99.4%) | 8% | +0.24 | 0.97 |
| | | 16,384 | 100.0% (99.9%) | 5% | +1.48 | 1.08 |
| 1e4 | 168 (120) | 1,024 | 97.3% (95.6%) | 20% | +1.43 | 1.12 |
| | | 4,096 | 99.6% (99.4%) | 7% | -0.37 | 0.95 |
| | | 16,384 | 99.9% (99.9%) | 4% | -1.38 | 1.06 |
| 1e5 | 502 (345) | 1,024 | 90.5% (85.4%) | 28% | -0.97 | 1.13 |
| | | 4,096 | 97.4% (96.1%) | 11% | +0.04 | 0.97 |
| | | 16,384 | 99.5% (99.2%) | 4% | +0.33 | 0.93 |

Unbiased throughout (the thirteen shares average +0.45 standard errors,
1.6 from zero taken together; the one view first read at -2.55 with 24
runs read -0.19 with 96). A run of 16,384 samples misses under 1% of
the light of a view 502 words reach, and what it misses another run
finds: the picture's blocks are the plan's at every size.

### E5: armed flames (2026-12-14)

`e5_the_ladder_on_armed_flames`. Four flames of `output/flame-zoom` the
inverse walk was built for, each arm a symbol of the prior
(`word_tree::alphabet`), populations of 8,192, the truth the walk's plan
(3,000 to 21,000 words).

| flame, zoom | plan words, depth | share, standard errors off | blocks rms | light one run's heads carry | 33 populations are worth |
|---|---|---|---|---|---|
| grand-julian, 1e3 | 6,720, 13 | +0.75 | 0.90 | 94.2% | 12.2 |
| grand-julian, 1e4 | 11,363, 20 | +2.01 | 1.47 | 90.7% | 3.1 |
| random1, 1e3 | 3,827, 20 | +1.32 | 1.07 | 88.8% | 4.5 |
| random1, 1e4 | 3,887, 27 | -0.52 | 0.83 | 88.3% | 5.0 |
| juliascope-arms, 1e3 | 3,033, 11 | -1.34 | 1.11 | 93.3% | 1.7 |
| juliascope-arms, 1e4 | 4,778, 14 | +1.18 | 1.08 | 90.1% | 2.8 |
| julian-disc, 1e3 | 21,571, 96 | +0.91 (one run's spread 69%) | 3.49 | 0.1% | 1.5 |
| julian-disc, 1e4 | | the pilot lost every sample | | | |

- **Three of the four are drawn**, expanding maps and all, with the
  staying floor of E3: thousands of words, a split frozen per run.
- **julian-disc is not, with words of 32 symbols.** Its plan runs to the
  96-symbol cap because its maps barely contract, so no head of 32
  symbols pins a point: 1% of moves taken at the view, 68% of samples
  never moved. E5 is rerun with words of 96 for it (below).
- grand-julian at 1e4 reads 2 standard errors over its plan, with blocks
  at 1.47: rerun with four times the runs in E6.

**What E3 to E5 say together.** The ladder is unbiased wherever it was
tested, and it reaches the view on every flame that contracts on
average. Its weakness is not finding the words -- a run's heads carry
88% to 100% of the light -- but the noise in how one run splits its
samples among them, which a stay cannot mend. That noise is avoidable:
a word's probability is the product of its symbols' chances, known
exactly. So the use the measurements point to is the ladder as a
PLANNER -- its heads, pooled over runs, drawn by the existing replay arm
with their exact probabilities -- and what such a plan lacks, a proof
that it is complete, is measured in E6.

**julian-disc with words of 96 symbols.** At 1e3 it is drawn: the share
+0.39 standard errors from the plan's, blocks at 0.62, a run's heads
carrying 87.8% of the light -- and one run's spread 64%, where the other
flames' is 8% to 18%. At 1e4 the 24 runs read 22% under the plan (-3.22
standard errors as computed) with a spread of 43%: a skewed estimate,
most runs low and a few very high, whose mean over 24 runs reads low and
whose standard error understates it (the "apparent bias" the splitting
literature warns of). The walk's plan there has 43,448 words and an
efficiency under 1%. Unbiased in principle and not usable as it stands:
this is the flame whose maps barely contract.

### E6: the heads as a plan (2026-12-14)

`e6_the_heads_as_a_plan`. A run remembers the newest symbols of every
sample of every population it holds at the view (16 sweeps past the
first). Its heads of `d` symbols are words, all of one length and so no
one a suffix of another: a plan. Of the samples the TRUTH lands in the
view (the plan's forced samples), the share whose newest `d` symbols are
a head found -- the light such a plan draws -- by how many runs' heads
are pooled; and its efficiency, the view's share over the found words'
probability. Populations of 8,192.

| flame at 1e4 (overlapping at 1e5) | head length | words, one run | light, one run | 4 runs | 12 runs | 24 runs | efficiency | the planner's plan |
|---|---|---|---|---|---|---|---|---|
| overlapping | 21 | 267 | 99.75% | 99.95% | 99.98% | 100.00% | 0.55-0.60 | 502 words, 1.00 |
| | 23 | 1,700 | 99.44% | 99.93% | 99.97% | 100.00% | 0.79-0.84 | |
| grand-julian | 11 | 213 | 99.93% | 99.99% | 100.00% | 100.00% | 0.40-0.48 | 11,363 words, 0.89 |
| | 13 | 6,411 | 93.46% | 96.81% | 98.22% | 99.06% | 0.64 | |
| random1 | 21 | 2,744 | 97.46% | 99.42% | 99.93% | 99.98% | 0.59-0.71 | 3,887 words, 0.62 |
| | 23 | 17,475 | 88.52% | 98.42% | 99.72% | 99.91% | 0.82-0.91 | |
| juliascope-arms | 10 | 563 | 99.40% | 99.77% | 99.84% | 99.89% | 0.51-0.61 | 4,778 words, 0.64 |
| | 12 | 21,294 | 79.62% | 95.50% | 99.04% | 99.62% | 0.89-0.94 | |

The head length is the lever: two symbols shorter and a handful of words
carry everything at an efficiency of 0.1 to 0.3; two longer and the
efficiency passes 0.8 while the words run to tens of thousands and one
run finds 80% to 93% of the light. At the length the view's moves reach
best (the pilot's), **one run -- 0.4 s of GPU -- finds words carrying
97.5% to 99.9% of the view's light, a dozen runs 99.8% to 100%, at an
efficiency of 0.5 to 0.7**, which is the walk's own on random1 and
juliascope-arms (0.62, 0.64) with a sixth of the words or fewer. Nothing
in it knows what a `julian` is.

### E7: is the walk's plan complete? (2026-12-14)

`e7_light_the_plan_does_not_draw`. In E6 the ladder read 3.5% more light
than the walk's plan on grand-julian at 1e4 (+2.35 standard errors over
96 runs, blocks at 1.67). Either a bias, or light the plan misses. The
second has a test with no statistics in it: every sample of the ladder
is in the view, so its word must end with a word of a complete plan.

| view | the ladder's light whose word ends with no word of the plan |
|---|---|
| overlapping 1e5 | 0.00% |
| grand-julian 1e3, 1e4 | 0.02%, 0.01% |
| random1 1e4 | 0.04% |
| juliascope-arms 1e3, 1e4 | 0.54%, 0.05% |
| julian-disc 1e3 | 0.04% |

**The walk's plans are complete** to a few hundredths of a percent (the
samples outside them lie at the view's rim, 0.76 to 0.99 radii out,
where the kernel's f32 and the walk's f64 place a point either side of
it). So the 3.5% was not missing light; and with other draws the same
view read -0.54 standard errors (24 runs), the same flame at 1e3 -0.32.
One reading in about fifty past two standard errors is what chance
gives. Taken together the shares show no lean (section 8 has the count).
What the comparisons can resolve is 1% to 3% a view.

The same test, turned round, is a use: **the ladder checks a plan**. A
planner's hole would show as a share of the ladder's light no word
reaches, on any flame, with no reference render.

### E8: a plan for a flame no planner takes (2026-12-14)

`e8_a_plan_for_a_flame_no_planner_takes`. E6's measurement on the
nonlinear flame (`NoInvariantBall`; no inverses), the truth's landed
samples from brute force (up to 2.7e8 draws a view).

| view | head length | words, one run | light | efficiency |
|---|---|---|---|---|
| 1e3 | 8 | 11 | 100.00% | 0.86 |
| | 10 | 87 | 100.00% | 0.97 |
| 1e4, a sparse spot | 12 | 14 | 100.00% | 0.97 |
| | 14 | 124 | 100.00% | 0.99 |
| 1e4, a dense spot | 12 | 36 | 100.00% | 0.86 |
| | 14 | 312 | 100.00% | 0.99 |

One run finds every word brute force lands a sample through (600 to
38,000 landed samples a view), and further runs add none. The ladder's
own share: +1.70, -0.99 and +0.05 standard errors from brute force.

## 8. What the experiments say, and what next

**The answer to the question asked.** There is a general approach for
Focused Rendering, and it is not in the literature: find the words by
conditioning a population of samples on nested discs about the view,
with nothing but the render's own forward maps, and draw them as a plan.
It needed nothing per variation on any flame tried. For the Flame
Attractor there is none (section 5): converting variations stays the
way, for that engine.

**What was measured.**

1. *The ladder is the measure.* About ninety comparisons against a
   plan's forced samples or brute force (every run of every experiment,
   the reruns among them), zooms 1e2 to 1e5: the view's share within 2.6
   standard errors and the picture's blocks noise, on every flame but
   julian-disc at 1e4 (below). Six readings past 2, where chance gives
   four or five, their signs mixed, none repeated by other draws of the
   same view.
2. *It reaches flames the planners refuse*: nonlinear maps with no
   inverse (E2, E8), and the armed flames the walk was built for (E5),
   arms as symbols.
3. *As the sampler itself it is limited.* A run's first population is as
   good as independent samples, and a stay keeps paying only where the
   view's words share their newer symbols. Otherwise the split of a
   run's samples among the pieces of the view is frozen on the way down
   and no stay mends it (E3, E5).
4. *As a planner it is not.* A word's probability is exact, so the found
   words drawn as a plan have no such noise: one run's words carry 97.5%
   to 100% of the light at an efficiency of 0.5 to 0.99, a dozen runs'
   99.8% to 100% (E6, E8), with fewer words than the walk's plans.
5. *It checks a plan* (E7): the share of the ladder's light no word of a
   plan reaches is that plan's missing light, measured without a
   reference render. The walk's plans passed (0.00% to 0.05%).

**Where it stops.**

- *Flames that do not contract on average* (E2's stretching flame): no
  move is small, the population collapses, deep runs lose everything.
  Such a flame has no words to find.
- *Flames that barely contract* (julian-disc): words of 96 symbols draw
  it at 1e3 with a run's spread of 64%; at 1e4 the estimate is skewed
  past use. The walk's own plan there is 43,448 words at under 1%
  efficiency.
- *No proof of completeness.* The words not found are a measured,
  shrinking share of the light, never a proven zero. A fresh run gives
  an unbiased estimate of what a plan misses (its light whose head is
  not in the plan), which the status line can show as it shows the
  walk's `lost`.

**Not tested, and what each would take.**

- *Past f32.* Every run here is absolute f32, good to about 1e5. Deeper,
  a level's test must be made in offsets from references, which the
  walk's GPU replays already do (`plan_offsets.wgsl`) with the derived
  difference forms; the ladder gives each word a landing point to start
  a reference from, as the walk's `seeds` are.
- *Draws inside variations* (blurs, and any variation with a draw that
  is not an arm). The planner's kernel seeds its generator by entry, so
  a move cannot hold a head's draws fixed. A seed per step, kept or
  redrawn with its symbol, makes a draw one more coordinate of the
  prior.
- *Xaos*: a ratio of two transition probabilities in a move's
  acceptance, where the redrawn symbols meet the kept ones.
- *Colour-writing variations, finals, linked transforms, 3D*: the
  kernel's maps are the render's, so the ladder itself needs nothing;
  what refuses them today is `Cylinders::plannable` and the composed
  arm's colour fold (section 3), and 3D wants its levels in screen
  space.
- *A real render.* Every picture here is a 16 by 16 block count. The
  test that matters is the app's: a targeted render through the found
  words against the untargeted render, by density
  (`density_gates::compare_blocks`).

**Proposed order, for the user to decide.**

1. **The ladder as a third planner**, in f32's range first: its words
   into `Cylinders` (fixed-length heads, exact probabilities, a landing
   point each), drawn by the replay arm as any plan; chosen where the
   forward planner and the walk refuse; the missing light estimated by a
   further run and shown. Gate: the targeted render is the untargeted
   render by density, on the nonlinear flame and on corpus flames
   refused today.
2. **Colour through the replay arm, and xaos**, so the 28 of 43 corpus
   flames refused for those are planned at all (by any planner).
3. **Draws as coordinates** (a seed per step), which brings in the blurs.
4. **The climb in offsets**, for zooms past 1e5.
5. The inverses, for the Flame Attractor only, one variation at a time
   as before.

Costs to expect, from the runs: a climb of 8,192 samples to 1e4 is 1.2e7
maps, 0.2 to 0.4 s on the GTX 1660 through the planner's kernel (dozens
of round trips; a kernel that keeps the population on the GPU would not
make them), and a level more for each halving of the view.

## 9. Step 1: the ladder as a third planner (agreed 2026-12-14)

The user took section 8's order. Step 1, as it is being built.

**Where it sits.** Every plan -- the app's inline and background plans,
`plan_view` for the exporters, the tests -- is made by
`Cylinders::plan_opts` -> `plan_inner`. The planners there now are tried
as before; where they refuse with a reason the ladder can answer
(`Unbounded`, the walk's refusal among them, `NoInvariantBall`,
`NotContractive`) and the flame is one the ladder takes, the ladder
plans it. So no flame planned today changes planner.

**Which flames (`ladder::takes`).** Step 1 is the part measured: maps
that are deterministic given a symbol. So: every active variation either
draws nothing or draws only its arm (`bound::ARMED`); no final or linked
transforms (the ladder would test the plotted point, not built yet); and
what `plannable` refuses for every planner stays refused (xaos,
post-symmetry, a colour-writing variation: steps 2 and 3). Desktop only:
it needs the GPU planner's kernel (`PlanOptions::gpu`), whose blocking
read the web does not have; the web refuses as it did.

**What it does (`ladder::plan`).**

1. The kernel for the flame and its start points, kept by the
   `GpuPlanner` beside the walk's (`for_ladder`): 65,536 scattered seeds
   each through its own 48-symbol word, written back as the points the
   words start from.
2. A first run with every head length allowed, which is the pilot (it
   sets, per level, the head lengths whose moves cover the most
   distance) and whose own samples count as found.
3. Runs of 8,192 samples with that schedule, 4 sweeps a level and 12 at
   the view, each remembering the newest symbols of every sample it
   holds at the view. A plan needs found words, not an unbiased
   estimate, so nothing here has to be fixed in advance.
4. **The plan**: the distinct heads of `d` symbols, each a `Cylinder`
   with its exact probability (the product of its symbols' chances),
   `mass` their sum, drawn by the replay arm as any plan. `d` is the
   longest for which the words fit a cap (12,000) and the light NOT
   found is under 0.2%, estimated by holding each run out: the share of
   its samples whose head no other run found (E6's measure, without a
   truth). That share is the plan's `unfound`, a new field beside
   `lost`, and the status line says it.
5. It stops when the plan's head is two past the pilot's best-reaching
   length with under 0.02% unfound, or at 24 runs, or at the budget, or
   when cancelled; and hands over plans on the way (`PlanOptions::deliver`)
   after the first run and at each doubling, as the walk does.
6. Words of 32 symbols; of 96 where the pilot at 32 finds no head short
   of the whole word that moves a sample (julian-disc).

**Refusals of its own.** `SampledNothing`: no sample reached the view
(off the attractor, or a flame that does not contract on average), or no
head short of the whole word moves a sample there even at 96 symbols.
`SampledTooDeep`: the view is past the kernel's f32 (the walk's
`GPU_PLAN_RADIUS` rule), until step 4.

**In the app.** A flame the ladder takes waits for the view to settle
and plans in the background, as the walk's flames do
(`targeting_settle_delay`), so a run never blocks a frame.

**The gate.** `a_ladder_planned_render_is_the_untargeted_render`: the
nonlinear flame of the experiments, and flames of `output/` refused
today that the ladder takes, each at zooms the plain render can still
fill: the targeted render through the ladder's plan against the
untargeted one, by density in replicates (`density_gates`).

**Not in step 1:** the web; finals; draws inside variations; xaos and
colour; zooms past f32; a view-dependent refusal (`TooManyWords`) handed
to the ladder inline.

### Step 1, as built (2026-12-14)

`scene::ladder` is the planner and, in its `tests` module, the
experiments; `Cylinders::plan_inner` tries it after the proving planners
(`plan_proven`); `Cylinders::sampled` is the flame-level answer the app's
settle delay reads; `GpuPlanner::for_ladder` keeps its kernel and start
points; `Cylinders::unfound` and the two refusals are new, with their
lines in the status (`view.targeting_unfound`,
`view.no_cyl_sampled_nothing`, `view.no_cyl_sampled_too_deep`).

**Which flames, counted** (`which_flames_the_ladder_plans`: 128 flames --
the presets, the visual suite's 2D and 3D configs, the `.flame` and
config files under `output/` on this machine): 62 are planned by a
proving planner, **5 by the ladder**, 61 by none. Of the 61: a
colour-writing variation, xaos or post-symmetry refuses 44 before any
planner (colour and xaos are step 2; post-symmetry is in no step yet),
and the other 17 have maps with draws the ladder does not take yet
(step 3). Step 1 alone is a small share of the
corpus; it is the planner the next two steps open the corpus to.

**The gate** (`a_ladder_planned_render_is_the_untargeted_render`). The
experiments' nonlinear flame and the corpus's ladder flames, each
planned through `Cylinders::plan_opts` as the app plans, at zooms 20,
100, 500 and 3,000 about a point of the attractor, 256 by 256; the
render through the plan against the plain render, by density in 8
replicates each:

| flame | words, head | forced samples landing | unfound | the whole view, plan over plain | planned in |
|---|---|---|---|---|---|
| nonlinear | 185-1,039, 7-15 | 0.95-0.97 | 0.005-0.015% | 1.0000-1.0003 | 0.29-0.60 s |
| output/simple3 | 202-1,193, 10-26 | 0.85-0.93 | 0-0.016% | 0.9995-1.0020 | 0.20-0.65 s |
| 3d/flower_db-smoke | 497-6,688, 10-17 | 0.89-0.91 | 0.008-0.018% | 0.9994-1.0009 | 0.27-0.97 s |
| 3d/murl-smoke | 505-3,303, 8-16 | 0.88-0.93 | 0.008-0.015% | 0.9991-1.0018 | 0.29-0.56 s |
| 2d/simple-linear | refused: `SampledNothing` (one expanding linear map) | | | | |

(The widest ratios, 1.0018 and 1.0020, are at 3,000, where the plain
render's own noise is 0.2%; none is past 3.4 of its standard errors, and
that one, 0.9991 at murl-smoke 100, is 0.09%.) The speedup at 3,000 is
1,070 to 2,570 on the three corpus flames. A
handful of blocks read past 5 standard errors; printed one by one they
are blocks the plain render lit in no replicate (its light there is
under a sample a replicate; the plan's render shows it), and, among
4,000 block comparisons on 8 replicates, the few a t-distribution of 7
degrees of freedom gives, the plan the brighter in each. (A first reading
of one such block as light the plan missed was wrong.)

The flame of one expanding linear map first got a plan of one 96-symbol
word, 2% of its samples landing and its picture wrong: the reason for
the refusal where no head short of the word moves a sample.

**In the app's loop** (`the_app_plans_a_sampled_flame_in_the_background`:
sync, a compute pass, a wait, with background planning; the nonlinear
flame held at each zoom): the plan for the view lands 0.66 s, 0.75 s and
1.34 s after a change to 500, 3,000 and 20,000 (the settle delay's 250 ms
in it), the standby after it is done by 1.0 to 2.2 s, and no frame
outside the plan's own shader change took over 5 ms. The state reads
`Active` with its `unfound`.

**Checked besides:** the library's tests (2,496, none failing); the web
build, where the ladder is not compiled and such flames are refused as
before.

**Left in step 1's scope and not done:** the user's look at it in the
app; the Paths panel and PathMap on a sampled plan (they read `eff` and
the words as any plan's; not exercised); zooms between about 6e4 and the
f32 limit draw with the stripes any plan without references has
(tracker C1), until step 4.

## 10. Step 2: colour through the replay arm, and xaos

### Colour, as built (2026-12-14)

`Cylinders::plannable` no longer refuses a flame for a `WritesColor` or
`WritesRgb` variation. `Cylinders::carries_colour` says whether a flame
has one active; where it does the plan is never composed, the shader is
built with `CYLINDER_COLOUR`, and the replay loop calls
`ct_apply_symbol_coloured` (`replay.wgsl`), which runs the iteration's
colour flow on the sample's colour for each symbol and hands back an RGB
its variations wrote. The plot's RGB override reads the word's last
symbol's, with that transform's direct colour. The word's packed fold is
the identity (`pack_words_carried`). With the flag off the shader is the
text it was (the dumps did not move).

- **The gate** (`a_planned_render_keeps_a_colour_its_variations_write`):
  the gasket with `dc_linear` (the forward planner's plan), the nonlinear
  flame with `dc_linear` and `dc_bubble` (the ladder's), and the visual
  suite's `swirl3D_wf` in 2D, at zooms 30 and 300 under a palette that
  moves in every channel: density and each channel's light, plan over
  plain, 0.9993 to 1.0006. **Sabotaged** (the shader built without the
  carry): density unchanged, the channels off by 2% to 20 times on four
  of the six views, 56 to 105 of about 100 blocks past 5 standard errors.
  So the gate is of the colour.
- **Precision.** A word that carries colour is replayed absolutely at
  every step (no offsets, no view-relative plot), so such a flame resolves
  to f32 like the ladder's. Carrying the colour by a second, absolute pass
  of the word beside the offsets is for step 4.
- **What it opened, counted.** Of the corpus's colour-writing flames two
  are planned now (`swirl3D_wf`, and a local JWF file); the other twenty
  or so are refused for the next reason in line -- no bound, no invariant
  ball, no contraction -- and the ladder does not take them yet, their
  maps having draws or state (Chladni, Subflame, the Moran and Halayka
  presets): step 3's.
- **Not done:** a word whose first symbol is a blur drawn where it lands
  (`Cylinder::cond`) skips that symbol's colour step; the walk makes such
  words, and refuses colour-writing flames for their maps today.

### Xaos, as built (2026-12-14)

**The scheme.** With xaos the game draws a transform by the one before
it: `P(t | s)` is `weight_t * xaos[s][t]` over the row's sum
(`select_transform_xaos`). `scene::chain::Chain` is that chain. A forced
word's chance then depends on the transform `s` the free orbit last took,
which a plan's table of words cannot carry. So a plan gives a word the
probability it has with its first symbol drawn by weight alone,

```text
P_u(a) = u(a_1) * P(a_2 | a_1) * ... * P(a_n | a_{n-1}),   u(t) = weight_t / total
```

draws words by it as before, and each forced sample deposits
`P(a_1 | s) / u(a_1)`, which the kernel computes from the weights and the
xaos matrix it already holds (`ct_xaos_ratio`, `main_template.wgsl`). The
expectation is the game's own next `n` steps, whatever the chain's
long-run law: no stationary distribution is solved for, and a chain that
cycles through groups of transforms needs nothing more.

- **`Cylinders::plannable`** no longer refuses xaos. `NoCylinders::Xaos`
  is now only a transform xaos lets nothing follow (the shader then takes
  transform 0 whatever its weight, which is no chance a plan can give).
- **The forward planner** gives a child the chain's probability
  (`Chain::before`); a word with a step xaos forbids is no word. An xaos
  plan is never composed -- the deposit reads the word's first symbol,
  which a composed record does not hold -- so an affine flame with xaos is
  replayed.
- **The inverse walk and family M** do not follow the chain. An armed
  flame with xaos is refused by the walk, by name, and is the ladder's
  where its maps allow.
- **The ladder's prior is the chain.** Each start point remembers the
  transform its own word ended with (`ladder::Starts`); a word is drawn by
  the chain from it; and a move that keeps a word's newest `d` symbols is
  taken with chance `P(h | new) / P(h | old)`, `h` the first kept symbol
  and `new`, `old` the transforms before it (Metropolis-Hastings with the
  prior as the proposal). Under xaos the start points' words are 48 to 95
  symbols by turns, so a chain that cycles has its start points in each
  group as often as an orbit plotted at every step is.

**What the gate found: the histogram truncated a forced sample's weight.**
On its first run 14 of the 16 comparisons agreed and the affine flame's
did not: its planned render 0.75% dim over one view, and 2.5% to 3.7% dim
in a handful of blocks of another. The chaos game run on the CPU (2e9
steps at that view) agreed with the plain GPU render, block by block, and
the plan's arithmetic agreed with the game too (the CPU test below). The
fault was the deposit: the histogram is u32 hundredths, written
`u32(100 * weight)`, so a sample weighing 0.2258 was stored as 0.22 (2.6%
dim) and one weighing 1.129 as 1.12 (0.8%). It never showed while every
forced sample weighed 1.

The fix: a forced sample whose weight is not one deposits a whole number
of hundredths **drawn by chance**, its fraction the chance of the next one
up (`ct_scale`; `ct_emit` on the tiled export's path), from the forced
stream. (Rounding the scale made the COLOUR depend on the weight; since
section 14 each channel is rounded, `ct_round`.) A weight of one draws nothing and deposits what it always did, and
an untargeted shader's text is unchanged (the dumps did not move). After
it the same three-way comparison read -0.006% over the view with no block
off. The words the walk draws off their probability (`Cylinder::draw`, a
blur's conditional draw) go through the same line, so their `1 / draw`
weights are no longer truncated either; that was under 1% and is not
measured separately.

**The gates.**

- `a_plans_deposits_under_xaos_are_the_games` (CPU, in the suite): the
  game of an affine flame with xaos run as the shader runs it, each of
  the plan's words forced on every point with the deposit above, against
  the game's own points in the view: +0.03% to +0.13% over 0.5 to 0.8
  million points at three views, every block within 5 standard errors.
- `a_planned_render_under_xaos_is_the_untargeted_render` (GPU, ignored):
  an affine flame (the forward planner's) and the nonlinear flame (the
  ladder's), each with a xaos that forbids one step and makes another
  rare, and with one that cycles (transform 0, then one of the others,
  then 0), at zooms 20, 100, 500 and 3,000; planned against plain by
  density in 8 replicates:

  | flame | words, length | the whole view, plan over plain | planned in |
  |---|---|---|---|
  | affine, mixed xaos | 3-4, 3-10 | 0.9998-1.0038 | under 10 ms |
  | affine, cycle | 1-2, 3-10 | 0.9996-1.0001 | under 10 ms |
  | nonlinear, mixed xaos | 233-844, 7-14 | 0.9998-1.0002 | 0.32-1.02 s |
  | nonlinear, cycle | 5-8, 7-13 | 0.9999-1.0001 | 0.14-0.35 s |

  (1.0038 is at zoom 500, 1.2 of its standard errors; over three runs of
  the gate no whole-view ratio was past 2.8.) Before the deposit fix this
  gate failed on the affine flame, which is how the truncation was found:
  it is sensitive to the weight at the 1% level.
- `scene::chain`'s two tests (the chain is the shader's selection; a
  plan's probabilities built a symbol at a time are the chain's), and
  `a_flame_that_cannot_be_targeted_says_so`, which now asks that an xaos
  flame is planned with the chain's probabilities and no forbidden step,
  and that a dead-end row is still refused.
- The earlier gates again, since the ladder's draws changed order: the
  step 1 gate (ratios 0.9976 to 1.0008), the colour gate, the app-loop
  gate. The library's tests: 2,499 pass. The web build compiles (the
  chain and the forward planner are in it; the ladder is not).

**Two rules of the ladder's own gates changed.**

- *The refusal of a flame that does not contract.* With the new draw
  order the flame of one expanding linear map got its useless one-word
  plan again at one zoom: every head reaches alike there, so the pilot's
  best head is the word's length but for noise, and a margin of four
  symbols let 88 of 96 through. The rule is now three quarters of the
  word (`ladder::pins`); the flame is refused at every zoom again.
  Julian-disc, the one flame measured that needs 96-symbol words, has not
  been run against the new rule.
- *Blocks far off.* A block the plain render lit in no replicate, where
  the plan's light is under ten of the plain render's samples in all, is
  not counted (zero against something it could not have seen), and one
  block past 5 standard errors is allowed: of 8 replicates about one
  block in six hundred reads so by chance.

**One slow run, not explained.** Once, the app-loop gate's plan for zoom
3,000 landed 6.5 s after the change and the state read `NotWorthIt`
(speedup 0.67). Three further runs of the same code landed it at 1.15 to
1.23 s as `Active` (speedup 6.3), as step 1 did. A plan is the same for
the same view, so the difference was in the machine or the GPU that
minute; what plan a cut-short search leaves, and whether the app should
plan again after one, is not looked into.

**What it opened, counted.** Of the corpus's 128 flames 64 are planned by
a proving planner, 5 by the ladder, 59 by none; none is refused for xaos
any more. The nine xaos flames in it (local JWildfire random flames) are
refused for the next reason in line: no bound, and maps with draws the
ladder does not take. Of the 59, post-symmetry refuses 16 and the other
43 are step 3's (draws, state) or have finals.

**Limits, and not done.**

- A forced sample whose word's first symbol cannot follow the free
  orbit's transform deposits nothing: words are drawn by `P_u`, not by
  the row. Drawing them by the row would waste none; not built.
- `mass`, `lost` and the speedup a plan reports are in `P_u`, which is
  the game's long-run law only without xaos: approximate figures.
- Where the forced weight is not one, the whole deposit is rounded by
  chance, the other factors of a sample's weight with it (a multi-emit
  variation's); the plain render truncates those. A difference of under
  half a hundredth a sample, on a combination not measured.
- The Paths panel and PathMap on an xaos plan, and importance sampling
  beside it, are not exercised. The web's forward planner has not been
  run in a browser with xaos. Not seen in the app:
  `output/ladder/nonlinear-xaos.fae` is the nonlinear flame with the
  gate's mixed xaos (`write_the_nonlinear_flame_to_try`).

## 11. Step 3: draws inside variations

### What stands in the way, counted (2026-12-14)

Of the 59 flames of the corpus no planner takes, post-symmetry refuses
16. The other 43, by what of their maps the ladder does not take
(`which_flames_the_ladder_plans` prints it per flame):

| what | flames | the variations |
|---|---|---|
| a draw, no state | 19 | blurs (`blur`, `gaussian_blur`, `pre_blur`, `blur3D`, `zblur`); curves and surfaces drawn at random (`chladni`, `chladni_disc`, `cymatics3d`, `maurer_rose`, `spirograph3D`, `yplot3d_wf`, `seashell3D`, `rays`); a branch drawn at random and not declared as arms (`julia3D`, `julia3Dz`, `juliac`, `julian3Dx`, `hypertile3D2`) |
| a draw and state kept between iterations | 14 | `subflame_wf` (7), `sphere_packing` (3), `von_dyck` (2), `honeycomb`, `su_mobius` |
| nothing listed | 10 | the Moran and Halayka presets and two local files. Looked at since: each is ONE transform whose single Rhai variation is the whole system (it draws its own maps), so a word of transforms says nothing about it. They belong with the row above |
| finals or linked transforms (7 of the above have them too) | | |

### The plan

**3a. A seed for every step, so the ladder can sample such a flame.**
The ladder's moves hold a sample's newest symbols fixed and redraw the
rest; that is only a move of the sample if the kept symbols' maps are the
same maps afterwards. The planner's kernel seeds its generator once per
entry, so a kept step's draws change with how many draws the redrawn
steps used. A step of a ladder word becomes a symbol AND a 16-bit seed
(the upper half of the word's `u32`, which nothing uses: a transform is
8 bits, an arm 8); the kernel reseeds its generator at each step that
carries one, and a word without seeds -- every other planner's -- is
evaluated exactly as before. A move keeps a head's seeds with its
symbols.

**The plan stays words of symbols.** The seeds are dropped when the heads
are cut: a plan's word is its symbols, its probability the product of
their chances as before, and the render's replay draws afresh from its
own stream as it already does. That is unbiased whatever the draws do --
a forced sample is the game's own next steps -- and what the draws cost
is efficiency: the share of a word's forced samples that land in the
view, which the ladder already measures (`eff`: the light through the
word over its probability) and `Cylinders::speedup` already counts.

What to expect, before measuring: a blur many steps back is contracted
to under the view by the maps after it, and costs nothing. A blur in a
word's newest steps spreads the word's samples wider than the view; such
words are many (every older symbol makes another, though nothing before
a blur matters) and each lands rarely. A branch drawn at random lands a
word's sample in the view only when every branch that matters is drawn
again: about one in (branches) to the (such steps).

**3b, after 3a is measured.** In the order the numbers ask for:
- *A word cut at a step that forgets its input* (a blur: the same output
  whatever came before). Everything older is no part of the word, so one
  word stands for all of them and is found at once. Which steps forget
  can be asked of the kernel (the same seed on two points), with nothing
  written per variation.
- *Low-landing words drawn less* (`Cylinder::draw`, which the walk's plans
  use already), or left out and counted as unfound, where they carry
  little of the view's light.
- *Draws as coordinates in the plan too*: a word naming a box of a step's
  draws, the replay drawing inside it. That would make a random branch an
  arm without a declaration; it needs the generator's first draws of a
  step steered in the shader, and is the larger change. Only if 3a's
  efficiency on the branch-drawing flames says it is needed.

**3c. State** (`subflame_wf` and the group walks): the forced replay must
run on a copy of the thread's state, and a start point must carry one.
After 3a and 3b.

**The gate** is step 1's: a flame with draws planned as the app plans it,
drawn through the plan, against the plain render by density; with the
efficiency and the estimate of unfound light read beside it.

### 3a, as built and measured (2026-12-14): right, and mostly not worth it

**Built.** A step of a ladder word carries a 16-bit seed above its symbol
where the flame's maps draw (`ladder::draws`); `plan_eval.wgsl` reseeds
its generator at a step that carries one and applies the symbol below it,
and a word without seeds is evaluated as before. A move keeps a head's
seeds; a head is remembered by its symbols alone. `ladder::takes` admits a
variation that draws -- **behind `ladder::TAKES_DRAWS`, which is off**:
in the app such a flame is refused as it was.

**Measured** (`a_planned_render_with_draws_is_the_untargeted_render`,
with the switch on): the nonlinear flame with a jitter (`gaussian_blur`
0.05 beside one transform's maps), with a noise before one transform's
maps (`pre_blur` 0.05), and with a fourth transform that is a `blur`
alone; and the six presets with draws the ladder then takes (Square Tile,
the Chladni and Cymatics presets); zooms 20 to 3,000.

| flame | plans worth drawing (speedup over 1) | their speedup | the whole view, plan over plain | planned in |
|---|---|---|---|---|
| jitter | 3 of 4 zooms | 3.4, 4.8, 5.5 | 0.9998-1.0036 | 5.7-8.9 s |
| pre-blur | 3 of 4 | 1.3, 2.3, 3.4 | 0.9964-1.0019 | 5.3-10.3 s |
| blob | 1 of 4 (and no plan at 3,000) | 1.3 | 1.0033 | 2.9 s |
| the six presets | none (19 plans; 5 views with no plan) | 0.0-0.8 | not judged | 0.7-23 s |

- **It is right.** Every plan the app would draw is the plain render,
  none past 2.4 of its standard errors; and in the first run, which
  judged every plan, the whole view's ratio was within noise for all of
  them. A word of symbols replayed with fresh draws is the game's own
  next steps, as expected.
- **It is mostly not worth it.** Where a deterministic flame's plan at
  3,000 is hundreds to thousands of times the plain render, these are 1
  to 5 times, and under 1 on every preset. A jitter of 0.05 is fifty
  views wide at zoom 3,000: a word pins its sample to the jitter's
  width, not the view's, so the plan's mass stops falling (0.014 at 500
  and at 3,000) while the view's light keeps falling. On the presets a
  transform that is a curve or a blur drawn at random lights the view by
  itself; words that hold it in their newest steps land almost never and
  are most of the plan's mass (0.4 to 1.0).
- **The search does not settle.** The heads are many and each found once
  (every older symbol makes another head, though nothing before a blur
  matters), so the unfound estimate stays up, the head is cut short (2
  to 5 symbols on the presets) and planning runs to its last run: seconds,
  23 s on Square Tile.
- **The gate judges only plans the app would draw** (`Must::BeWorthIt`):
  a plan whose samples nearly all miss gives 8 replicates too few samples
  in a block to compare.

**What the numbers ask for.** Not a better search over symbols: the
light is there, and a word of symbols cannot say where its draws must
fall. Two cases differ:

- *A step that forgets its input* (a blur or a curve drawn at random,
  alone in its transform; which transforms do is measured below). Everything before it is no part of the sample, so the
  words that matter are short -- that step and the few after it -- and
  what lands them is where the step's own draws fall. A word that names a
  **box of that step's draws**, the replay drawing inside it, lands; its
  probability is its symbols' times the box's size, exactly, with nothing
  written per variation. This is the walk's "a blur drawn where it
  lands" (`Cylinder::cond`), for any such step.
- *A jitter on a map that keeps its input.* Where the jitter must fall
  depends on everything before it, to the view's precision; the pairs of
  (history, box) that reach a view are too many to list (tens of
  millions at zoom 3,000, by a rough count of the boxes). A plan of words stays
  at the jitter's width there, which is what was measured. Below a
  jitter's width a flame has no structure to zoom into, so this is the
  smaller loss.

So step 3b is the first: forgetting steps found by asking the kernel,
their draws steered into boxes, the words cut at them.

### 3b, first part (2026-12-14): steered draws in the kernel, heads cut where a step forgets

**A generator whose next two draws are given** (`ct_rng_steered`,
`replay.wgsl`). The shader's generator returns a permutation of its state,
so the state whose next output is a wanted value is that permutation
undone, and the increment that carries the first state to the second
makes the second draw a wanted value too. Nothing in the generator or in
any variation changes. Checked against the generator's arithmetic for
200,000 values. Only two draws can be given: the generator has two words
of state.

**A step's draws are coordinates now.** In place of 3a's seed, a step of
a ladder word has a second `u32`: the first draw's cell of 65,536 and the
second's (`ct_rng_at`; the kernel's mode 2, `PlanGpu::endpoints_drawn`).
The ladder samples as in 3a; what changes is that a step's first two
draws can be read off a sample, and held to a box.

**Which steps forget, and what two draws pin**
(`which_steps_forget_and_what_pins_them`, an experiment that prints; 53
transforms that draw, over the corpus): the same draws on two points
(the same output: the step forgets its input), and the spread of the
output with the first two draws held to a cell a 64th of the unit square
on a side, over the free spread (about 1/64 = 0.016 where those two
draws place the output).

| | the kinds |
|---|---|
| forgets its input, pinned by two draws (0.02-0.04) | `blur`, `starblur`, `yplot2d_wf`, `yplot3d_wf` |
| forgets, NOT pinned (0.5-0.9) | `gaussian_blur` (five draws: an angle and a sum of four), `pie3D` |
| keeps its input, pinned (0.00-0.03) | `chladni`, `chladni_disc`, `maurer_rose`, `glsl_squares`; and the branches drawn at random, exactly: `julia3D`, `julian3Dx`, `hypertile3D2`, `eJulia`, `cpow3_wf` |
| keeps its input, not pinned (0.5-1.1) | `pre_blur` (the commonest in the corpus, beside `bubble`), `noise`, `radial_blur`, `cymatics3d`, `spirograph3D`, `boarders` |

So two steered draws would place the output of about half the kinds --
and make a branch drawn at random an arm with nothing declared -- and
cannot place the gaussian family, which is most of what the corpus has.

**Heads cut where a step forgets** (built). The kernel is asked, per
flame, which transforms forget (`Starts::forgets`: the same 16 draws on
two points). A head is cut at its newest such step: the samples whose
newest forgetting step is `k` symbols back are one word of `k + 1`
symbols, found by all of them, where each was a head of its own found
once. And **a plan estimated to miss more than 1% of the view's light is
refused** (`UNFOUND_MOST`), nor handed over on the way: before the cut,
Square Tile's plans at one view were estimated 91% to 100% unfound and
were returned all the same, their render 0.3% to 11% as bright as the
plain one. (The estimate said so; nothing acted on it.)

**Measured again** (the draws gate, switch on; the gate's views moved
with the kernel's start points, so these are other views than 3a's
table):

| flame | plans | unfound | forced samples landing | speedup | planned in |
|---|---|---|---|---|---|
| jitter | 629-1,344 words of 8-15 | 0.012-0.017% | 0.83-0.88 | 0.3, 0.9, 2.6, 6.9 | 0.6-2.5 s |
| pre-blur | 625-1,156 of 8-15 | 0.009-0.015% | 0.89-0.94 | 0.3, 0.9, 2.9, 7.8 | 0.6-1.3 s |
| blob | 853-3,785 of 8-15 | 0.003-0.018% | 0.54, 0.21, 0.07, 0.01 | 0.2-0.3 | 0.5-7 s |
| the five gaussian or Chladni presets | 1-18 words | under 0.01% | under 0.02 | 0.0-0.5 | 0.5-5 s |
| Square Tile | refused at every zoom | | | | |

The four plans worth drawing (jitter and pre-blur at 500 and 3,000) are
the plain render: 0.9990 to 1.0014, none past 2.6 standard errors. The
blob's plans are now complete and small, and land 54% of their samples
at zoom 20 and 1% at 3,000: the blur's disc is that much wider than the
view. That is the part only a box of the step's draws fixes.

**Where step 3 stands.** Draws are sampled correctly, the plans are
complete or refused, and for most flames with draws they are not worth
drawing; so `TAKES_DRAWS` stays off. What is left, and what each would
buy on the corpus:

- *Boxes of a forgetting step's draws in the plan* (the plan above): the
  replay steers a word's first step into a box, the word's probability
  its symbols' times the box's area. It needs a plan word that holds a
  box, the box table in the render's shader, and boxes found from the
  samples without clipping the view's rim. It makes `blur`, `starblur`
  and the plot variations land; not `gaussian_blur`. On the corpus: Square
  Tile, and three or four local files.
- *Arms for the branches drawn at random* (`julia3D` and the others): a
  count per variation in `bound::arms_for`, as the armed ones have; or
  the same boxes at any step of a word, which is a larger search.
- *The gaussian family and jitters*: no plan of words lands them at
  depth. Below a jitter's width there is nothing to zoom into.

## 12. Post-symmetry (2026-12-15)

The order changed on 2026-12-14: the rest of step 3 (boxes of a step's
draws) is parked, plans that follow the view came first
([plan-reuse.md](../archive/projects/plan-reuse.md)), and then post-symmetry and the climb
past 1e5.

### What it hides, counted first

`what_post_symmetry_hides`: the corpus's 16 flames refused for
post-symmetry, each planned as if it had none. **None would be planned**:
9 are the walk's and it refuses them, 3 have no invariant ball, 4 no
bound, and the ladder takes none of them (draws, state, finals). As with
colour and xaos, the refusal stood in front of other reasons; lifting it
opens no flame of the corpus by itself. What it opens is a flame with a
symmetry on maps a planner takes -- an affine flame turned about a point,
which is a common thing to make.

### As built

Post-symmetry is not part of the dynamics: each sample is plotted
several times, turned about a centre or shifted, turned and mirrored
(`post_symmetry_copy`). Every copy is an isometry, so a disc's copy is
the disc about its centre's copy.

- **`scene::copies::Copies`**: the copies on the CPU, in f64, step for
  step as the shader makes them.
- **A plan holds the words some copy of whose image reaches the view.**
  The forward planner's test of a word's disc against the view, and the
  ladder's test of a sample against a level's disc, ask it of the nearest
  copy (`copies::nearest`). The kernel plots a forced sample through
  every copy, as it plots any sample; nothing in the shader changes.
- **Such a plan is replayed in the world's coordinates**, never composed
  and never in offsets (the composed arm packs a word about the view,
  which the copies turn about another point). So it resolves to f32, as
  the ladder's and the colour-carrying plans do.
- **The inverse walk declines it** (`NoCylinders::PostSymmetry` is now
  the walk's refusal alone): it pulls one disc back through the flame's
  inverses, and a view is then every disc a copy of which is the view's.
  The ladder may take such a flame instead.
- The renderer's plan key holds the symmetry's kind, order, centre, shift
  and turn: each is another plan.

**Found on the way: the walk planned xaos on the web's path.** Step 2
made the walk refuse xaos in `plan_proven`; `plan_sliced` -- the walk as
a task, the web's way and the desktop's under `set_plan_in_task` -- went
on to it, with the walk's by-weight probabilities under the kernel's
xaos deposit. It refuses there too now, and post-symmetry with it.

**The gates.**

- `scene::copies`: every copy keeps distances; a point symmetry's copies
  close after `order` turns; an axis's two copies mirror in its line.
- `a_flame_that_cannot_be_targeted_says_so`: the gasket turned in three
  about a point, at a view off the centre -- its plan's words are exactly
  the union of the plans the gasket alone has for the three discs a copy
  of which is the view, and more than the view's own.
- `a_planned_render_under_post_symmetry_is_the_untargeted_render` (GPU):
  an affine flame (the forward planner's) and the nonlinear one (the
  ladder's), each turned in three about a point, mirrored in the X axis
  with a shift and a turn, and in the Y axis; zooms 20 to 3,000 about
  where the first copy of a point of the attractor is plotted:

  | flame | the whole view, plan over plain |
  |---|---|
  | affine: point, x axis, y axis | 0.9976-1.0008 |
  | nonlinear: point, x axis, y axis | 0.9990-1.0006 |

  All 24 judged, none past 3.5 standard errors (0.9976, the affine flame
  mirrored in the Y axis at 3,000).
- The library's tests (2,500 pass), the ladder's and the xaos gates, the
  web build.

**Not done:** the walk under post-symmetry (pulling back each of the
view's discs, and one antichain over them); a plan past f32 under it.
Not seen in the app.

## 13. Step 4: past f32 (the plan, 2026-12-15; items 1 to 4 and 6 built)

### Where f32 stops what was built

- **Drawing.** A plan that is replayed in the world's coordinates -- the
  ladder's, and since steps 2 and section 12 any plan that carries
  colour, has xaos or post-symmetry -- plots positions formed in f32.
  From about 6e4 the picture shows the stripes any plan without
  references has (tracker C1): a pixel is then under an f32 step.
- **Planning.** The ladder's kernel lands its samples in absolute f32
  and stops where the walk's GPU planner does: a view of radius under
  2e-6 (`GPU_PLAN_RADIUS`), a zoom of about 2e6 (`SampledTooDeep`).

The walk's plans pass both by **references**: a word's forced samples are
carried as offsets from an orbit the CPU ran through the word in f64,
each map applied as its forward difference `F(Z + d) - F(Z)` formed
without the subtraction (`replay_delta.wgsl`, `scene::forward_delta`).
Those differences are written by hand, for nine kernels (the root, the
spherical, bubble, hemisphere, disc, blob, elliptic, splits, cylinder),
each alone in its transform or summed with an affine. Carrying an offset
by a Jacobian instead was measured and dropped (P9).

### What is already there for a general form

Found by reading, not built here (`rhai-planners`, C3, for Rhai
variations that declare an inverse):

- `lang::delta::variation_difference`: a variation's forward difference
  **derived from its own source**, by the rules the escape engine's
  perturbation uses (a product, a quotient, a power, exp, log, sqrt, the
  trigonometric functions, each by its difference form).
- `lang::wgsl::difference_kernel`: that difference as a function the
  offset replay calls (`fd_user_dif`).
- The interpreter runs both the variation and its difference in f64, for
  a reference orbit (`user_inverse::UserKernel::forward_difference`).
- The offset replay has a kernel kind for it (`Kernel::User`), as one
  kernel of a transform.

Every built-in has a Rhai twin (640 of 647).

### Counted: how many differences derive

`which_variations_derive_a_difference`, over the registry's twins:

| | variations |
|---|---|
| a difference derives, and lowers to WGSL that validates | **377** |
| the difference does not derive (a branch on the point, a floor or a modulus, a value carried) | 263 |
| no twin | 7 |

Of 32 of flam3's own checked by name, 27 derive (linear, sinusoidal,
swirl, horseshoe, spherical, julia, julian, bubble, disc, handkerchief,
heart, polar, curl, exponential, bent, fisheye, eyefish, cylinder,
tangent, cosine, blob, pdj, cross, ex, diamond, hyperbolic, spiral); not
waves, popcorn, power, rings, fan. So references need not be the nine
kernels': for 58% of the registry the form is there to be derived, with
nothing written per variation.

### What is to build, in order

1. **A built-in's derived kernel, forward only.** Today a derived
   difference comes with a declared inverse (`user_inverse`). The same
   pair -- the twin's transformation and its difference, as programs for
   the interpreter and as WGSL -- for any variation whose twin derives,
   with no inverse. Gate, on the CPU: for every such variation the
   difference at small `d` is `F(Z + d) - F(Z)` taken in big floats.
2. **A transform as a sum of them.** The replay's row is an affine, one
   kernel, or one kernel summed with an affine. A general transform is
   its pre-affine, a weighted sum of variations, its post-affine; the
   difference of a sum is the sum of the differences. A row kind for
   that: a generated function a transform, in the shader the flame is
   built with. A transform with a variation that does not derive keeps
   its steps absolute, as a user kernel without a form does now.
3. **References for words no walk made.** `Backward::word_refs` runs a
   word's orbits in f64 through the walk's own maps and picks where the
   absolute steps stop. The same for a flame the walk does not read:
   the maps the interpreter runs, the start points the ladder's samples
   give (each head has the points it was found at).
4. **Drawing a ladder plan through them**: the first thing to see --
   the nonlinear flame at 1e5 to 2e6 without stripes. Gate: the offset
   replay against f64 per sample, as the walk's has
   (`the_offset_replay_holds_per_sample`), and the picture against a
   long plain render where one can still be made.
5. **The colour beside the offsets** (step 2's left-over): a word that
   carries colour runs its colour flow on a second, absolute pass.
6. **The climb itself in offsets**, past 2e6: a sample is its head
   applied in offsets from the head's reference, its older symbols
   absolute before it; a level's test is of the reference's end plus the
   offset, in f64.

Items 1 to 4 are one deliverable (deeper pictures of what the ladder
already plans); 6 is the larger half. Each of the corpus's ladder flames
would need its variations among the 377: to be counted with item 1.

### What this does not reach

The 263 variations with no derived difference (among them every one that
draws by a branch on its point), state, and the flames nothing plans at
all. The corpus's 59 unplanned flames are not what this step is for: it
deepens the flames already planned.

### Item 1 as built (2026-12-15)

`variations::derived::Derived::of(name)`: a built-in's map and its
derived difference, as programs the interpreter runs in f64 and the
difference as WGSL, from the twin alone -- no inverse asked for. A map
that draws reads its draw from the colour channel, as a user kernel's
does (`delta::draw_as_color`), so the map and its difference are taken at
the same draw. Nothing draws with it yet.

**The gate, on the CPU** (`each_derived_difference_is_its_maps`): for
each of the 377, at eight points of the plane and offsets of 3e-4 and
2e-8, the derived `F(Z + d) - F(Z)` against the map taken twice in f64
and subtracted (which still gives eight digits at the smaller offset; a
big float was not needed for it). A step that crosses a branch of the map
is left out: the form is of one branch.

| | variations |
|---|---|
| agree to 1e-5 of the difference | **375** |
| disagree | 0 |
| not judged | 2 (`circular`, `circular2`) |

The two not judged are a hash of the point (`sin(12.9898 x + 78.233 y) *
43758.5453`, its fraction an angle): a step of 2e-8 turns the point by
0.2 radians, so every sample looked like a branch crossing. Their form
is one branch's and would hold only for offsets under about 1e-11; a
replay should keep them absolute. To be excluded by name in item 2.

**Counted: the planned flames it could carry**
(`which_planned_flames_derive_their_differences`; the corpus's 128
flames by what plans them at a view of everything, and of each kind
those with every variation of every drawn transform among the 377):

| what plans it | flames | every difference derives |
|---|---|---|
| the forward planner, composed (affine: needs none) | 11 | 11 |
| the forward planner, replayed | 13 | **10** |
| the ladder | 5 | **4** |
| the walk, replayed (references of its own, for nine kernels) | 40 | 26 |
| none | 59 | 5 |

(Counted again with the rule items 2 to 4 built, below: 11.) So of the
18 flames whose plans stop at f32 today, 14 could be carried by derived
references: Plastic, Spherical3, Cup, br7, the two Schottky
flames, spherical, the cpow3_wf, hypercrop and swirl3 smoke flames
(forward, replayed); Flower, simple3, simple-linear, murl (the ladder).
What keeps the planned others out: `pre_blur` (15 flames, nearly all the
walk's, which has its own references), `flower_db`, `swirl3D_wf`,
`yplot2d_wf` (one each).

### Items 2 to 4 as built (2026-12-15)

**A plan the forward planner or the ladder makes is carried past f32**,
where the flame's variations have derived differences. Not seen in the
app yet.

- **`scene::carried`.** A transform is its pre-affine, a weighted sum of
  variations, its post-affine; the difference of the sum is the sum of
  the differences. `Carried::of(flame)` holds each transform so, in f64,
  run by the interpreter: `forward`, `difference`, a Jacobian (a column an
  offset of 1e-9: the differences cancel nothing).
- **A row a transform, kernel 10** (`Carried::rows`): the walk's row,
  with at its end a block `[parts, (id, weight, values' offset) a part,
  the values]`. `forward_delta::replay_delta_derived` splices each
  variation's derived function into `replay_delta.wgsl` and a loop that
  adds the parts up. The shader has them only where the plan drawn is
  such a plan (`Cylinders::derived`, the constant `cylinder_derived`): the
  walk's shaders, and every shader dump, are what they were.
- **References as the walk makes them** (`Runs::word_refs`, a port of
  `Backward::word_refs` without its blurs and finals): the word run in
  f64 from points of the attractor (the game the maps play, by weight or
  the xaos chain) until some land within two radii; `m` where an absolute
  step's error first misses the plot's tolerance along every landed
  orbit; a reference a cluster at `m`, four at most.
- **One place** (`Cylinders::plan_inner`): any plan that is replayed and
  has no references is carried (`carried::carry`). The table, the
  kernel's offsets arm and the relative plot are the walk's, unchanged.

**What is carried**: a flame every drawn transform of which sums, in the
normal phase, variations that draw nothing, keep no state, read neither
the colour nor the running sum, and derive (a z-only variation --
`flatten` -- is nothing in the plane and is skipped). Not: the walk's
flames (their references are their own), finals and linked transforms,
post-symmetry, a variation that writes the colour.

Counted again with this rule (`which_planned_flames_derive_their_differences`):
of the corpus's 18 flames whose plans stopped at f32, **11 are carried**,
not the 14 item 1 guessed from the differences alone.

| what plans it | flames | carried | the others |
|---|---|---|---|
| the forward planner, replayed | 13 | 8 | 2 draw (`noise`, `cpow3_wf`), 2 write the colour, 1 `pre_blur` |
| the ladder | 5 | 3 | Flower (`julian`: an arm), `flower_db` (reads its transform) |

**The gates.**

- `a_transforms_difference_is_its_maps` (CPU): a transform's difference
  against its map taken twice, its Jacobian against the difference, the
  rows' layout, and what is refused.
- `a_derived_offset_replay_holds_per_sample` (GPU; the walk's
  `the_offset_replay_holds_per_sample`, for these plans): a plan's words
  on the GPU through the render's own replay -- absolute to `m`, then the
  plain replay and the offsets -- from points of the attractor, against
  f64 from the same points. Error in pixels of a 1280 x 720 frame, the
  99th percentile:

  | flame (planner) | zoom | the f32 replay | in offsets |
  |---|---|---|---|
  | nonlinear (ladder) | 1e4 | 0.15 | 0.0007 |
  | | 1e5 | 1.4 | 0.0055 |
  | | 1e6 | 14.6 | 0.0035 |
  | a post-affine and `curl`'s parameters (ladder) | 1e6 | 8.2 | 0.0003 |
  | nonlinear, xaos that cycles (ladder) | 1e6 | 12.8 | 0.0005 |
  | affine under xaos (forward) | 1e6 | 6.0 | 0.0001 |
  | | 1e8 | 714 | 0.0002 |
  | | 1e10 | 10,509 | 0.0002 |
  | | 1e12 | 946,481 | 0.013 |
  | `schottky1`, of the corpus (forward) | 1e6 | 41 | 0.0008 |
  | | 1e8 | 2,800 | 0.0003 |

  At 1e2 the f32 replay is within 0.005 px of the CPU's maps on every
  flame: the interpreter's transforms are the shader's. `schottky1` has
  rare samples up to 0.6 px off (its worst, at 1e4), which the f32 steps
  before `m` show too.
- The references cost 0.1 to 120 ms a plan (3,315 words: 119 ms), and are
  the same made twice.
- The density gates, whose plans now draw through the offsets arm where
  the flame is carried: `a_ladder_planned_render_is_the_untargeted_render`,
  `a_planned_render_under_xaos_is_the_untargeted_render`,
  `a_planned_render_under_post_symmetry_is_the_untargeted_render`. The
  library's tests (2,501), the plan-reuse gates, the web build.

**Found on the way: the plain render is what is off at a block's edge.**
The xaos gate failed on its cycling flames with the view's light right
and a few blocks about the centre trading it. Measured
(`which_render_is_right_at_a_blocks_edge`): the affine flame's game
played in f64 on the CPU, 4e8 steps, each block's share of the view's
light, against three renders -- in the game's own noise:

| view | the carried plan | the same plan, no references | the plain render |
|---|---|---|---|
| zoom 100, a block corner on a point of the attractor | 2.2 | 59,070 | 59,100 |
| zoom 500, the same | 1.2 | 59,034 | 58,900 |
| zoom 500, 0.37 px off the corner | 1.6 | 18.8 | 19.3 |
| zoom 3000, off the corner | 1.2 | 1.0 | 1.5 |

The carried plan is the game's in every block. Both f32 renders put light
in the neighbouring block where the attractor gathers at an edge: they
plot 0.005 to 0.05 px off at these zooms, which had never shown while a
plan and the plain render shared the arithmetic. **So the gates' judge
was changed** (`judge_about`), and this is a change to a gate:

- the view is centred 0.37 and 0.29 px off the attractor's point, so the
  frame's centre -- a corner of four blocks -- is not on it;
- a block far off (past 5 standard errors) counts only where the nine
  blocks about it are too (past 3): light moved across an edge leaves
  them as bright, light a plan misses does not. Every block it excused
  in the three gates had its nine within 2.2.

Where the light lands, to a tenth of a pixel, is the per-sample gate's.

**Not done.**

- The ladder still PLANS in f32 and stops at 2e6 (`SampledTooDeep`):
  item 6. So the ladder's flames gain 6e4 to 2e6; the forward planner's
  go as deep as it plans. (Item 6 is built, below: to about 1e12.)
- An arm (`julian` in a flame the ladder plans), a draw, the colour
  (item 5).
- A plan delivered on the way has no references until the whole one
  lands; the arm changes then, and the picture starts again. (Carried
  too since item 6.)
- The forward planner gives up on `spherical` and `schottky2` at the
  gate's views (`TimedOut`, its node cap): its own limit, met here.

### Item 6, the plan: the ladder's own climb in offsets (2026-12-15)

**Where it stops today.** The ladder tests a sample `x = f_w(s)` against
a level's disc by its end point, which the kernel forms in absolute f32:
off by about 4e-7 of the plane's scale. So a level's radius cannot go
far under that, and `plan` refuses a view of radius under 2e-6
(`SampledTooDeep`).

**The idea.** The same as the render's: a sample's last steps as an
offset from a reference orbit run in f64. A level's test is then of
`(the reference's end - the centre) + the offset`, every term the size of
the level's radius.

- **A reference belongs to a suffix.** It is an orbit in f64 through a
  word's newest `h` symbols, with its bases before each of those steps
  and its end less the view's centre -- the block the render's table
  holds (`WordRefs`). Any sample whose word ends in those `h` symbols and
  which is near one of its bases at step `l - h` can be carried by it.
- **A sample carries the reference it was last tested by.** A move keeps
  the newest `d` symbols and redraws the rest; with `d >= h` the proposal
  ends in the same suffix and is tested by its parent's reference. A
  move that keeps fewer is not made at a level in offsets (a move that is
  never taken leaves the population's law alone; the moves that reach at
  a level keep more than `h`, measured below before it is relied on).
- **References are made from the population**, at the first level in
  offsets and again as the levels shrink (every few halvings, for the
  radius they will serve): samples grouped by suffix; for a group, one
  live sample's whole word run in f64 from its start point
  (`scene::carried`), `m` chosen by the walk's rule, `h = l - m`. A
  sample far from every base of its group's reference at step `m` is
  another piece: it gives the reference another chain (16 at most, the
  shader's bound). A proposal that lands far from every base is refused:
  its offset would be as wrong as f32.
- **The kernel** (a new pass beside `plan_offsets`): a job is a word, a
  start point, and its reference's record and block in a table that holds
  the rows (`Carried::rows`) and the references -- written once a level,
  not once a batch. It runs the word absolutely to `m`, then
  `ct_offsets`, the render's own, and returns the end relative to the
  centre and how far the sample was from the nearest base.

**What stays as it is**: the levels, the schedule, the pilot, the heads
remembered, the plan read off the runs (`assemble`), a word's exact
probability, the estimate of what is unfound. The plan made is then
carried for the render by items 2 to 4.

**Which flames**: those `scene::carried` takes (the rows and the f64
maps are its). The others keep `SampledTooDeep`.

**Not exact, and why that is accepted here.** Refusing a proposal for
being far from a base, or for keeping fewer than `h` symbols, changes
which moves are made, so the ladder's own estimate of the view's share
is no longer the unbiased one. A plan does not rest on it: a word's
probability is the prior's, exact, and the render is unbiased for
whatever words the plan holds. What the moves must still do is FIND the
words, which the held-out estimate (`unfound`) and the gates below
measure.

**Steps, each with its gate.**

1. The pass, alone: words and start points with references made for
   them, on the GPU, against f64 per sample.
2. The climb: `run_with` in offsets under a radius, and `plan` deeper
   than 2e6. Gates: (a) at a zoom f32 still resolves, the climb forced
   into offsets early, its plan against the plain render by density, as
   every ladder gate; (b) deep (1e8, 1e10), on an affine flame the
   forward planner proves, the ladder's plan against the proven one: the
   share of the proven plan's light its words hold; (c) the plan's words
   per sample against f64 through the render's replay (items 2 to 4's
   gate, at those depths).
3. Counted: how long a deep plan takes, and which keeps the deep levels'
   moves use against `h`.

### Item 6 as built (2026-12-15)

**The ladder plans past 2e6, to about 1e12**, for the flames
`scene::carried` takes. Not seen in the app yet.

- **The pass** (`ladder_offsets.wgsl`, `PlanGpu::ladder_offsets`): a
  sample's word absolutely to its reference's `m`, then `ct_offsets`; back
  its end less the centre and its squared distance from the nearest base.
  The references are a table written once a level (`carried::RefTable`).
- **The climb** (`run_with`, `Climb::deep`): a level of radius under
  1.28e-4 of the plane's reach (`DEEP_BELOW`, 64 of the radii f32 stops
  at) is tested in offsets. As the level's population is refilled its
  references are made (`deep_refs`): a sample whose word ends in a suffix
  a reference is of is carried by it, one that is not gives a reference
  of its own -- its word run in f64 from its start (`Runs::reference`),
  `m` where an absolute step's error first misses a hundredth of the
  radius. The population is placed again by them; a sample far from every
  base gives its reference another chain. A move is made where it keeps
  the symbols its sample's reference is of, and taken where it lands in
  the disc within the reference's piece.
- **`plan`** refuses a view past f32 (`SampledTooDeep`) only for a flame
  that is not carried, or under 1e-12 of the reach, where f64's own
  references run out. So plans from about 1e4 on have their last levels
  in offsets too.
- **A plan handed over on the way is carried** (`plan_inner`): past f32
  one without references draws noise, and the whole plan would land on
  another arm of the shader.
- **Words of 48 and 64 before 96** (`WORDS`): a deep view needs a head a
  little past 32, and a word's cost is its length.

**The gates.**

- Step 1, `the_ladders_pass_in_offsets_is_f64s`: the pass against f64
  per sample, 99th percentile 0.0003 to 0.004 px at 1e4 and 1e6.
- (a) `a_climb_in_offsets_is_the_untargeted_render`: every level forced
  into offsets, zooms 20 to 3,000, judged as every ladder plan is. The
  nonlinear flame and the same under xaos: no block past 5. The flame
  with a post-affine and `curl`: eleven blocks past 5 at 3,000, each with
  its nine as bright -- arbitrated below.
- (b) `deep_the_ladders_plan_holds_a_proven_plans_light`: an affine
  flame, the ladder made to plan it, against samples of the view's light
  drawn through the forward planner's proven plan in f64:

  | zoom | the ladder's plan | says it misses | holds | planned in |
  |---|---|---|---|---|
  | 1e4 | 193 words of 16 | 0.006% | 100.000% | 0.5 s |
  | 1e6 | 810 of 24 | 0.006% | 100.000% | 1.1 s |
  | 1e8 | 1,587 of 31 | 0.007% | 99.996% | 11.0 s |
  | 1e10 | 1,513 of 38 | 0.019% | 99.927% | 20 s (its budget) |

  (The proven plan is 3 to 6 words there: the ladder reads longer heads,
  and many.)
- (c) `a_derived_offset_replay_holds_per_sample`, the plans the ladder
  now makes, drawn by the render's replay against f64 (99th percentile,
  pixels):

  | flame | zoom | words | planned in | the f32 replay | in offsets |
  |---|---|---|---|---|---|
  | nonlinear | 1e8 | 1,867 | 3.1 s | 1,521 | 0.0012 |
  | | 1e10 | 1,720 | 6.2 s | 58,891 | 0.0041 |
  | | 1e12 | 75 | 4.9 s | 5.8 million | 0.025 |
  | post-affine, `curl` | 1e8 | 685 | 2.0 s | 623 | 0.0005 |
  | | 1e10 | 985 | 4.6 s | 12,502 | 0.0003 |
  | | 1e12 | 1,985 | 6.9 s | 1.2 million | 0.024 |
  | xaos that cycles | 1e10 | 8 | 3.7 s | 41,183 | 0.0022 |

  At 1e12 f64 itself is at its end (a reference's end less the centre).
- The ladder's other gates, the plan-reuse gates, the library's tests
  (2,501), the web build. `the_app_plans_a_sampled_flame_in_the_background`
  lands its plans in 0.7 to 1.5 s (zoom 20,000 has its last levels in
  offsets).

**Arbitrated: the nonlinear flame's eleven blocks**
(`which_render_is_right_at_a_nonlinear_flames_edges`). The flame's game
played in f64 by the interpreter's maps, 1.2e9 steps, 10.5 million in the
view at 3,000; each block's share against four renders, in the game's
noise:

| | climbed in offsets | climbed in f32 | the same, no references | the plain render |
|---|---|---|---|---|
| the worst block | 4.2 to 5.4 | 4.9 to 5.6 | 52.6 | 52.6 to 54.9 |
| blocks past 4, of 256 | 1 | 1 | 15 to 17 | 19 |

Both plans are the game's when drawn with references, and they hold the
same words (1,201 and 1,200): the climb in offsets finds what the climb
in f32 does. Both f32 renders are off at the edges, as on the affine
flame. **One residual, not explained**: a block at the frame's edge reads
1% high (4 to 5 of the game's noise) in both carried plans, in both runs
(the f32 renders read 5.7% high there). Every word has a reference, of
one chain.

**Counted: where a deep plan's time goes, and the moves not made.**

- At 1e8 on the affine flame with words of 96: 15.4 s, of which 5.4 s in
  the GPU's batches and 0.07 s making 117 references. The rest was
  drawing and copying symbols on the CPU, by a word's length. With words
  of 48: 11 s for 12 runs where 96 gave 8 in 15 s.
- In the levels in offsets 4 to 17% of the moves asked for are not made
  (they keep fewer symbols than their sample's reference is of), and 6 to
  14% of those made land out of their reference's piece and are refused.

**Not done.**

- The time: 2 to 7 s at 1e8 to 1e12 on the test flames, 11 to 20 s where
  the plan is many long words. The CPU's share of a sweep (drawing the
  symbols, copying the population) is most of it and is single-threaded.
- The edge block above.
- Flames that are not carried keep `SampledTooDeep`: a draw, an arm, the
  colour (item 5), finals, post-symmetry.

## 14. A word's weight changed its colour (reported and fixed 2026-12-15)

**Reported**: a Grand Julian at 4e8 (`output/gj-deepzoom-wrong-colors.fae`)
drew distinct blue sections in a teal picture.

**Reproduced** through the app's loop (`what_colours_a_deep_view_has`):
with the plan's learned rates the picture was teal with blue wedges,
without them blue with teal patches. The hue followed what a word
deposits.

**The cause** was step 2's fix for the truncated deposit (section 10):
it rounded a forced sample's SCALE to a whole number by chance and
truncated the colour channels under it. The light was right; the colour
then depended on the weight. This view's palette is dark -- its colour
is (0.034, 0.040, 0.111) as the histogram has it:

| a sample weighing | stores, of its scale | green over blue |
|---|---|---|
| 1 (most words) | 3, 3, 11 of 100 | 0.27 |
| 20 (a word drawn a twentieth as often) | 68, 79, 222 of 2000 | 0.36 |

The plan's words here deposit 1 to 20, and a learned rate moves most of
them off 1 -- so the rates turned most of the picture teal and left the
words that land every sample blue.

**The fix** (`ct_draw`, `ct_round` in `header.wgsl`): a forced sample
writes its weight times what the PLAIN render writes -- each channel
truncated to the histogram's units first, as the plain render truncates
it -- and that is rounded by chance, one draw for all four channels. Each
channel's mean is then exactly the weight times the plain render's: the
light as before, and the colour the plain render's whatever the sample
weighs. The tile scatter does the same from the sample's forced weight,
carried in its spare slot (`accumulate_samples.wgsl`, and the CPU's copy
of it in `high_res.rs`); `ct_emit` is gone. An untargeted shader's text
is unchanged (the dumps did not move).

**The gate**, `what_a_word_deposits_does_not_change_the_picture`: the
nonlinear flame on a dark palette, its plan with every other word
depositing 20, 0.05 and 3, against the plain render and against the plan
drawn at its probabilities. The view's light within 0.1%, the view's
colour the plain render's to four digits, a dense block's colour within
0.3% of a channel. On the code before (run on the default palette, a
dense block's red against the plain render's): off by 0.030 at a deposit
of 0.05, by 0.007 at 20 and 3, by nothing at 1. The reported view reads
(0.0300, 0.0300, 0.1100) in every block, with rates and without.

Not exercised by a gate: the tile scatter's copy and the CPU's. No test
draws a plan through a tiled export; the scatter's text passes the
shader lints and a plain sample (forced weight 0) takes the lines it
always took.

**What this does not settle: the plain render's own colour.** The truer
colour of that view is the teal: rounding every channel by chance with
no truncation gives (0.0342, 0.0399, 0.1113) and a uniformly teal
picture (`output/colours-exact-rates.png`). The plain render stores
every sample's channels in whole hundredths, truncated, so on a dark
palette it loses a share of each channel that depends on the colour --
measured on the gate's palette, (0.0272, 0.0330, 0.1006) stored as
(0.0200, 0.0300, 0.1000): a quarter of the red, a tenth of the green.
That is every untargeted render, not Focused Rendering's; a forced
sample was made to match it so that a targeted picture is the untargeted
one (a colour gate compares them to half a percent, and Focused Rendering
engaging should not change a flame's hue). Storing the colour without
that loss -- rounding every deposit by chance, or a finer unit -- changes
every flame's picture a little and dark palettes visibly: the user's
decision (BACKLOG, decisions).
