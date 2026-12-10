# The Buddhabrot: deep zoom, speed, and formulas as variations

**Status 2026-12-10:** ideas worth investigating, nothing started. What
exists is the shipped Rhai variation `assets/formulas/variation-buddhabrot.rhai`
(engine-work plan A1, step 1; [engine-work-plan.md](../archive/projects/engine-work-plan.md)).
Three directions follow from it: deep zoom by importance sampling (§2),
more speed (§3), and lowering any formula to such a variation (§4,
A1 step 2). Each starts with a measurement or a prototype, not a build.

---

## 1. What exists

The Buddhabrot (Melinda Green, 1993) is the density of the orbits of
`z <- z^2 + c`, plotted on the plane they move in, for `c` drawn at
random and filtered by how the orbit ends (escaped: the Buddhabrot;
bounded: the anti-Buddhabrot). It is a scatter, not a per-pixel picture,
so it lives in the flame engine as a variation, not in the escape-time
engine (the engine-work plan's decision 1).

Each GPU thread keeps one orbit in the variation's per-thread state:

- **Classifying.** A fresh `c` from the launch square is run to learn its
  fate and length, at most Steps per Call steps a call, the point hidden
  meanwhile. Points in the main cardioid and the period-2 bulb (about
  nine tenths of the set) are decided at once (power 2 only).
- **Drawing.** A kept orbit is run again from the start and gives back
  one point a call.

What was measured (2026-12-10, GTX 1660 SUPER, 512 x 512, 1e8 samples,
in-view hits a millisecond):

| Version | hits/ms |
|---|---|
| Classifying whole in one call (crashed the editor: one call could be tens of thousands of steps, and the driver reset the device) | -- |
| Spread over calls, 64 steps a call | 159k |
| ... and the cardioid/bulb skip | 288k |
| ... and 8 steps a call (2, 4, 16 and 256 were slower) | ~560k |

Smaller budgets win because the GPU runs threads in lockstep groups: a
thread drawing its next point waits for its group's classifying threads.

## 2. Deep zoom by Metropolis-Hastings sampling

### Why Focused Rendering cannot do it

Focused Rendering (the flame engine's deep zoom;
[FOCUSED-RENDERING.md](../main/FOCUSED-RENDERING.md)) plans which words
of transforms carry points into the view. It needs every variation to be
a deterministic map of its point, with a forward bound or an inverse
(`variations::bound`, `variations::inverse`). The Buddhabrot variation is
a random sampler with memory that hides most of its calls: there is no
image of the view under a word to plan. This is not a gap to close in
the planner; the two are different kinds of sampling.

### The technique

Zoomed in, almost no orbit from a uniformly drawn `c` passes through the
view, so almost every sample is wasted. The standard remedy is a Markov
chain over `c`: each thread keeps a current `c` and its score `F(c)`, the
number of its orbit's points that land in the view. It proposes `c'` (a
small step from `c`, now and then a fresh draw from the launch square),
classifies it, counts its in-view points `F(c')`, and accepts it with
probability `min(1, F(c') / F(c))` (with the proposal's ratio where it is
not symmetric). The chain then spends its time on the rare orbits that
cross the view.

Its stationary distribution of `c` is proportional to `F(c)`, not uniform.
To draw the true Buddhabrot each plotted point must count `1 / F(c)`;
without that the picture is biased toward the orbits that cross the view
most (often still a pleasing picture, but a different one).

### What the engine lacks

1. **A per-point weight from a variation.** A variation can hide its
   point but not weight it. The flame shader already folds a weight into
   every deposit (`density_weight`; Focused Rendering's `ct_weight`, the
   inverse of a word's draw rate, goes in there), so the deposit side
   exists. A variation output (`weight` in the returned map, beside `z`,
   `color` and `hide`) would feed it.
2. **The 2D view.** A variation can read the 3D camera (`camera_x` ..
   `camera_bank`, `perspective`: the uniform's `camera_*` fields), not
   the 2D flame's pan, zoom and rotation. Scoring `F(c)` needs the view's
   rectangle in the plane the orbit moves in.
3. **Cost.** Scoring runs the orbit a third time (classify, score, draw),
   or the score is folded into the classifying run.

### Known limits and risks

- **f32.** The flame pipeline and the variation's state are f32. Orbit
  points and `c` lose detail past a view about 1e-5 wide; a Buddhabrot
  deep zoom in the escape engine's sense (perturbation, 1e-100) is out of
  reach on this route.
- **Correlation.** Neighbouring samples of one chain are correlated:
  streaks and blotches until many chains have mixed. Thousands of GPU
  threads are thousands of chains, which helps, but burn-in and the
  proposal's step size need tuning (likely tied to the zoom).
- **Unverified:** how much faster it is at a given zoom against uniform
  sampling here. The first prototype should be the Rhai variation alone,
  biased (no weight), at three zooms, measured in in-view hits a
  millisecond and judged by eye against a long uniform render.

### Order of work, if taken up

1. Prototype in Rhai, biased, with the view's rectangle as parameters
   typed in by hand (no engine change). Measure.
2. If it pays: a variation's point weight (the engine change), then the
   unbiased version; compare its density to a long uniform render at a
   shallow zoom (they must agree).
3. The 2D view in a variation's context, so the parameters go.

## 3. More speed

- **Measured and done:** §1's table.
- **Periodicity checking** (Brent's, as the escape engine's interior
  detection): rejects the bounded orbits the cardioid/bulb test misses,
  before Max Iterations. Matters most for the Escaped filter at high Max
  Iterations. Not measured.
- **Fewer wasted calls.** A hidden call is a sample the chaos game spends
  and does not plot. Classifying and drawing in the same call where the
  budget allows (already done for the call that finishes a
  classification) is the cheap part; the rest is the lockstep trade-off
  §1 measured.
- **The escape-time engine as a histogram mode.** Not measured, so no
  factor can be claimed. It would avoid the chaos game's per-sample
  overhead and the hidden calls, but threads would still wait on each
  other (orbit lengths vary just as much), and it gives up what the flame
  route has for free: palettes, direct colour, other transforms beside
  it. Worth a prototype only if the variation proves too slow for real
  use.

## 4. A formula as a Buddhabrot-style variation (A1, step 2)

Step 1 wrote the variation by hand. About two thirds of it is the same
for any map -- the state machine, the launch square, the classification,
the Filter, the hiding, the Steps per Call budget -- and a third is the
map (`buddhabrot_step`). Step 2 would lower an escape-time formula
(`start`, `step`, `escaped`) to such a variation automatically, so any
map gets its Buddhabrot without the boilerplate.

What it needs:

- **The formula's state in the variation's state.** A variation's
  per-thread state is f32 slots; a formula's state is whatever its `start`
  returns. Most fit; whether the maps the outside session cares about do
  (billiards, four-body and point-vortex paths, Chialvo and Rulkov maps)
  is not verified -- none of them is in this repository.
- **Two copies of the state** (the classifying run and the drawing run),
  so twice the slots.
- **A compiler path** (`lang::rhai`): a formula entry lowered as a
  transformation with the state machine around its `step`, its `escaped`
  as the classifier, its `start(pixel)` fed a drawn `c`.

When to build it: once a second map wants a Buddhabrot (the engine-work
plan's recommendation, and the user's call on 2026-12-10: later, not
before the branch merges).
