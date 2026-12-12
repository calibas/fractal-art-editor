# The governor's response: hiccups, simulations in a browser, a setting

**Status 2026-12-11:** plan, nothing built. For 0.7.0
([v0.7.0-release.md](v0.7.0-release.md)): first counted not critical (the
governor can be turned off in the Rendering menu), then important enough to
make the next release a larger one (the user, 2026-12-11). One decision is
the user's (§4).

The quality governor holds a target frame rate while the user edits or an
animation plays ([quality-governor.md](../archive/projects/quality-governor.md)).
Three problems were reported on 2026-12-10, on desktop browsers after the
0.6.0 fixes for the iPhone ([WASM.md](../WASM.md), *A lost device on
Safari*).

---

## 1. What was seen

1. **An expensive simulation runs down to one step a frame.** The Coupled
   Turing Lattice (`lattice4`) runs at 10 Steps per Frame and about 120
   fps with the governor off. With it on, it drops at once to 4 steps a
   frame, and to 1 a few seconds later, and still hiccups there. Lenia
   does the same.
2. **A cheap simulation saw-tooths.** Physarum is held at about 5 steps a
   frame, allowed to grow to about 30, then dropped back to 5, about once
   a second.
3. **A flame yields to anything else.** The governor cuts a flame's
   iterations hard whenever the machine is busy with something else: a
   Catalog preview rendering, a shader compiling. It recovers afterwards,
   but it practically stops iterating at any hiccup.

## 2. Why

### 2.1 Simulations in a browser: a loop in the measurement (1, likely 2)

The governor caps a frame's simulation steps at what fits its GPU share
of the frame (`govern_sim`, `GPU_SHARE` 0.7 of the budget), from the
renderer's measured milliseconds a step (`SimRenderer::steps_in`).

In a browser, a submission cannot be waited on. Since 2026-12-09 its time
is measured from submission to the queue's done callback
(`WebStepTiming`, `src/sim/renderer.rs`). That time has a fixed part
besides the steps' own cost: waiting for the page's next turn, and for the
frame's other GPU work. Divided by the step count, the fixed part makes
each step dearer the fewer steps there are. At 120 Hz:

- at 10 steps, ~12 ms reads as 1.2 ms a step, and the 5.8 ms GPU share
  "fits" 4;
- at 4 steps, the same 12 ms reads as 3 ms a step, which fits 1.

That is report 1 exactly. Physarum's saw-tooth (report 2) is not traced:
likely the same mismeasure working against the Run's backpressure
(`SimRenderer::busy`: no steps while an earlier frame's are in flight).

### 2.2 Flames: one slow frame sheds three quarters (3)

The flame governor (`adjust_iter_scale`, `governor_step`;
`src/app/mod.rs`) judges each frame by its wall-clock interval against the
budget, with three rules:

- **Catastrophic:** one frame at 4x the budget or more divides the batch
  by up to 4, at once. At 120 Hz that is any frame over 33 ms.
- **Sustained:** the median of the last 3 frames over 1.3 divides by 1.15
  a frame.
- **Headroom:** a median under 1.05 multiplies by 1.15 a frame.

A frame's interval counts everything that happened in it. A Catalog
preview rendering on the same device, a shader compile on the main thread,
or the browser's own work reads as the flame's cost. The catastrophic rule
answers a single such frame with a quarter of the batch, and the next
hiccup knocks the regrowth back down.

Escape-time's ladder (`src/app/governor.rs`) already decides on the median
of 20 pictures, by the user's rule of 2026-10-30: "I'd rather it just drop
a frame now and then, unless it's consistently struggling". The flame
batch rule never got that.

## 3. The plan

On a branch, `governor-response`.

### Step 1: simulations in a browser, steered by "done in time"

Drop the milliseconds-a-step cap in a browser, and steer by a signal
without the fixed part: whether the steps a frame submitted were done by
the next frame (`SimRenderer::busy`, which exists).

- Done in time: the next frame's steps grow by a little (an eighth, at
  least one), up to Steps per Frame.
- Still in flight for `N` frames in a row: they shrink by a quarter, never
  below 1. While in flight the Run already takes no steps, so the queue
  stays a frame deep.

This replaces `steps_in`'s estimate for the Run in a browser. The
timeline's catch-up walk (`walk_ms`, which also reads `steps_in`) is
checked against it. The desktop is unchanged: its waits block, so its
measurement has no fixed part.

`WebStepTiming`'s measurement stays for sizing a submission
(`steps_per_submit`), where erring dear is safe.

Tests (pure functions, no GPU): the rule converges on a model whose steps
fit, holds at 1 on one that never fits, and does not saw-tooth on a
constant cost with jitter.

### Step 2: flames shed only for a sustained overload

- **Catastrophic needs two frames in a row** at 4x or more (or the median
  of the window past 3x), never one.
- **Hold, not shed, while the app is busy elsewhere.** Frames during which
  the app itself did heavy work are not the flame's cost: a Catalog
  preview in flight (`inventory_preview`), a shader or pipeline compiled
  this frame. The governor already holds while Focused Rendering makes a
  plan (`planning`), for this reason; this extends it.
- The window and thresholds become the response setting's (step 3).

Tests: the existing governor tests (`adjust_iter_scale`, `governor_step`,
the shedding-that-does-not-help test) updated; new cases for one 5x frame
in a run of good ones (no shed), two in a row (shed), and frames marked
busy (hold).

### Step 3: a response setting

**The user, 2026-12-11:** one setting, and it REPLACES the Rendering menu's
Quality Governor on/off toggle: four ways, **Off** / Gentle / Balanced /
Quick. A device setting (`SystemSettings`, saved at once): today's
`frame_governor: bool` becomes an enum, read from an old settings file as
`true` -> Balanced, `false` -> Off (serde, so a saved preference carries
over); everything that asks "is the governor on" asks "is it not Off".

| Response | Window | Shed at | Catastrophic | Growth |
|---|---|---|---|---|
| Off | -- | -- | -- | -- (today's off: every frame at full length) |
| Gentle | median of 9 frames | 1.5x | 2 frames at 5x | x1.1 a frame |
| **Balanced** (default) | median of 5 | 1.3x | 2 frames at 4x | x1.15 |
| Quick | median of 3 | 1.3x | 1 frame at 4x (today's) | x1.15 |

The numbers are a starting point, to be tuned in the browser and the
desktop app on the reported scenes: lattice4, Lenia and Physarum in a
browser; a flame while Catalog previews render. For simulations the
setting picks `N` (step 1): 3, 2 and 1 frames.

Docs: UI.md (the menu), CONFIG.md (the setting), and RENDERER.md's
section on the governor.

## 4. Decision (the user, 2026-12-11)

1. **One setting, four ways: Off / Gentle / Balanced / Quick**, in the
   Rendering menu in place of the on/off toggle (step 3). Not two sliders,
   which allow combinations that oscillate.

## 5. Not in this plan

- The GPU frame timer stays off for Apple GPUs in a browser (WASM.md).
- The tail renderer's needless flame shader compile, and Catalog previews
  from the API: their own items in [BACKLOG.md](BACKLOG.md). Both would
  also make previews disturb the governor less.
