# Focused Rendering: a plan that does not depend on the clock, and controls

**Status 2026-12-15:** planned; being built on `deep-zoom-symmetry`.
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
| the inverse walk | nodes of its frontier it has taken up | forces the frontier, as it did on the clock |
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
| the walk and the forward search: nodes at most | a quarter | to be measured so that no plan that finishes in 20 s today meets it | four times |

The node limits are set by counting what today's plans take (section 5),
not guessed.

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
menu's Focused Rendering submenu. None changes what a finished picture
is.

| setting | default | what it is today |
|---|---|---|
| plan beyond the view | 2x its radius (1 to 4) | `STANDBY_MARGIN` |
| keep a wide plan ahead while the view moves | on | the standby plan and `keep_a_wide_plan_ahead` |
| tighten to the view after it rests | 3 s (1 to 30) | `TIGHTEN_AFTER` |
| the render gives way while a plan is made | on | `set_cap_for_plans_ahead` |
| learn each word's draw rate from the render | on | `set_rate_learning` (the `FAE_NO_RATE_LEARNING` switch) |
| keep the picture when a plan is replaced | on | `set_keeps_picture` (the `FAE_PLAN_RESTARTS` switch) |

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
