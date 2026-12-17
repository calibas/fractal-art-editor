# Plans that follow the view: reuse, margin, and no restarts

> **Archived 2026-12-16** -- finished: parts A, B (first step) and D, the wedge and firefly fixes and the heaviest sample, merged with `deep-zoom-symmetry` (PR #197). Reference: [FOCUSED-RENDERING.md](../../main/FOCUSED-RENDERING.md). Not started, now in [BACKLOG.md](../../projects/BACKLOG.md) (*Flame deep zoom*): the cut, the ladder's kept levels, pacing.

**Status (2026-12-14): decided -- this first, a margin of 2, a drag drawn
through the plan. Step 0 measured and part A built (section 5); branch
`plan-reuse`.**
Asked: a small pan should not cost a fresh plan; a plan with room around
the view, kept off the GPU; a plan that improves alongside the render
instead of competing with it and then throwing away what was drawn.

This is about Focused Rendering's planners that are slow enough to plan in
the background: the inverse walk, family M, and the ladder
([general-deep-zoom.md](../../projects/general-deep-zoom.md)). The forward planner's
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

## 5. As built and measured

The case reported: **Julian Disc at 80,000** (the walk's; a plan of
42,000 to 107,000 words of 96 symbols). `what_a_move_of_the_view_costs`
(`src/renderer/plan_gates.rs`) runs the app's frame loop through seven
moves of the view and says what was on screen when.

### Step 0: today

| move | lit by a plan that covers the view | the tight plan lands, and the picture restarts | planning stops | frames thrown away, of those drawn |
|---|---|---|---|---|
| arrive | 2.5 s (plans on the way) | 3.5 s | 14.7 s | |
| pan 1/20 of a view | 0.5 s (the standby) | 9.4 s | 20.7 s | 548 of 1,197 |
| pan 1/4 of a view | 0.4 s | 9.8 s | 20.6 s | 576 of 1,193 |
| pan a view | 0.4 s | 8.7 s | 19.7 s | 511 of 1,149 |
| zoom in 2x | at once (the old plan) | 6.5 s | 16.2 s | 360 of 884 |
| zoom out 2x | 0.2 s | 9.4 s | 20.4 s | 491 of 1,137 |
| zoom out 2x again | 0.5 s | 11.8 s | 18.9 s | 666 of 1,162 |

So the ten seconds after a slight pan are not a wait for a plan: the
standby lights the picture within half a second, and nine seconds later
the tight plan lands and **the nine seconds drawn are thrown away**. And
each stop is about twenty seconds of planning beside the render (a tight
plan, 9 s; then a standby, 11 s).

Two things read off it for later parts: a wide plan costs the walk only a
fifth more than a tight one (11 s against 9 s for four times the area);
and putting a plan of 50,000 words on the GPU is the 0.4 s before a pan
is lit (the table is packed and uploaded on the render's thread).

### Part A, as built: a plan replaced does not restart the picture

- `FlameRenderer::equivalent_in_buffer`: each dispatch's samples times
  the scale of the plan it was drawn with, summed. The tone map's sample
  density and the gates' density readback divide by it, where they used
  the samples times the current plan's scale. With one plan throughout
  it is the number it was (to f32 rounding; exactly, with no plan).
- `picture_complete`: whether everything in the buffer was drawn whole
  for the view (the plain game, or a plan whose disc holds the view; not
  a plan on the way, not an older view's plan lighting part of this one).
- `plan_replaced`: a plan put in place of what was drawing restarts the
  picture only where it must -- a partial picture before it, a shader
  change (the load clears the buffer), no plan after it, PathMap, auto
  exposure. The app resets on `take_picture_restart`;
  `take_plan_arrived` still says a plan was applied, as the older gates
  read it.

**The gate** (`a_plan_replaced_mid_picture_keeps_the_picture`): a view's
wide plan for four frames then its tight plan for four, nothing
restarted, against the tight plan for eight, by density in 8 replicates
-- Julian Disc at 300 and 3,000, Grand Julian at 2,000: the whole view
0.9998 to 1.0002, no block past 3.9 standard errors. Counted the old way
the same render would read 0.63 to 0.71 of its density.

**The moves again, on Julian Disc at 80,000:** after the first arrival
no move restarts the picture -- no frames thrown away on any of the six,
where 360 to 666 were -- and a pan is lit at 0.4 s as before. Planning
still runs about twenty seconds a stop; that is part B's.

Checked besides: the three older background-planning gates
(`a_plan_is_made_in_the_background`, `a_standby_plan_covers_a_move`,
`plans_on_the_way_are_shown_until_the_plan_lands`); the library's tests
(2,499 pass); the web build.

Not seen in the app yet.

### What step 0 changes in part B, for the walk

The walk does not carry a word's image (it pulls the view back through
the inverses; a word keeps a few start points, not where it lands), so
the cheap cut of section 2 is the ladder's and the forward planner's,
not the walk's as it stands. For the walk the first step of B is the
order of work, not a cut:

- a move the wide plan covers keeps drawing it, and **no tight plan is
  started while the view is being moved about**; the tight plan is made
  once the view has been still a few seconds, and lands without a
  restart (part A);
- the wide plan is made again, centred on the view, when the view nears
  its edge -- before it is needed, where today the one standby is used
  up by the first move and the next is twenty seconds away.

A true cut for the walk needs each word to say where in the wide disc it
lands (a coarse mask from the walk's own points); to be measured before
it is built.

### This was decided against once (tracker P7, 2026-09-29)

Found after part A was built: the tracker's P7 is this proposal, dropped
for four reasons. Each, against what is built:

- *Levels measures against samples over pixels, which a wide plan's
  samples would skew* (a sixth of them land in the view, two thirds of a
  tight plan's). The count is of what each dispatch stood for, and
  Levels' reference is that count in the CURRENT plan's units, so a wide
  plan's sample counts for the share of a tight one's it lands. Measured
  with Levels on: the tone-mapped picture after a swap has the channel
  means of the tight plan throughout to 0.06 of a grey level, and differs
  from it pixel by pixel as two renders of the tight plan differ (1.3
  against 1.2 grey levels, 1.5 against 1.3, 2.2 against 2.1).
- *Auto exposure scales the whole count by the current coverage.* Still
  true: under auto exposure a plan restarts the picture as before.
- *A third count to keep aligned through every reset path.* It is one
  more number, set and cleared beside `samples_in_buffer` at its three
  sites. With no plan it equals the sample count exactly, so an
  untargeted render cannot be moved by it.
- *Each plan's small errors would blend after a swap.* They do: the
  picture after a swap is a mix of two plans' pictures, each within its
  own tolerance, tending to the tight plan's as its samples come to
  outnumber the rest. Not measured separately from the density
  comparison above.

And P7 judged what would be kept small (1 to 5 s of standby). On Julian
Disc at 80,000 it is nine seconds, and the restart itself is what was
reported.

### Part B, first step, as built: no tight plan while the view is moved

In `sync_cylinders`, once the view has settled:

- **While a wide plan draws all of the view** (`wide_plan_draws`: a whole
  plan whose disc is at most 2.5 times the view's radius), the tight plan
  is not started until the view has been still for `TIGHTEN_AFTER`
  (3 s). It then replaces the wide plan without a restart.
- **A wide plan is kept ahead** (`keep_a_wide_plan_ahead`): where neither
  the plan on screen nor a standby held or being made has room left
  around the view (`WIDE_ROOM`: the view inside three quarters of the
  plan's radius), one is made around the view. A tight plan still being
  made for a view since left is stopped. The tight plan also waits for a
  wide plan in the making, which it used to cut short.
- After a tight plan lands, no second standby is made where one with
  room is held.

**The gate** (`a_covered_move_waits_to_tighten`, Julian Disc at 3,000):
after a pan of a twentieth of the view the standby lights it in 0.2 s,
the picture is not restarted and no plan is started; held still, the
tight plan lands 4.5 s after the move and the picture is still not
restarted.

**Julian Disc at 80,000 again** (moves made as soon as planning rests,
except where held):

| move | lit by a plan that covers the view | plans started | restarts |
|---|---|---|---|
| arrive | 1.4 s (plans on the way) | tight 6.4 s, standby to 17.5 s | 5 (the plans on the way) |
| pan 1/20 of a view | 0.44 s (the standby is put on the GPU) | none | 0 |
| pan 1/4 more | at once | none | 0 |
| pan 1/2 more, and left | at once | a wide plan ahead, then the tight one: done at 19.6 s | 0 |
| zoom in 2x | at once | none (until left alone) | 0 |
| zoom out 2x | at once | none | 0 |
| zoom out 2x again | 0.41 s | as "pan 1/2 more": done at 18.2 s | 0 |

So a slight pan is half a second and no planning, where it was ten
seconds and twenty of planning. Checked besides: the older gates
(`a_plan_is_made_in_the_background`, `a_standby_plan_covers_a_move`,
`plans_on_the_way_are_shown_until_the_plan_lands`,
`a_plan_on_the_gpu_shares_it_with_the_render`, the ladder's app-loop
gate); the library's tests (2,499 pass); the web build.

**What is left of it, in the order the numbers suggest:**

- *The 0.4 s when a plan is put on the GPU* -- **mostly gone
  (2026-12-14).** Timed: of the frame a plan of 50,000 to 95,000 words of
  96 symbols landed on, 160 to 240 ms was copying the plan three times
  (the plan as made, trimmed, and drawn, though nothing was trimmed), 40
  to 60 ms packing its table, 7 to 17 ms the upload. The three are one
  shared plan now where nothing is cut from it (`apply_plan`). A pan onto
  the standby is lit at 0.14 s where it was 0.44 s, and the frame a plan
  lands on is 150 to 180 ms where it was 370 to 420. What is left is the
  packing (it could be done on the planner's thread) and freeing the plan
  replaced.
- *A drag that outruns the wide plan.* A wide plan takes Julian Disc 11 s
  to make; panning further than its room in less than that still ends on
  a view nothing covers. A wider margin costs the walk little (a fifth
  more time for four times the area) but lands fewer samples while it
  draws. Left at 2 as decided; to revisit with the cut.
- *The cut.* A wide plan draws at the landing rate of its whole disc
  until the tight plan replaces it. For the ladder and the forward
  planner the cut is a filter (section 2, B); for the walk it needs a
  mask a word (above).
- *The ladder's kept levels* (C), *rates from the render* (D), *pacing*
  (E): not started.
- Not seen in the app yet.

## 6. Part D next: the plan learns from the render (2026-12-14)

Brought forward, ahead of the cut and the ladder's levels, by two
measurements (`src/renderer/plan_gates.rs`).

**Most of a plan's samples miss the frame**
(`how_much_of_a_plan_lands_in_the_frame`: the share of forced samples
that put a hit in a 1280 by 720 frame):

| | tight plan | wide plan |
|---|---|---|
| Julian Disc at 3,000 | 0.24 | 0.06 |
| Julian Disc at 80,000 | 0.11 | 0.03 |
| Grand Julian at 100,000 | 0.03 | 0.03 |

A plan is made for the view's disc; the frame is a rectangle inside it,
and a word is in the plan if any of it reaches the disc.

**And the misses are in particular words**
(`which_words_a_plans_misses_are_in`: each word applied by the planner's
kernel to 32 points of the attractor). On Julian Disc over half of a
tight plan's probability is in words that landed nothing in the frame
(0.53 to 0.54), and 0.64 to 0.86 of a wide plan's. Drawing each word in
proportion to the root of its landing share (floored at a twentieth)
would land:

| | as drawn | by the root of the share | by the share |
|---|---|---|---|
| Julian Disc at 3,000, tight | 0.25 | 0.66 | 0.73 |
| Julian Disc at 3,000, wide | 0.06 | 0.39 | 0.40 |
| Julian Disc at 80,000, tight | 0.04 | 0.20 | 0.31 |
| Julian Disc at 80,000, wide | 0.03 | 0.17 | 0.24 |

(The kernel's 32 points a word undercount at 80,000, where the render
measured 0.11; and they say nothing of Grand Julian, whose words landed
none of them -- not understood, and not needed: the render's own count is
what the design uses.) So the same picture for a third to a sixth of the
samples, for tight plans and wide ones alike -- which is most of what a
cut would give the walk, without the walk having to say where its words
land.

### The design

- **Count.** The kernel adds one to a counter of its word each time a
  forced sample lands in the frame. The counters live after the three
  frame-coverage words, in that buffer (no new binding).
- **Read.** Every half second or so, as the coverage counters are read.
- **Estimate.** A word's landing share is its hits over the draws it was
  expected to have (the dispatches' samples times the chance it was
  drawn with, summed); kept since the plan was applied or the view moved.
- **Rate.** A word with enough expected draws (256) is drawn at the root
  of its share, between a floor of a tenth and one, times what the plan
  drew it at; its samples deposit one over the rate, as the walk's
  off-probability words do already (and exactly, since the deposit is
  rounded by chance). A word drawn where it lands (a blur's) is left as
  it is.
- **Apply.** The chances words are drawn with and their deposits are two
  runs of floats, side by side in the table; a rate update rewrites
  those, with no table rebuilt, no shader changed, and no restart (part
  A counts each dispatch at its own scale).
- **Unbiased** because a dispatch's rates are fixed before it starts and
  every word keeps a rate above zero. What it costs is that a hit from a
  word at the floor weighs ten: brighter grains early, where such a word
  does land.

Steps: (1) count, read and estimate, changing nothing drawn -- the gate,
that the counts are the frame's hits; (2) rates applied -- the gate, the
render with learned rates against the plain render and against the plan
without them, by density, and the share of samples landing before and
after.

### Part D, as built (2026-12-15)

- **The counters.** Under `CYLINDER_RATES` the kernel adds one to its
  word's counter where a forced sample is in the frame (the line that
  counts frame coverage). The counters follow the coverage buffer's first
  four words; the buffer is made large the first time a plan learns its
  rates (`ensure_rate_counters`, 2 MB), and only its first four words are
  zeroed with each batch now. No new binding; the flag brings the
  coverage binding with it.
- **The table.** A plan that learns its rates is packed with the chances
  its words are drawn by as a run of their own, ending where the deposits
  start (`pack_words_with`), and the kernel picks a word from that run.
- **`Rates`** (`compute_kernel.rs`): what each word is drawn at, how
  often it was expected to be drawn (tallied at each dispatch), the
  counters read every twelve frames (`WordsTracker`), and from the two
  each word's landing share. A word expected 64 draws is drawn at the
  root of its share, between a tenth and one. New rates are written to
  the table and taken as the scale together, before the next dispatch.
- The count starts again when the picture does (the view moved) and the
  rates go back to the plan's own; and where a counter passes 2^30.
- **Not learned:** a composed plan (affine flames: made every frame as it
  is), a plan of more than 524,288 words, a word drawn where it lands (a
  blur's), anything under auto exposure, the exports, and the web (one
  more storage buffer than a browser may allow; not tried).
- On in the desktop app (`FlameRenderer::set_rate_learning`).

**The gate** (`a_plan_learns_its_rates_from_the_render`, Julian Disc at
3,000, six replicates of 160 dispatches, each starting its rates again):

| plan | landing in the frame, as made | learning (the last quarter) | the picture, learned over as made |
|---|---|---|---|
| tight, 19,089 words | 0.238 | 0.684 (2.9 times) | 1.0003 |
| wide, 48,632 words | 0.060 | 0.354 (5.9 times) | 0.9994 |

No block past 3.2 standard errors. The counters' first read, before any
rate, is the share the plan as made lands (0.238 and 0.060): they count
what the picture holds. 17,102 of the tight plan's words end below their
probability, 11,417 of them at the floor.

**In the app's loop on Julian Disc at 80,000**: the tight plan lands 0.41
of its samples where it landed 0.11, and a wide plan swapped in by a pan
lands 0.16 within the first 0.4 s (0.03 before) and 0.32 to 0.34 left
alone. A frame is about a millisecond longer (18 to 20 ms against 17 to
18): the counter is one more atomic add a landing sample.

**What it is not.** A word at the floor that does land deposits ten times
a sample: brighter grains in a young picture, where such a word reaches
the frame after all. Not looked at by eye yet.

### A fault found in the app: the old view's rates on the new view (2026-12-15)

Reported: "glitches sometimes, like sections disappearing", not
reproducible at will, gone after a save and reload.

**The cause.** The rates started again where the accumulation was reset.
A pan or zoom in the app is not a reset: it is drawn in overwrite mode
(the buffer replaced each frame) and ends with
`reset_iteration_counter_keep_buffer`, which keeps the buffer. So the
moved view was drawn at the rates learned of the view left -- a tenth of
its samples wherever the old frame had not reached, which in the
one-dispatch pictures of a drag reads as sections missing, filling in
slowly after. (Not a wrong brightness: every rate is above zero and its
deposit makes up for it. A sparse one.) A reload makes the plan and its
rates afresh. Second, smaller: rates learned a frame before a restart and
not yet in force were put in force after it.

**The fix.** The rates are of a view (`Rates::view`: zoom, pan, rotation
as the dispatch is given them); a dispatch for another view starts them
again, whatever the accumulation does. And a restart drops rates waiting
to be put in force.

**The gate** (`a_moved_view_starts_its_rates_again`): a wide plan's rates
learned at one view, then a dispatch a third of a width over with no
reset. Without the fix it fails with 47,000 of 48,632 words still at the
old view's lowered rates; with it the moved view starts at the plan's own
rates, a read of the old counters still in flight teaches it nothing, and
it learns its own.

Whether this is all of what was seen is not known: the report could not
be reproduced on demand.

### Arriving at a view: plans on the way keep the picture (2026-12-15)

Part A kept the picture across a whole plan replaced and still restarted
it at every plan on the way, taking them for parts of a view. The walk's
are not: each is a whole plan of the view, coarser (tracker P8, and the
gate `a_plan_on_the_way_draws_the_same_picture`). So `plan_replaced` now
keeps the picture under a proving planner's plan on the way and under
the plans that follow it. The ladder's plans on the way say what they are
estimated to miss (`unfound` above zero) and restart as before.

- **Julian Disc at 80,000, arriving:** one restart where there were five
  -- the one where the first plan takes over from the plain game (a
  shader change). The picture builds from 1.4 s on.
- **The gate** (`a_plan_on_the_way_keeps_the_picture`): the first plan on
  the way the app would draw, and the last, each for four frames and then
  the landed plan for four, against the landed plan for eight: the whole
  view 1.0002 to 1.0004 (Julian Disc and Grand Julian at 1,000). A plan on
  the way drawn with another shader than the landed one (with reference
  orbits, or without) is a reload, which clears the picture; the gate
  says so and skips it.

**An older gate at its limit.** `a_plan_on_the_way_draws_the_same_picture`
allows a plan on the way's middle tier 5% against the landed plan. One of
its cases -- the local `random1` flame's first plan on the way, three
faint blocks holding a thousandth of the view's light -- reads 4.8% on
`main` and, over three runs here, under 5%, 5.3% and 6.3%: it passes or
fails by the run. The plan's own reading of those blocks is the same on
both (2.41e-7); the difference is the landed plan's, within its noise,
and possibly half a percent from the deposit no longer being truncated
(general-deep-zoom's fix), which dimmed a plan on the way's weighted
samples before. Left as it is, and said: its tolerance is the user's to
move. The whole view is within 0.11% in every run.

### The wide plan replaced goes back in reserve (2026-12-15)

When a view left alone was given its tight plan, the wide plan it
replaced was dropped and another made for the reserve: eleven seconds of
planning on Julian Disc at 80,000 for a plan just thrown away. The wide
plan replaced still holds the view with room, so it is the standby again
(`poll_plan_job`; the plan is shared, not copied). On the gate's flame
planning now rests as the tight plan lands (4.2 s after the move) where
it ran on to 9.2 s; `a_covered_move_waits_to_tighten` asks for both.

### The render gives way to a wide plan made ahead (2026-12-15)

**What a plan costs alone, and beside the render.** On Julian Disc at
80,000, with nothing else on the GPU: a tight plan 2.3 s, a wide one
3.3 s. In the app's loop behind full dispatches: about 9 s and 11 s. The
planner's round trips wait behind the render's dispatches (tracker P10,
which capped the dispatch at its shortest while a TIGHT plan is made;
the measurements of section 5 were taken without that cap, and so
overstate the app's tight plans).

A wide plan made ahead of the view is waited for too -- the next move
may need it -- so the render gives way to it as to a tight plan
(`FlameRenderer::plan_caps_the_render`). A standby made behind a tight
plan is still not capped; and it is rarely made now.

**Julian Disc at 80,000, with the app's cap** (the measurement now
applies it):

| move | lit | plans done, the render giving way to a plan ahead | ...not giving way |
|---|---|---|---|
| arrive | 1.4 s | tight 4.4 s; standby (uncapped) to 15.3 s | 5.0 s; 16.0 s |
| pan 1/20, pan 1/4 more | 0.14 s, at once | none | none |
| pan 1/2 more, and left | at once | a wide plan ahead, then the tight one: 9.5 s | 14.3 s |
| zoom out 2x past the plan | 0.16 s | 9.0 s | 13.3 s |

While it gives way the render draws a quarter of its samples; what it
draws is kept.

### A flame the ladder plans, through the same moves (2026-12-15)

The ladder's nonlinear flame at 3,000 (`what_a_move_of_the_view_costs`
reads `output/ladder/nonlinear.fae` where the ladder's gate has written
it):

| move | lit | plans | restarts |
|---|---|---|---|
| arrive | 1.0 s | the tight plan at 1.0 s, planning rests at 1.7 s | 1 |
| pan 1/20, 1/4 more, 1/2 more | at once | none | 0 |
| ...and held still | at once | the tight plan 1.8 s after | 0 |
| zoom in 2x, zoom out 2x | at once | none | 0 |
| zoom out 2x past the plan | at once | done at 5.7 s | 0 |

Nothing here asks for the ladder's kept levels yet: its plans are a
second or two, and the moves a wide plan covers cost none.

(A first run of this took over ten minutes and read as planning that
never rests. The machine had gone to sleep under it; run awake it is 25
seconds and every move rests. The measurement now says so itself where
planning does not rest within its hold.)

### Switches, for telling a glitch's cause apart (2026-12-15)

Sections were still seen to disappear in the app after the rates fix, not
yet reproducibly. Two environment variables, read when the desktop app
starts, switch this branch's two changes to what is drawn off one at a
time:

- `FAE_NO_RATE_LEARNING=1`: every plan is drawn as it was made (part D
  off).
- `FAE_PLAN_RESTARTS=1`: the picture restarts at every plan applied, as
  it did before part A.

A glitch that survives both is older than this branch, or is in when
plans are made (part B), which has no switch. In Git Bash:
`FAE_NO_RATE_LEARNING=1 cargo run --release`.

## A learned rate multiplied the plan's own (found and fixed 2026-12-15)

**Reported**: a Grand Julian at 342 (`output/grand-julian-wedge-glitch.fae`)
with a wedge in the middle of a slightly different shade.

**Reproduced** only once the experiment stopped where the app stops, at
the config's `max_iterations` (79 million here;
`what_colours_a_deep_view_has` with `COLOURS_CAP=1`): a dark, grainy
wedge, strong with the learned rates and faint without. Drawn on, it
converges and is gone, which is why the first runs did not show it.

**The cause.** The walk already draws some words (those a blur starts)
at the square root of the share of their replays that landed, and they
deposit one over it (`Cylinder::draw`, down to a twentieth). Part D's
learned rate is the square root of the landing share too -- and it
MULTIPLIED the plan's own. Such a word was then drawn at its share
outright, a twentieth times a tenth, and a hit from it weighed up to two
hundred. Unbiased, but the part of the picture that word carries needs
two hundred times the samples to be as smooth as the rest: under a tone
map with a low gamma, stopped early, it reads as a darker wedge.

**The fix** (`Rates::learn`): the learned rate stands in the plan's
place. A word is drawn at the square root of its measured landing share,
floored at a tenth, whatever the plan had set; a hit weighs ten at most.

| on the reported view, at its 79 million | samples landing | the wedge |
|---|---|---|
| multiplying, as it was | 0.516 | dark and grainy |
| in the plan's place, floor 0.1 | 0.357 | not seen |
| floor 0.25 | 0.252 | not seen |
| floor 0.5 | 0.173 | not seen |

Julian Disc's gains are what they were (2.9 times tight, 5.9 wide:
`a_plan_learns_its_rates_from_the_render`): its words carry no draw rate
of the plan's own, so nothing was multiplied there.

**Left**: without learned rates the walk's own draw rates (down to a
twentieth) show the same wedge faintly at the same limit. That is the
plan as the walk makes it (tracker P3), not this change.

## The wedge again: every word that lands drawn at its probability (2026-12-16)

**Reported again** by the user, on the build with the fix above: the
wedge still there on loading the file, and "still visible in the last
renders you did, it's just more subtle". Both true, and "not seen" in
the table above was wrong: it was read off pictures scaled down.

**Why the fix above did not reach the app.** The app's frame at its full
batch draws about 8 million samples, and the config stops at 79 million:
ten frames. The rates are first read after `RATE_INTERVAL` = 12. So in
the app the picture was drawn with the plan's own rates, the walk's (a
word a blur starts at the square root of the share of its replays that
landed, down to a twentieth), and the fix was never in play.

**A measure in place of the eye**
(`what_colours_a_deep_view_has`, `COLOURS_CAP=1 COLOURS_BATCH=128x1024`):
the picture at its 79 million against the same view drawn on until it
stops changing, by the brightness of each block of 16 x 9. Under a tone
map with a low gamma a part drawn in fewer, heavier hits is darker. Mean
over the five rows the wedge's edge crosses, the four blocks inside it
and the four outside (100 = the finished picture):

| | inside the wedge | outside | the step | samples landing |
|---|---|---|---|---|
| as it was | 43 | 62 | 19 | 0.402 |
| a hit held to 10 | 43 | 62 | 19 | |
| a hit held to 4 | 44 | 61 | 17 | |
| **even** | 35 | 40 | 4 | 0.229 |
| even, no learned rates | 35 | 40 | 5 | |

(The 4 that is left is the picture's own: its density falls across those
blocks, and a sparser part is further from finished.)

**The cause, as it stands.** Any word drawn under its probability
deposits hits heavier than the rest, and the part of the picture it
carries is that much further from finished at any moment. The total
light is right; the eye reads the difference in grain as a shape. Held
to ten or to four the step is the same size: it does not take a weight
of two hundred.

**The fix: no word that lands is drawn under its probability.**

- `Cylinders::evened(heaviest)`, applied to every plan
  (`plan_inner`, `plan_sliced`): a word seen to land (`eff` above zero)
  is drawn at no less than `1 / heaviest` of its probability. A word not
  seen to land keeps the planner's rate: it draws no part of the picture
  to be grainy.
- `Rates::learn`: a word that has landed is drawn at no less than
  `1 / heaviest`; one that has not, in the draws it has had, at the
  floor (a tenth). What the rates learn, even, is which words land at
  all.
- `heaviest` is the machine's (`FocusedSettings::heaviest`, Rendering >
  Focused Rendering > Heaviest sample, 1 to 20), **1 by default: even**.
  Changing it plans again.

**What even costs, measured.** It takes the step away by drawing the
rest of the picture less, not the wedge more: at the same 79 million the
whole picture is about as far from finished as the wedge was (the table:
62 to 40 outside, 43 to 35 inside), because 0.229 of the samples land
where 0.402 did. The words that carry the wedge land as little as a
four-hundredth of their draws, and at their probability they are drawn
up to twenty times as often.
The same picture as before outside the wedge needs about 1.75 times the
iterations. And the rates learn less:

| Julian Disc at 3000 (`a_plan_learns_its_rates_from_the_render`) | as made | a hit held to 10 | even |
|---|---|---|---|
| tight plan: samples landing | 0.237 | 0.684 (2.9 times) | 0.270 (1.1 times) |
| wide plan | 0.060 | 0.353 (5.9 times) | 0.118 (2.0 times) |

Both by density against the plan as made: 144 blocks judged, none over
5.

**Left.**

- `max_iterations` counts the samples DRAWN, so how finished a picture
  is at its limit depends on how much of a plan lands. Counting what
  lands is stage 3 of [video-plans.md](video-plans.md) for a video's
  frames; the viewport's limit is the same question and not decided.
- Such a word's blur drawn only where it lands (`Cylinder::cond`,
  tracker C2b) would make it cheap AND even. None of this view's words
  is drawn so (0 of 6,169); why not has not been looked at.

## The default is the planners' own rates again, and no sample weighs more than the setting (2026-12-16)

**The user's choice**, on the costs above: the heaviest sample is back
at what it was (20: `cylinder::HEAVIEST`, the heaviest the walk's 400
replays make a hit), more iterations being the usual cure for grain; it
is lowered where a view needs it. `evened` at 20 changes no draw rate.

**Reported the same day**: bright white pixels ("fireflies") and dark
seams on a Grand Julian at 4.5 million
(`output/grand-julian-seam-fireflies-glitch.fae`).

**The fireflies were the fix of 2026-12-15 above.** This view's plan has
four words holding 99.99% of its probability that land nothing: none of
a million replays in the walk's long probe, which draws them at a
1,448th of their probability (`backward::rate_of`), and none of 5
billion draws in the render. "The learned rate stands in the plan's
place" put them at the rates' floor, a tenth: 145 times as often. They
took nearly every draw, the picture all but stopped (under 0.05% of the
samples landing, where the plan as made lands 1.1 to 1.7%), and what
did land on the near-empty picture showed as specks.

**The rule now** (`Rates::learn`), a word by what the render has
measured of it:

| the word | drawn, against its probability | its deposit |
|---|---|---|
| lands, and its light matters | the root of its landing share, no less than one over the heaviest sample (and the floor, a tenth) | one over that: whole |
| has landed nothing yet | no more often than the plan drew it, nor than that least rate | one over it, held to the heaviest sample |
| its light is negligible | the root of what its draws have shown -- half a hit, where none has landed, over the draws it has had: ever less often as it lands nothing | held to the heaviest sample |

Negligible: the words drawn under the least rate by their shares whose
light comes to under two thousandths of the picture's
(`cylinder::NEGLIGIBLE_LIGHT`), the least first, each counted at its
upper bound -- three hits more than it has had -- so a word is not
written off for want of draws.

**So the heaviest sample is a cap on every deposit**
(`Cylinders::heaviest`, where a plan is packed and where the rates are
written). A word seen to land whose light matters is drawn often enough
to need none; a word whose light is negligible or unmeasured has what
its samples would deposit beyond the cap withheld. The plan applies the
same rule to the words its own probes measured (`Cylinders::evened`).
**That is a bias, bounded and reported** (`FlameRenderer::rate_held`):
on the reported view the cap withholds 0.0008% of the picture's light.
Where no rates are learned (an export), a word the planner's replays did
not see land is held on the planner's evidence alone -- its bound, not a
measure.

Measured on the reported view, 20 to 25 s of the app's loop:

| | samples landing |
|---|---|
| the build of 2026-12-15, learned rates | under 0.0005 |
| the plan as made, no learned rates | 0.011 to 0.017 |
| now, learned rates | 0.17 to 0.21 |

The gain is the negligible words drawn ever less: the four take 97.5% of
the plan's draws as made.

`a_plan_learns_its_rates_from_the_render`, as before by density (144
blocks, none over 5):

| Julian Disc at 3000 | as made | a hit held to 10 | even |
|---|---|---|---|
| tight plan: samples landing | 0.238 | 0.697 (2.9 times) | 0.271 (1.1 times) |
| wide plan | 0.060 | 0.355 (6.0 times) | 0.063 (1.1 times) |

(Even, a word that has landed nothing is drawn at its probability until
its bound shows it negligible; the wide plan's gain of 2.0 went with
that.)

**The seams were the references' frame, formed in f32** (found by a
subagent, checked and re-rendered here). An offset step reads which side
of a root's branch cut a sample is on off `v + e`, `v` the reference in
the kernel's frame. The shader formed `v = pre * z + t` in f32 from the
f32 base: two products the size of the point that cancel to the
reference's distance from the cut, so that distance was wrong by an f32
ulp of the POINT (3e-8 at unit scale), differently for every word.
Samples within it of the cut were sent an arm away by one word and not
picked up by its neighbour: a dark line (or a bright one) along the
cut's image, made at the last step, so a pixel or so wide whatever the
zoom -- 0.75 px at 4.5 million.

Measured (`backward::what_lands_beside_a_seam`, the plan's words through
the render's own offset steps against f64, on the reported seam):

| | before | after |
|---|---|---|
| samples f64 lands within 3 px of the seam, the GPU over a quarter pixel off | 283 of 2,024 | 0 of 2,060 |
| density on the seam's column, of its row's median | 0.45 | 0.99 |
| the same at four times the zoom | 0.56 | 1.04 |

**The fix**: a replay table's chains hold every reference past the first
in its step's kernel frame, formed in f64 where the table is packed
(`cylinder::framed`; `pack_words_with`, and `carried::RefTable` for the
ladder's). The table's size and layout are the same. The planner's own
offset replays read the same table, so plans change a little (11,568
words to 11,273 on that view).

Eliminated on the way: a strip of the world's (it stayed a pixel at four
times the zoom); f32 `atan2` near the cut and the absolute steps (0 of
422 off); the planner dropping words (`lost` 0; C16 is not in it).

**Not verified**: a conditional draw's chain (its first base is framed
too; this plan has none); Metal and the web.

**Seen and not chased**: at this view, a render through a plan the GPU
planner made and one the CPU made differ by over half in 59 of 10,080
lit blocks of 8 by 8 (3 to 4 between repeats of one plan), the total
light equal to 0.04%; with learned rates the patch looked at is whole,
so it reads as the plan's own draw rates (rarely drawn words), not
geometry. Not established.
