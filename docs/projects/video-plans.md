# Focused Rendering in a video: one plan for a run of frames

**Status 2026-12-16:** stage 1 built (section 9); the rest planned. On `deep-zoom-symmetry`.
Asked by the user: plan reuse for video exports, "something similar to
escape-zooms and the reference orbit".

## 1. Today

A video export renders its frames with one renderer
(`animation::export::export_animation`), and each frame goes through
`render_with`, whose `load_config` plans for exactly that frame's view,
inline (`FlameRenderer::update_cylinders`). Read from the code, not
measured:

- every frame pays a whole plan: 2 to 4 s for Julian Disc, 1 to 7 s for
  a sampled flame at depth, however little the view moved since the last
  frame;
- nothing of the app's plan reuse applies: no plan in reserve, no draw
  rates learned from the render, no plan on the way;
- motion blur's moments are not drawn under Focused Rendering (a plan
  is one view's), which this does not change.

A plan the forward search composes (an affine flame) takes under a
millisecond and is not what this is about.

## 2. What the escape engine does

Its reference orbit is kept in a one-slot cache (`escape::reference::
OrbitCache`): "during a continuous zoom the center is unchanged, so one
orbit serves every frame; deepening appends. A pan or precision change
replaces the slot." A request a little off the slot's is served by it,
relocated.

## 3. The same for a plan

A plan holds every word that reaches its disc, so **it is a complete
plan for any view inside that disc** -- what the app's plan in reserve
rests on. In a zoom or a pan the views of consecutive frames lie inside
one another or side by side.

**A run** is consecutive frames that one plan serves:

- the flame's dynamics are the same through it (the renderer's flame
  key: transforms, xaos, post-symmetry, the planner and completeness
  chosen) -- a frame whose flame moves is planned for itself, as today;
- the plan's disc holds every frame's view;
- and it is at most `K` times the radius of the smallest of them, so a
  frame wastes no more than a plan in reserve does in the app (`K` = 2,
  the app's margin).

**The schedule is made from the views alone, before anything is
drawn**: the frames in order, a run extended while the disc about its
views stays within `K` of its smallest. So the same video is planned the
same way on any machine (a plan's limit is already work, not time:
[plan-controls.md](plan-controls.md)). A zoom about a point is then one
plan an octave: 27 plans for a zoom of 1e8, where 2,000 frames made
2,000.

The disc a run is planned for is the disc about its views, not the first
frame's grown: a zoom in ends at the run's centre, a pan runs through
it.

## 4. What sharing a plan costs a frame, and what to do about it

A plan wider than the view lands fewer of its samples in the frame:
measured in the app on Julian Disc, 11 to 24% for a plan of the view and
3 to 6% for one of twice its radius. Two consequences in a video, where
each frame has a fixed count of iterations:

1. **Grain that pulses.** Through a run the landing share falls as the
   view shrinks inside the plan, then jumps back at the next plan. With
   the same iterations a frame the grain would breathe once a run. A
   frame's budget has to be **the samples that land in it**, not the
   samples drawn: the kernel already counts what lands
   (`FRAME_COVERAGE`), so a frame is drawn until that count reaches its
   target.
2. **More samples drawn.** Up to `K^2` of them at a run's end. Against
   that, the rates a plan learns from the render
   ([plan-reuse.md](plan-reuse.md), part D): which of its words land in
   the frame at all, the others drawn rarely. In a zoom in the views are
   nested, so a word that does not land in one frame does not land in
   the next, and what was learned carries through the run. (In a pan it
   does not, and the rates start again.)

## 5. Deepening

The escape cache appends to its orbit as a zoom deepens. The analogue: a
run's plan made from the last run's -- its words cover a disc that holds
the new one, so the planner would start from them and not from the root.
Whether that saves anything is to be measured first: the planners' time
is in their deep levels, and a forward search's shallow ones are cheap.
Not in the first stages.

## 6. Stages, each with its gate

1. **The schedule.** A pure function of the frames' views and flame
   keys; `K`; counted on a zoom, a pan and a zoom with the flame moving.
   Gate (CPU): every frame's view is inside its run's disc and within
   `K`; a frame whose flame differs starts a run; the same frames give
   the same schedule.
2. **The export draws a run with its plan.** The renderer takes a plan
   made for a disc it is told (`show_plan`, a test's today), the frame's
   view its own. Gate (GPU): a frame of a run drawn through the run's
   plan is the frame drawn through a plan of its own, by density; a
   short zoom exported both ways, plans made and time counted.
3. **A frame's budget is what lands.** Gate: through a run the landed
   count a frame is the target, and the grain (a block's variance over
   its mean) does not step at a run's first frame.
4. **Rates through a run** (nested views). Gate: the same frames, fewer
   samples drawn, the same density.
5. Deepening, if stage 2's counts say the plans are still most of an
   export's time.

## 7. For the user to decide

1. **`K`**: 2 (the app's), or wider for fewer plans and more waste.
2. **Stage 3 changes how long a frame takes**: one near a run's end
   draws up to four times the samples for the same picture. The
   alternative is the same iterations a frame and grain that breathes.
   Recommended: the landed count.
3. **How far to go on this branch**: stages 1 to 3 are what make a deep
   zoom video cheap and even; 4 is the speed back; 5 is a maybe.

## 8. Not in this

Motion blur under Focused Rendering. A flame that changes from frame to
frame. Composed plans. The high-resolution still's plan
(`compute_kernel::plan_view`), which is one view already.

## 9. As built

### Stage 1: the schedule (2026-12-16)

`scene::runs`: `schedule(frames, k)` over `Frame { key, view }` gives the
`Run { first, frames, disc }`s in order, every frame in exactly one. A
run is extended while the next frame has its key and the disc about the
run's views and the next stays within `k` of the smallest of them. A
frame without a key (no plan drawn) is a run of one. Nothing in it is
drawn or timed.

The disc about two views is the smallest that holds both, **and a few
ulps of the centres more**: found by the pan's test, where a disc that
held its views in exact arithmetic missed one by the rounding of a
coordinate. Deep that is no small part of a radius (1e-4 of it at 1e12).

Counted (CPU tests, `scene::runs::tests`):

| frames | `k` = 1.25 | 2 | 4 |
|---|---|---|---|
| a zoom about a point to 1e8, 2,000 frames (in or out) | 80 plans | 27 | 14 |
| a pan of ten view radii at 1e6, 1,000 frames | | 5 (200 frames each) | |
| a still, 50 frames | | 1 | |
| a flame that moves every frame, 50 frames | | 50 | |

Each test holds every schedule to: the runs are the frames in order;
a run's frames share a key, lie in its disc, and the disc is within `k`
of each. `k` under 1 or no number shares only frames of the very same
view; a view that is no view shares nothing.
