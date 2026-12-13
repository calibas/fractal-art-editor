# The governor's response: hiccups, simulations in a browser, a setting

> **Archived 2026-12-12** -- finished: merged (PR #194) and checked in the browser by the user. Reference: [RENDERER.md](../../main/RENDERER.md) (*The frame-time governor*), [SIMULATION.md](../../main/SIMULATION.md) (the governor's cap; a browser's Run), [UI.md](../../main/UI.md) (the Rendering menu), [CONFIG.md](../../main/CONFIG.md) (`governor_response`).

**Status 2026-12-12: DONE**, merged (PR #194), for 0.7.0
([v0.7.0-release.md](../../projects/v0.7.0-release.md)); the decision is made (§4).
**Checked in the browser by the user** after two rounds of changes to the
simulation pacing (§5): lattice4 and Physarum behave; the starting numbers
kept. Ready to merge. How the build differs from the plan: §5.

The quality governor holds a target frame rate while the user edits or an
animation plays ([quality-governor.md](quality-governor.md)).
Three problems were reported on 2026-12-10, on desktop browsers after the
0.6.0 fixes for the iPhone ([WASM.md](../../WASM.md), *A lost device on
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

## 5. As built (2026-12-12)

- **The setting** is `SystemSettings::governor: GovernorResponse`, saved
  as `governor_response` (`balanced` omitted as the default). An old file's
  `frame_governor: false` reads as Off; Off is also written as
  `frame_governor: false`, so an older app keeps it off. The scripting and
  Reset to Defaults path (`ConfigPath::SystemFrameGovernor`) stays a
  boolean: off is Off, on keeps a chosen response (Off becomes Balanced).
  The numbers are `app::governor::Response::{GENTLE, BALANCED, QUICK}`.
- **The menu**: "Quality Governor: Balanced", a submenu of the four, each
  with a tooltip giving its numbers.
- **Flames** (`FrameWindow`, `Reading`, `adjust_iter_scale`,
  `governor_step` in `app/mod.rs`): a window of up to nine frames, read
  through the response. Catastrophic, outside Quick, is two frames in a row
  past the threshold (shed by the lesser) or the median past three quarters
  of it (Balanced 3, Gentle 3.75). The knee's "over budget" is the
  response's threshold too.
- **Busy frames** (`BusyMarks`): a frame is not read when, since the last
  one read, a gallery preview or a texture bake began, one is still
  running (a browser's), or the flame's shader was rebuilt
  (`renderer.shader_rebuild_stats`). Previews and bakes are counted in
  one place each (`gpu::activity`, from `render_preview_sized_async` and
  `textures::obtain`), so every gallery is covered.
- **Simulations in a browser** (`sim::governor::WebSimPacer`): **paced by
  the frames, not by "done in time"** -- a change from step 1 after the
  user's first browser test (2026-12-12). Built as planned, the pacer
  cut Physarum from 400 steps a frame at 120 fps (governor off) to 1-15,
  and lattice4 likewise, under every response alike: in the browser the
  done callback lands frames after the work whatever its size, so every
  submission read as late. The flame governor already steers by the
  frame interval in a browser, and that is what says whether the GPU
  keeps up: steps that do not fit slow the frames. So the Run reads its
  own frame window through the response (`web_window`, the same
  `FrameWindow` and busy marks as the flame's): from Steps per Frame, up
  by the response's growth while the median is on budget (under 1.05),
  a step down (÷1.15) past its threshold, divided at once on
  catastrophic frames, never below one. The driver's backpressure (no
  steps while some are in flight) is unchanged. Lenia was slow with the
  governor off too: its steps are dear, not misjudged.
- **Read over a submission's cycle** (`SubmitCycle`), after the second
  browser test (lattice4, Balanced, 60 fps): the governor cut for a frame
  or two and then let go, at 5-10 fps. The backpressure makes a
  submission one slow frame (the GPU's stall on its steps) and a few
  quick ones while the done callback is awaited; a frame at a time, the
  median saw the quick ones and the catastrophic rule never two slow in a
  row. The cycle -- its time over the frames it spanned -- is the frame
  rate the user sees. And the pacer moves only when the latest cycle
  agrees with the median: on the median alone it overshot both ways (a
  two-fold swing in the model with a little jitter). The model tests now
  hold the backpressure and a done callback one to three frames late.
- **The timeline's walk keeps the milliseconds measure** (`walk_ms`,
  `steps_in`): it sizes catch-up walks from measurements of large batches,
  where the fixed part is spread thin. To watch in the browser tuning: a
  simulation played on the timeline.
- Tests: the flame tests run Quick (the old governor, so their assertions
  stand) plus new cases (one 5x frame no shed, two shed; busy frames hold
  and never enter the window; Gentle waits longer than Balanced); the
  pacer's against a model of a browser (a submission's stall, the
  backpressure, a late done callback): steps that fit are all taken, an
  expensive model is cut until the frame rate holds (lattice4's case, at
  least 0.75 of the target where ungoverned it ran at a third), holds at
  one, no saw-tooth with jitter, a cycle's arithmetic; the settings
  round trip and the old boolean.

## 6. Not in this plan

- The GPU frame timer stays off for Apple GPUs in a browser (WASM.md).
- The tail renderer's needless flame shader compile, and Catalog previews
  from the API: their own items in [BACKLOG.md](../../projects/BACKLOG.md). Both would
  also make previews disturb the governor less.
