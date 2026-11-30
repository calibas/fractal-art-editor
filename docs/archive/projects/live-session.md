# A live session for the gallery renderer

> **Archived 2026-11-29** -- finished: steps 1-3 built and merged (PR #181); step 4 went into [live-previews-2.md](live-previews-2.md) (lighter restarts) and the later branches (the path-traced tier, escape antialiasing and motion blur, `set_time`). Reference: [wasm/README.md](../../../wasm/README.md), "Live sessions". Open items are in [BACKLOG.md](../../projects/BACKLOG.md).

Status: **steps 1-3 built** (2026-11-28, branch `live-session`;
reviewed by the browser the same day, its five points folded in; not
yet run in a browser). Step 4 open. The
browser's step 3 (its E3, with E5 folded in):
ffbrowser's `docs/editor-requests-live-previews.md`.
Steps 1 and 2 (the size ceiling, refusals, error scopes, `compile()`) are
on main.

## 1. What it is for

The browser wants canvases that stay live: drag to pan, wheel to zoom,
sliders that re-render, a simulation that keeps evolving, a flame that
keeps sharpening. Today `fae_render` has one call, `render()`, which
parses a config, resets everything and renders a still to its target.
The session keeps a config and its engines between calls and does one
frame's work per call.

What the browser asked for (its E3):

- **Short, bounded frames.** Several canvases share one GPU and the
  browser runs one call at a time across all of them, so a frame takes a
  budget: `frame(w, h, budget_ms?)`.
- **`converged`**: nothing more to add, so the browser stops calling an
  idle session until the next edit.
- **An edit restarts the picture**: the next frame starts fresh rather
  than blending into the old one (the browser shows the moved last frame
  meanwhile).
- **Gestures in canvas pixels**, with the pointer position for zooming
  about the cursor.
- **Resize is `frame()` at a new size.**
- **`free()` releases GPU memory at once** (pages drop canvases as you
  scroll).
- **The one-off `render()` stays**, for static previews and the museum.
- From the review: **`get`**, **`describe`** and **`keys`**, so controls
  show live values and a library can build them generically; **the
  config as JSON** for saving and "open in editor".

## 2. What exists (from reading the code, 2026-11-28)

No engine has a library-level frame loop: the app's lives in `src/app`,
which the gallery build leaves out. But every piece is public, so each
engine is a thin wrapper away:

- **Flames.** `render_with` resets on every call (`load_config` clears
  the buffers and counters) and loops to a target. A caller that skips
  `load_config` keeps accumulating: `compute_pass` (clearing the
  histogram at a batch's first dispatch), `accumulate_pass` with the
  batch's plotted count, then the tail. Brightness follows the
  accumulated samples on its own (`tonemap_pass` refreshes the sample
  density from `samples_in_buffer`). Per frame, `update_density_stats`
  (the app's non-blocking one), not `apply_exact_density_fraction` (two
  readbacks).
- **Escape.** `EscapeRenderer::render` already records one chunk and
  returns whether the picture is final; a changed key restarts it; on
  the web a deep reference orbit is built in slices
  (`budgeted_orbit_step`) and `render` holds until it is ready. The
  headless path loops to settlement synchronously -- one JS task that
  never yields -- which the session replaces with a chunk per call.
- **Simulation.** `SimRenderer::advance_steps` and `run_steps` step on
  from `step_index()`; `RenderEngines.sim` already continues across
  calls; reseeding happens when the seed identity changes or the target
  goes backward.
- **The tail and readback** (`finish`, private in `render.rs`): the
  effect chain (kept in `RenderEngines.effects`, so trails and other
  multi-pass effects carry history), tone map, colour effects, the
  out-of-memory scope, then an awaited readback -- async-friendly on the
  web.
- **Edits.** `config::by_name::set` takes a file field name
  (`escape.max_iter`) or a track name (`Escape.MaxIter`, the vocabulary
  animation tracks use) and writes through `config::apply`. It refuses
  the flame (transforms); a session can call `config::apply` for those
  itself. `ConfigPath::update_type()` says what an edit needs: `None`,
  `ViewOnly`, `ToneMappingOnly`, `ShadingOnly`, `ColorOnly`,
  `IterationReset`, `EscapeRerender`, `SimRerender`, `SimResample`,
  `SimReseed`.
- **Parameter metadata.** Every parameter is a `ParamDef` (type, range,
  default, choices); the owner is found per kind: `escape::owner_params`
  (formula, colouring), `escape::layer_of`, the variation registry (lens,
  escape transformations, transforms), `sim::model_or_default` /
  `coloring_or_default` (and per layer), the effect registry. No one
  function maps a key to its `ParamDef` yet.
- **Gestures.** `camera::gesture` is pure: `pan(cfg, drag, panel)`,
  `zoom(cfg, factor, cursor, panel)`, `turn(cfg, drag, pointer,
  settings)`, `pinch(...)`, `reset(cfg)`, each a `CameraEdit` (a list of
  `ConfigPath` changes applied with `config::apply`); `view_kind(cfg)`
  picks the camera (the gallery build has no terrain: flame 2D and 3D,
  escape plane, solid, simulation). Coordinates are pixels, the cursor an
  offset from the panel's centre. The app's plumbing
  (`ui/panel_viewer.rs`) is small: a primary drag pans (turns with Ctrl),
  a secondary drag turns, the wheel zooms by `wheel_factor`, Shift is a
  quarter of each, two fingers pinch.

## 3. The design

### 3.1 Where it lives

`src/session/` in the library (built: `edit.rs` the document and its
edits, `controls.rs`, `gesture.rs`, `frame.rs` the frames), so it is
built and tested natively and the Python module could use it later.
`wasm/render/src/session.rs` wraps it for JavaScript. `finish` and the
escape setup (`prepare_escape`) are shared with `render_with` rather than
copied; a flame's tone edit uploads with `FlameRenderer::apply_tone`, the
tone part of `load_config`.

### 3.2 The JavaScript API

```ts
class Session {
  constructor(config_json: string)          // parsed and checked as render() checks (unknown_names refusals)

  // Edits: recorded at once, even while a frame is in flight; the next
  // frame starts from the edited config.
  set(key: string, value_json: string): string   // the keys it changed, with their values (JSON)
  get(key: string): string                       // the value now, as JSON (a default too)
  describe(key: string): string                  // { type, label, min?, max?, default?, choices?, angle? }
  keys(): string                                 // [{ key, group }] for the controls this config has
  gesture(event_json: string): string            // the keys it changed, with their values
  reseed(seed?: number): void                    // a simulation starts over
  set_target(target_json: string): void          // { samples_per_pixel } | { iterations } | null (automatic)
  config_json(): string                          // the whole config, as a file holds it

  // One frame's work, and the picture so far.
  frame(width: number, height: number, budget_ms?: number): Promise<Frame>
  free(): void                                   // GPU memory released now
}

interface Frame {
  pixels: Uint8Array; width: number; height: number;   // RGBA8, as render()
  converged: boolean;   // nothing more to add until the next edit
  progress: number | null;   // 0..1 where it is known
  restarted: boolean;   // this frame started a new picture (an edit, a resize)
  iterations?: number;  // flames: samples so far
  step?: number;        // simulations: the step drawn
}
```

Keys are accepted in both spellings `by_name` reads (track names and file
field names); keys the session returns are track names. Values are JSON:
numbers, strings (an escape centre is its exact decimal string), booleans,
and for a palette the palette object, in either shape a file holds --
`{ name, indexed_colors }` or `{ name, stops }` -- which is what the
browser swaps in today.

**Errors, never traps.** A panic poisons the whole module: every session
on the page and the one-off `render()`. Every method returns an error
(a rejected promise, a thrown `Error`) for what a caller can get wrong --
a call on a freed session, an unknown key, a value of the wrong type, a
malformed gesture, a config that cannot be drawn -- and the code on the
way avoids `unwrap`/`expect` on anything a caller supplies. (The browser
keeps each session's `config_json()` so it can rebuild them should a
module be lost anyway.)

### 3.3 Edits

- **`set`** goes through the setter scripts use (`by_name::set`), and
  through `config::apply` for a transform's paths, which `by_name`
  refuses. The update type decides what the next frame does (3.5).
- **Picking an escape formula or colouring** does what the panel's and a
  script's pick does -- clear the old parameters, land a field on its
  preset, give a solid its colouring and the 3D look, apply a colouring's
  pick parameters -- not just store the name. The script API's
  `choose_formula` / `pick_coloring` move out of the Rhai registration
  into the library (`escape::choose`) so the script API and the session
  share them. A simulation model already clears its parameters in
  `apply`.
- **`get`** reads a path's value from the config (the manager's getter,
  which fills a parameter at its default from the registry), and any
  other field from the file's JSON, a field at its default (left out of
  the file) from the default config's.
- **`describe`** returns a parameter's `ParamDef` (one new function,
  `config::param_def(cfg, path)`, over the owners listed in section 2),
  and for the handful of other controls a component exposes, a short
  table in the library: the views (escape centre, zoom, rotation; flame
  zoom, pan, rotation; simulation view), iterations, palette, and the
  choices -- the formulas and the colourings of the current formula's
  family, the simulation models and colourings, the palettes. Ranges are
  the setter's clamps where it has them; where it has none (an escape
  `max_iter`), the table says what the panel offers.
- **`keys`** lists that table's keys for this config's engine, then the
  parameter keys the config has (formula, colouring, layer, lens,
  simulation model and colouring per layer, effects; a flame's variation
  parameters per transform), each with a group for laying out controls.

### 3.4 Gestures

```ts
{ type: "pan",   dx, dy }                       // a drag, in canvas pixels
{ type: "zoom",  wheel, x, y }                  // DOM wheel deltaY in pixels (positive zooms out), about (x, y)
{ type: "zoom",  factor, x, y }                 // or a factor (> 1 zooms in)
{ type: "turn",  dx, dy, x, y }                 // a secondary or Ctrl drag: 2D rotates about the centre, 3D orbits
{ type: "pinch", factor, dx, dy, twist, x, y }  // two fingers: scale, midpoint motion, angle (radians), midpoint
{ type: "reset" }                               // the camera's home view
// each may carry  fine: true  (Shift): a quarter of the motion, as the app
// and  w, h: the canvas's size, for a gesture before the first frame
```

`x, y` are canvas pixels from the top-left, measured against the event's
`w, h` when it gives them and the last frame's size otherwise (a gesture
with neither -- before any frame, no size given -- is an error). The
session turns them into the offsets from the centre that
`camera::gesture` takes, and the wheel into `wheel_factor(-deltaY)`:
`deltaY` is in pixels, the browser converting a line-mode wheel (Firefox)
before it sends it. The
gesture is applied with `config::apply`, so every clamp holds, a deep zoom
keeps its digits, and the result is an edit like any other.

### 3.5 Frames

A session holds the config, a generation number bumped by every edit, and
its own `FlameRenderer` and `RenderEngines`. A frame looks at what changed
since the last one:

| Since the last frame | The frame |
|---|---|
| Nothing, not converged | continues the picture |
| Nothing, converged | re-reads the last picture (no GPU work) |
| Tone mapping or effects only | re-runs the tail on the picture it has: an exposure slider keeps its samples |
| Anything else, or a new size | restarts: a new picture, `restarted: true` |

Then, per engine:

- **Flame.** A restart reloads the config (`load_config`; the sticky
  shader keeps most edits from recompiling). Each frame runs dispatches
  for its budget, accumulates them all (no partial batch is left out of
  the picture), updates the density statistics, runs the shade and depth
  of field passes, the tail and the readback. **Converged** when the
  samples reach the session's target (D1): automatic by default -- a
  density in samples a pixel, so it scales with the canvas, starting from
  the gallery's (about 115: 30M at 512x512) -- or what `set_target` says,
  never more than the config's `max_iterations`.
- **Escape.** A restart prepares the renderer (the formula's IFS, the
  coarse measure without waiting, a texture). Each frame records one chunk
  (fixed chunks on the web, as `render()` uses, sized to the budget),
  then the tail and readback; until a deep orbit is ready a frame shows
  the last picture. **Converged** when `render` says the picture is final
  and no coarse measure is pending. The first version renders the lit
  tier; the path-traced tier's progressive trace is a later step (D2).
- **Simulation.** Each frame steps on (`steps_per_frame`, or what fits
  the budget) and colours. **Converged** at the config's step count, its
  cap, as the app's Run stops there; the browser raises `Sim.Steps` to go
  on, or `reseed` starts over.

**The budget.** The web cannot time GPU work as it goes (a device poll
returns at once), so the session times whole frames -- the readback
waits for the GPU -- and sizes the next frame's work from the last one's,
growing and shrinking toward the budget (default 25 ms). A restart's first
frame can take longer than any budget (a shader compile), and says so by
taking it; nothing can split a compile.

### 3.6 One device, several sessions

The module keeps one device for everything. Sessions and the one-off
`render()` share it; each session owns its renderers, so `free()`
destroys exactly those (on WebGPU dropping frees nothing; `destroy` does).
Calls are serialised by the browser, but an edit during a frame in flight
must not fail: a session's config and its GPU state are held apart, a
frame works from the config as it was when it began, and an edit only
records the new one. `release()` keeps its meaning for the one-off
renderer; what it does with live sessions is decision D3.

### 3.7 Not in the first version

- The escape renderer's extra antialiasing beyond the affordable
  supersample, and motion blur: the session renders the affordable
  supersample (as the app does while you interact).
- The path-traced solid tier (D2: a later step, not dropped -- the
  session is to support everything the one-off `render()` draws).
- Lighter flame restarts for view-only edits (a view change reloads the
  config; correct, a little slower).
- Rendering into a canvas instead of reading back (the browser's E13).
- Animation at time t (E4): a later `set_time(t)` on the same session.

## 4. Tests

All native, skipping without a GPU, beside the existing smoke tests:

- Edits without a GPU: `set` in both spellings, a transform's variation
  parameter, an escape formula pick doing the panel's work, `get` of a
  default, `describe` of each parameter kind and of the table's controls,
  `keys` for each engine.
- Gestures without a GPU: each event type changes the keys it should and
  matches `camera::gesture` called directly (wheel sign, `fine`, pixels to
  offsets, the event's own `w, h`).
- A palette set in both shapes, `{ name, indexed_colors }` and
  `{ name, stops }`.
- A flame accumulates: samples grow frame on frame, the picture changes,
  `converged` at the target; an edit restarts (`restarted`, samples back
  to one frame's); an exposure change does not restart.
- An escape picture settles over frames, and the settled frame equals the
  one-off `render()` of the same config (the session changes the path,
  not the picture).
- A simulation steps on frame by frame; `reseed` starts over;
  `converged` at its step cap.
- Several sessions at once; `free()` leaves the others working.
- Errors, not panics: every method on a freed session, unknown keys,
  wrong value types, a malformed gesture, a gesture before any frame
  without a size.
- A frame's work follows the budget (more work under a larger budget).

## 5. Steps

1. **Edits, without a GPU**: `escape::choose` (moved from the script API),
   `config::param_def`, the controls table, the session's
   `set`/`get`/`describe`/`keys`/`config_json`, and the gesture events.
2. **The frame loop**: `finish` and the escape setup shared with
   `render_with`; frames for flames, escape (lit) and simulations; the
   budget; `converged`, `progress`, `restarted`.
3. **The module**: `Session` in `wasm/render`, the device shared with
   `render()`, `free`, edits during a frame in flight; the smoke tests;
   `wasm/README.md`.
4. **Then**: the path-traced tier (decided: the session supports
   everything), escape antialiasing beyond the supersample and motion
   blur, lighter flame restarts, `set_time` for animations. Lighter
   restarts and the fixes from the first browser test are planned in
   [live-previews-2.md](live-previews-2.md); the rest get branches of
   their own after it.

## 6. Decisions (the user's, 2026-11-28)

- **D1. When a flame has converged:** an automatic target -- it depends
  on the flame and the canvas, so a density in samples a pixel that
  scales with the canvas -- **with an override**: `set_target({
  samples_per_pixel })` or `set_target({ iterations })` at any time,
  `null` back to automatic. Never more than the config's
  `max_iterations` (a billion by default: never, at a canvas's pace).
- **D2. Support for everything**, the path-traced solid tier as a later
  step (5, step 4).
- **D3. `release()` with live sessions** frees the one-off renderer, and
  the device only when no session is alive; a session's `free()` is how a
  page lets go of one.
- **D4. Picking a formula with `set`** does the panel's pick (3.3), not
  just store the name.
