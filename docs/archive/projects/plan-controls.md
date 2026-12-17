# Focused Rendering: a plan that does not depend on the clock, and controls

> **Archived 2026-12-16** -- finished: merged with `deep-zoom-symmetry` (PR #197). Its settings moved the same day from the Rendering menu to the Rendering panel's Deep Zoom section. Reference: [FOCUSED-RENDERING.md](../../main/FOCUSED-RENDERING.md), [UI.md](../../main/UI.md) (*Rendering*). Leftovers in [BACKLOG.md](../../projects/BACKLOG.md) (*Flame deep zoom*).

**Status 2026-12-15:** built on `deep-zoom-symmetry` (section 7), not seen in the app.
Asked by the user: choose the planner (Auto as today), control how far
beyond the view a plan reaches, how complete it must be and what it may
cost -- and no budget that is a time.

## 1. What is wrong with a time budget

Every planner takes `PlanOptions::budget`, a wall-clock time (20 s on the
desktop, 1.5 s where a plan blocks the page). What hitting it does:

| planner | on the budget | the picture |
|---|---|---|
| the inverse walk | forces its frontier as it stands | the same: complete, less efficient (unless the frontier's references pass the table, and the whole plan falls back to f32) |
| the forward search | keeps its frontier as it stands | the same: complete, less efficient |
| the ladder (sampling) | returns the best plan so far, if it is estimated to miss under 1% | **different**: the plan lacks words, by how many depending on the machine |

Measured on the ladder's gate: an affine flame at 1e10 hit 20 s holding
99.93% of a proven plan's light; a slower machine would hold less. The
ladder is seeded from the flame and the view, so the same work gives the
same plan -- the clock is what breaks that. A still is then not
reproducible, and an animation's frames can be cut differently.

## 2. The budget is work

`PlanOptions::budget` goes; `PlanOptions::work` (`scene::cylinder::Work`)
is counted in what the planner does:

| planner | counted | at the limit |
|---|---|---|
| the inverse walk | points it has pulled back (each level, every point of every word on its frontier) | forces the frontier, as it did on the clock |
| the forward search | nodes expanded | keeps the frontier, as it did on the clock |
| the ladder | runs | returns what it has, marked, if its estimate is under the refusal's; refuses otherwise, saying what it missed |

- A plan stopped at its limit is **marked** (`Cylinders::capped`, which
  `timed_out` becomes) and the panel says so: "complete, less
  efficient" for a proving planner; for the ladder, with what it is
  estimated to miss.
- The clock keeps one job: **a cancel**, when the view has moved on.
- **One exception, stated**: where a plan blocks the page (the web's
  forward search, which has no thread to run on), it is still cut after
  1.5 s. A forward search cut short is complete, so the picture is the
  same; its efficiency is the machine's.
- The same options plan for the viewport and for an export.

**The limits come from one setting**, how complete a plan must be
(`Completeness`, per flame, saved with it): Draft, Normal, Thorough.

| | Draft | Normal (today's) | Thorough |
|---|---|---|---|
| sampling: stops looking when the plan is estimated to miss under | 0.2% | 0.02% | 0.002% |
| sampling: refuses a plan estimated to miss over | 2% | 1% | 0.2% |
| sampling: runs at most | 8 | 24 | 96 |
| the walk: points pulled back at most | 4.2 million | 67 million | 268 million |
| the forward search: nodes at most | 65,536 | 1,048,576 | 4,194,304 |

Set by counting what today's plans take (section 7), not guessed. (The
plan had the walk counted in nodes too; points are what its time goes
on.)

**Not exact, and said**: the ladder's samples are evaluated on the GPU in
f32, and two GPUs can round differently, so a sampled plan can differ in
a rare word between machines. That is inside what it says it misses.

## 3. Choosing the planner

`FractalConfig::cylinder_planner` (`PlanChoice`, saved with the flame,
left out when Auto):

| choice | plans | refuses, saying why |
|---|---|---|
| Auto | as today: the walk for a flame with arms or finals, the forward search otherwise, the ladder where those refuse for want of a bound or contraction | |
| Forward | the forward search (composed or replayed) | a flame with arms or finals: it has no way to say which image a word takes |
| Inverse walk | the walk, with or without arms | a flame the walk's analysis does not read (a variation without an inverse), xaos, post-symmetry |
| Sampling | the ladder | a flame whose maps draw beyond their arms, keep state or have finals; no GPU planner (the web) |

A refusal under a chosen planner is `NoCylinders::Chosen`: the planner's
own reason, and that it was chosen -- never a silent fall back to
another.

The plan's key holds the choice and the completeness: changing either
plans again.

## 4. Controls for the machine

`SystemSettings::focused` (no undo, saved at once), in the Rendering
menu's Focused Rendering submenu (since 2026-12-16 the Rendering panel's
Deep Zoom section, with the flame's deep-zoom settings). None changes what a finished picture
is.

| setting | default | what it is today |
|---|---|---|
| plan beyond the view | 2x its radius (1 to 4) | `STANDBY_MARGIN` |
| keep a wide plan ahead while the view moves | on | the standby plan and `keep_a_wide_plan_ahead` |
| tighten to the view after it rests | 3 s (1 to 30) | `TIGHTEN_AFTER` |
| the render gives way while a plan is made | on | `set_cap_for_plans_ahead` |
| learn each word's draw rate from the render | on | `set_rate_learning` (the `FAE_NO_RATE_LEARNING` switch) |
| the heaviest sample (added 2026-12-16) | 20, the planners' own (1 to 20; 1 is even) | new: `Cylinders::evened`, `Rates::learn`, and a cap on every deposit |
| a video's frames share a plan (added 2026-12-16) | on | new: [video-plans.md](video-plans.md) |
| a frame through a shared plan draws more, to land what its own would | on | new: the same, stage 3 |
| keep the picture when a plan is replaced | on | `set_keeps_picture` (the `FAE_PLAN_RESTARTS` switch) |

The heaviest sample is the one that changes a picture stopped early: at
20 the planners' rates stand, the most samples land, and the paths drawn
less often are grainier until they have had that many times the
samples; at 1 no part is grainier than another, and fewer land
([plan-reuse.md](plan-reuse.md), *The wedge again* and the section after
it). It is also the most any sample deposits: what a negligible or
unmeasured path would deposit beyond it is withheld. It is a plan's
draw rates, so changing it plans again.

Kept inside: the offsets' precision and the f32 limits (a wrong value is
a wrong picture, not a slower one), the rate's floor, the 250 ms before a
plan on the way.

## 5. Order

1. `Work`, `Completeness`, `PlanChoice`; the planners count work; the
   clock out of `PlanOptions`; `capped`. Gates on the CPU: a plan stopped
   at its limit is complete and the same made twice; each chosen planner
   plans what it should and refuses the rest by name.
2. Counted: nodes the corpus's plans take; the Normal limit set from it.
3. The config's two fields, their paths, the plan's key; the Paths
   panel's controls; the panel's line for a plan stopped at its limit.
4. The machine's settings, the renderer's setters, the menu.
5. The ladder's gates again (GPU), the plan-reuse gates, the library's
   tests, the web build; the generated contract if it moves.

## 6. Not in this

Controls for the offsets' precision; a per-flame margin; the walk under
post-symmetry; sampling on the web.

## 7. As built (2026-12-15)

All of sections 2 to 4, on `deep-zoom-symmetry`. Not seen in the app.

**The walk's work is counted in points, not nodes.** The plan said
nodes. Counted on the corpus (`what_plans_take_in_nodes`, the limit
lifted): one flame takes 31,000 nodes a second and another 860, because
a node of Julian Disc holds thousands of points and one of a cylinder's
flame a handful -- a limit in nodes was seconds on one and twenty
minutes on the other. The points a level pulls back track the time
within a factor of ten (0.2 to 2 million a second).

| | the most a plan of the corpus took | in | Normal's limit |
|---|---|---|---|
| the walk | 10.5 million points (random1 at 1e10) | 7.3 s | 67 million |
| the forward search | 185 nodes | under a millisecond | 1,048,576 |

No plan of the corpus took the old 20 s; none meets Normal. Draft is a
sixteenth (4.2 million points: it cuts the three largest), Thorough four
times.

**The walk, chosen, reads a flame without arms.** Its analysis refused
one ("the forward planner is exact here"); chosen, it plans it as it
plans a flame with finals, every transform one arm
(`Backward::cached_chosen`, kept under a key of its own).

**The ladder no longer reads a clock.** Its plan at 1e10 on the affine
flame was cut at 20 s holding 99.927% of the proven plan's light; it now
makes its runs (22.9 s here) and holds 99.940%, the same on any machine.
Its plans that finished inside the old budget are the same plans, word
for word in count (1,587 at 1e8; 1,867, 1,720, 685, 985 on the
per-sample gate). A plan estimated to miss more than it may is refused
with the figure (`NoCylinders::SampledIncomplete`), where it was
"sampling found nothing".

**The gates.**

- `a_plan_stopped_at_its_work_is_the_same_twice` (CPU): the forward
  search stopped at 0, 5, 40 and 400 nodes -- marked, complete, deeper
  with more work, and the same plan made again.
- `a_chosen_planner_plans_or_says_why_not` (CPU): Forward is Auto's plan
  on an affine flame; the walk plans it when chosen; sampling without a
  GPU planner, the forward search on a flame with arms and the walk under
  xaos each refuse with the choice named.
- `a_chosen_planners_render_is_the_untargeted_render` (GPU): an affine
  flame planned by the walk, by sampling and by the forward search, and
  the nonlinear one by sampling, zooms 20 to 3,000, by density against
  the plain render: 16 of 16. Sampling refuses a blur by name; the
  forward search, chosen, refuses the nonlinear flame and nothing plans
  in its place.
- `the_planner_and_completeness_are_saved_with_the_flame`,
  `the_focused_settings_are_the_machines` (CPU).
- The ladder's and the plan-reuse gates (14), the library's tests
  (2,505), the web build.

**Not done.**

- The web's forward search is still cut after 1.5 s where it blocks the
  page (section 2's stated exception).
- The compact (phone) menu has no Focused Rendering settings.
- A capped plan's line in the panel says it stopped; it does not say how
  far through its limit a finished plan got.
- Not seen in the app: the Paths panel's two rows and the Rendering
  menu's submenu were compiled, not looked at.
