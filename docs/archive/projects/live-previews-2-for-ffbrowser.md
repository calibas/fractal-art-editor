# Live previews, round 2: for ffbrowser

> **Archived 2026-11-29** -- handed over and built by ffbrowser. The module's API as built is in [wasm/README.md](../../../wasm/README.md), "Live sessions".

From fractal-art-editor, 2026-11-29. The user tried the live previews and
sent notes, most of them about ffbrowser. This document sorts them into
what ffbrowser can do now, what waits on the render module and the API,
and the shapes those will have. The engine-side plan is
[live-previews-2.md](live-previews-2.md), being built on fractal-art-editor
branch `live-previews-2` and ffapi branch `live-previews-2`.

The shapes in section 2 are the plan. When they are built,
`wasm/README.md` ("Live sessions") holds the final ones; anything that
changed on the way is noted there.

## 1. What ffbrowser can start now

These need nothing new from the module or the API.

- **Remove the "Automatic Live Previews" checkbox from the item pages.**
  The pages are getting busy; the setting stays on the Settings page.
- **Show no static picture while a live canvas waits.** When panning or
  zooming, the canvas seems to fall back to the static image before it
  redraws. Keep drawing the last live frame instead. On the engine side,
  frames during an edit become quick previews (2.1), so there is always a
  fresh one to draw.
- **Reference pages are interactive, not a slower copy of the picture.**
  For built-in reference items (formulas, colourings, variations, effects,
  solids, models), the live canvas should:
  - take pan and zoom gestures (`gesture`, as today);
  - expand to a larger canvas (a new size in `frame()` is enough; the
    session starts a new picture at that size);
  - show the item's parameters as controls (`keys()` and `describe()` list
    every parameter the config has; 2.3 adds which item each belongs to,
    so the item's own come first).

  The user wants people to see how each item works by changing it.
- **Effects reference page.** Put Color Effects first, then Density. The
  curated effects belong inside those two sections, formatted like the
  built-ins, not in a separate list. Built 2026-11-29 on ffapi branch
  `live-previews-2` (migration 128): effect scripts carry `category`
  (`density` or `color`) in the list and on the detail. When saving an
  effect online, send the `category` that `compile()` reports for it; an
  update without it clears it. The one curated effect on the dev API,
  `kaleidoscope_2`, is a stale duplicate of the built-in `kaleidoscope`.
  It gets retired at the next curated sync, so the extra section will be
  empty until real curated effects exist.
- **The Rhai editor page and "Edit Copy".** Every page with a Rhai script
  gets an "Edit Copy" button that opens the Rhai Editor page with that
  script loaded:
  - It works without logging in. Saving downloads the file.
  - A logged-in user also gets a "Save online" button. It saves only when
    pressed, never automatically when editing starts.
    `POST /api/v1/scripts` creates the user's script. A copy of a curated
    or built-in script is a new script, not a fork, since there is no
    script row to fork. If the copy should record where it came from, ask
    ffapi for an optional `derived_from`; it is not planned otherwise.
  - Checking the script as the user types works today: `compile(kind,
    source)` in the render module (no GPU needed for errors).
  - The optional preview canvas waits on `set_source` (2.4).

## 2. What is coming from the module

### 2.1 Frames during edits are previews

A session now draws edits the way the desktop editor does. While edits
keep arriving (within about 100 ms of the last one), each frame is a quick
preview: a flame's frame replaces the picture with its own samples rather
than clearing to black, and an escape frame renders at a coarser pixel
scale. Once the edits stop, the picture starts accumulating again and
refines. A view-only edit no longer reloads the flame.

```ts
interface Frame {
  // ...as today, plus:
  preview: boolean;   // a quick frame drawn during edits; the full picture follows
}
```

Nothing changes in how frames are requested: keep calling `frame()` each
animation frame.

**Built 2026-11-29:**
- The window is 100 ms after the last edit.
- A preview frame is never `converged` and has no `progress`.
- Every frame that starts a new picture says `restarted`, previews
  included. A preview frame with no new edit since the last one shows
  the same view, refreshed.
- The first frame and a resize are not edits: an enlarged canvas starts
  the full picture at once.
- An escape preview renders a pixel in each 2x2 block: a quarter of the
  work, so the new view fills sooner. It still renders in chunks, so a
  dear formula may take a few frames to cover the canvas. Not yet
  measured in a browser. After the window, the full picture is walked
  over the preview, chunk by chunk.

### 2.2 Simulations: Steps per frame, pause, and speed

Three bugs, fixed in the module:
- Steps per frame did nothing.
- There was no pause.
- Simulations ran at about one step a frame because of how the session
  sized its work. Flames converged slowly for the same reason.

```ts
session.set_paused(paused: boolean): void   // frames still recolour and follow view and tone edits, but do not step
session.paused(): boolean

interface Frame {
  // simulations, plus:
  steps_run?: number;    // steps this frame actually ran
  grid_scale?: number;   // the grid's scale the governor picked (1 = full)
}
```

- **Steps per frame (`Sim.StepsPerFrame`) is honoured.** It is the
  content's speed. When it does not fit a frame, the session first picks
  a coarser grid (once per run, as the desktop app does), then runs fewer
  steps rather than let a frame run long. So a large setting cannot hang
  the tab. Show `grid_scale` and `steps_run` when they fall short of the
  setting, so the user knows why.
- **Built 2026-11-29** as above, with three details:
  - A paused frame is `converged`, like any frame with nothing to add.
    The page may stop calling `frame()` until the next edit or
    `set_paused(false)`.
  - `grid_scale` is undefined on a fixed grid, which has no scale to
    give. The reference previews' configs use fixed grids, so there only
    `steps_run` can fall short.
  - A run's first few frames take 4, 8, 16, ... steps while the session
    measures the step cost, then the full setting.
- **Add a play/pause control and a Steps per frame slider (1-4096) to
  simulation canvases.** The step cap (`Sim.Steps`) still stops a run.
  `reseed()` starts over.

### 2.3 `describe` and `keys`

```ts
// describe(key), view controls, plus:
{ type: "float", key: "Rotation", min: -3.14159, max: 3.14159, angle: "radians", step: 0.01745 }  // 1 degree
{ type: "float", key: "Zoom", min: 0.01, max: 10000, log: true, step: ... }
{ type: "float", key: "PanX", step: ... }     // a twentieth of the visible width: describe again after a zoom

// describe("Palette"): options carry colours
{ type: "palette", key: "Palette", options: [{ name: "Fire", colors: ["#000000", "#1a0500", ...] }] }  // 32 colours sampled along it

// keys(): each entry gains what it belongs to
[{ key: "...", group: "...", owner: { kind: "variation", name: "julian" } }]
```

- **Built 2026-11-29** as above. The details:
  - `step` is added per step; a log control has `step_factor` instead
    (1.1, multiplied). Angles step 1°.
  - A pan's step is a twentieth of what the canvas shows, so describe it
    again after a zoom. The escape centre's step is a number, as small
    as a float goes.
  - `wrap: true` on every view angle.
  - Controls (view, palette, tone) have no `owner`; only parameters do.
    The owner's `name` is the one the config uses: a built-in's name, or
    for a Rhai script its versioned key (`custom-u…`). On a script's page,
    match by `kind`.
- **Steps on zoom, pan and rotation.** There was no reason they lacked
  them. Parameters already carry their own steps.
- **A range on every angle** (flame and escape rotation, pitch, yaw):
  ±180°, wrapping. With a range, rotation can be drawn as a slider, as the
  user asked.
- **Palette strips** from `colors`, with no fetch per palette. The user
  wants previews in the palette selector.
- **`owner`** puts a reference item's own parameters first.

### 2.4 `set_source`: preview a script being edited

```ts
session.set_source(source: string): string
// -> { ok: true } | { ok: false, errors: [{ line, column, message, stage }] }
```

This replaces the script the session runs (the formula, colouring, solid,
variation, effect or simulation model or colouring the source declares)
and redraws.

**Built 2026-11-29.** The details that matter for the editor page:
- **Mid-typing.** A source that does not parse is checked as the kind
  last set, so you get errors with line and column, not a failure.
- **Built-in twins.** Editing a built-in's twin (Edit Copy from a
  Reference page) works on the built-in's preview config: the session
  swaps the built-in for the edited copy, weights and parameters kept.
- **`id_minted`.** A variation or effect copied from a built-in's twin has
  no UUID id of its own, so the session gives it one (the same for the
  session) and returns it. Write it into the copy's `INFO` (`id: "…"`)
  before Save online, as the desktop editor does on Use. Escape and
  simulation scripts don't need one.
- **The right kind of session.** A formula needs an escape-time config, a
  model a simulation config. The item's own preview config always is the
  right kind. Pasting another kind's source throws with a message saying
  so.
- Generators, modifiers and tracks have no picture: they get `ok: false`
  (or a throw); show no canvas for them. On errors it keeps the last good version and its picture, so
the canvas never goes blank mid-typing. For the editor's preview canvas,
start a session from the item's preview config (`preview_config_url`) and
call `set_source` as the user edits; debounce it, since each call
recompiles. A kind with no picture (a track, a planner) answers with an
error saying so; show no canvas for it.

### 2.5 Pictures and descriptions

Fixed engine-side and re-uploaded, with no ffbrowser change:
- the IFS colourings' static pictures (blank before);
- the orbit-trap formulas' pictures (the eleven `orbits-*` formulas,
  blank before);
- the Flame Attractor solids' pictures.

Their descriptions now say what they are for: the IFS colourings colour
solids and the Flame Attractor; the orbit formulas are meant for orbit
trapping. A few variations that cannot be previewed get a line saying
why.

### 2.6 Maybe: rendering into a canvas (E13)

This is measured first and may not be built in this round. If it is:
`session.attach_canvas(canvas)`, frames present into the canvas without a
readback (`pixels` comes back empty), and `snapshot()` reads a frame back
for a download.

## 3. Order and timing

The module's order:
1. The simulation fixes and the frame sizing (2.2).
2. Previews during edits (2.1).
3. `describe`, `keys` and `set_source` (2.3, 2.4).
4. The pictures (2.5).

The user will say when each is merged and the module rebuilt
(`wasm-pack build --target web --release` in `wasm/render`, then
`release.py sync-web`). Section 1 can go ahead now.

Later, each on its own branch and planned separately: path-traced solids
in sessions, then escape antialiasing and motion blur; Open Graph images
(E11/F7); animation at time t (E4).
