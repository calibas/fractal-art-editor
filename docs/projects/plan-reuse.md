# Plans that follow the view: reuse, margin, and no restarts

**Status: a draft to plan from (2026-12-14). Nothing here is built.**
Asked: a small pan should not cost a fresh plan; a plan with room around
the view, kept off the GPU; a plan that improves alongside the render
instead of competing with it and then throwing away what was drawn.

This is about Focused Rendering's planners that are slow enough to plan in
the background: the inverse walk, family M, and the ladder
([general-deep-zoom.md](general-deep-zoom.md)). The forward planner's
affine plans cost under a millisecond and are made inline every frame;
nothing here changes them.

## 1. What happens today (read from the code)

All of it is `FlameRenderer::sync_cylinders` and `poll_plan_job`
(`src/renderer/compute_kernel.rs`).

- **A plan is for one disc: the view.** Any pan or zoom is a new key and
  a new plan from nothing.
- **The view must hold still first**: 250 ms (`targeting_settle_delay`),
  then the plan is made on a worker thread.
- **While it is made** the plan on screen keeps drawing (it lights the
  part of the new frame it still covers), or the standby is swapped in,
  or the plain game draws. Partial plans are shown on the way where
  nothing on screen covers the view.
- **There is already a wider plan kept off the GPU: the standby.** Once
  a tight plan lands, a second plan is made for a disc twice the radius
  (`STANDBY_MARGIN`) and held on the CPU. A pan of up to one view radius,
  or a zoom out of up to 2x, swaps it in on that frame. But:
  - it is a second whole planning job at every stop;
  - it is only a stopgap: a tight plan is then made from nothing for the
    new view, and another standby after it;
  - its words are sized for the wide disc, so it lands fewer samples
    (measured on grand-julian: 0.19-0.65 of its forced samples in frame,
    against 0.93-0.96 for a tight plan).
- **Every plan that is applied restarts the picture**
  (`take_plan_arrived`, `app/mod.rs`). The accumulation is normalised by
  one number -- the samples so far times the CURRENT plan's scale -- so
  samples drawn under another plan, or under none, cannot be kept.
- **The ladder keeps, per flame**, its kernel and its start points.
  Nothing per view: every plan climbs every level again.
- **Planner and render share one GPU device.** The governor shortens the
  render's dispatches while a plan is being made.

So a stop costs, on a ladder flame (measured in the app's loop): 0.25 s
waiting, a plan landing 0.7 to 1.5 s after the move -- at which point
everything drawn since the move is discarded -- and the standby still
being made until 1.4 to 2.4 s. On walk flames I have not measured it in
this form; that is step 0.

## 2. What I think

All three asks are right, and they are one design: **one wide plan, held
on the CPU; the plan on the GPU is cut from it for the view; and no plan
change restarts the picture.** The order matters, because the last part
is what makes the other two cheap to use.

### A. A plan change does not restart the picture

A forced sample under a plan of mass `m` is worth `1/m` plain iterations
(`Cylinders::iteration_scale`). Count **equivalent iterations** per
dispatch -- its samples times the scale of the plan it was drawn with --
and add them up; the density is hits over that sum. Hits need no
rescaling: they are counts, and counts drawn at different rates pool this
way exactly.

Then any two plans that are each complete for the view can follow one
another, and so can the plain game (a plan of mass 1): the standby's
samples are kept when the tight plan lands, and what the plain game drew
while waiting is kept too.

- Not kept: a partial plan on the way (it is missing light; mixing it in
  leaves a deficit), and the old plan lighting part of a frame it no
  longer covers. Those restart as today.
- PathMap restarts as today (its per-pixel path ids are a plan's).
- To check: the tone map's sample density, the exact accumulator's
  64-bit count, the readbacks the gates use.

Smallest change, and all the planners gain.

### B. One wide plan at the view's grain; the tight plan is a cut

Plan the wide disc, but stop refining a word when its image fits the
VIEW, not the wide disc. That is more words (roughly the margin to the
power of the attractor's dimension: 2x to 4x at a margin of 2), all of
them small. It lives on the CPU. The plan uploaded for a view is the
words that reach that view: a filter, microseconds to a millisecond.

- A pan inside the wide disc needs no planning at all, and the cut is
  cheap enough to make **every frame of a drag**: the picture stays lit
  while it moves, where today a moving view at depth is the plain game
  and nearly blank.
- The wide plan is remade in the background when the view nears its edge
  (or drifts off its centre), without urgency: the picture is complete
  the whole time, and with A nothing restarts when the new one lands.
- This replaces "tight, then standby" (two jobs a stop) with one wide job
  now and then.
- Per planner: the walk and the forward-bounded planner carry each
  word's disc, so the filter is the planners' own test. The ladder has
  each sample's landing point and head, so its cut is the heads of the
  samples that land in the view.
- Costs to measure before believing it: how much slower a wide plan at
  fine grain is for the walk; the word caps (`MAX_WORDS`, the ladder's
  12,000); how often a drag outruns the wide disc.

### C. The ladder keeps its rungs (zoom, and long pans)

The ladder climbs through discs of radius R, 2R, 4R, ... about the view.
Keep each level's population (about a megabyte each). A new view starts
from the smallest kept disc that contains it:

- a zoom in is one or two more levels below a kept one, not ten from the
  top;
- a zoom out reads a kept level above (its heads are a plan at once,
  from fewer samples, then topped up);
- a pan beyond the wide plan starts from the level that holds both.

A plan's words keep their exact probabilities whatever they were found
from, so reuse cannot change brightness. What needs care is the estimate
of unfound light: runs started from one kept population are not
independent, and the estimate holds runs out against each other.

### D. The plan learns from the render

The kernel can count, per word, how many of its forced samples landed in
the FRAME (an atomic add a sample; the frame-coverage counters already
do this for the whole plan). Read back now and then, that gives each
word's real landing rate for this frame, with no planning work at all.

- Words that land rarely are drawn less and deposit more (the draw
  weights the walk's plans already use; exact since the deposit rounding
  fix). The frame is a rectangle inside the plan's disc -- at 16:9 the
  disc is 1.8x the frame's area -- so this alone recovers what the
  corners cost.
- Updating rates is a small buffer write: no new table, no shader
  change, and with A no restart.
- Unbiased if a dispatch's rates are fixed before it runs and no rate is
  ever zero (a floor).

This is the nearest thing to "a plan that updates alongside the render".

### E. Pacing

With A to D a plan is never urgent, so the planner's GPU work can be
given a small share of each frame (the web's planner is already sliced
this way) instead of running flat out beside the render.

## 3. Order, and what each step shows

0. **Measure today.** For a walk flame, a family-M flame and a ladder
   flame: a small pan, a pan of a view width, a zoom in and out by 2x.
   Time to a complete picture's first frame, time to the tight plan, how
   much drawn work is discarded, what the planner takes from the frame
   rate. (Which flames and moves felt like ten seconds? That is the case
   to measure first.)
1. **A**: no restart between complete plans. Gate: a render that changes
   plan midway is the render that did not, by density.
2. **B**: the wide plan and the cut, the ladder first (its samples make
   the cut trivial), then the walk if step 0's numbers allow. Gate: a
   drag across the wide disc stays lit and stays the plain render.
3. **C**: kept rungs.
4. **D**: rates from the render.
5. **E**: pacing, if the frame rate still dips.

## 4. To decide

- Which flames, which moves, were the slow ones.
- A margin of 2 again, or wider (more words and a slower wide plan, fewer
  remakes).
- Whether a drag should draw through the cut every frame (lit while
  moving), or keep today's plain game until the view holds.
- Where this sits against post-symmetry and the climb past 1e5.
