# Live previews, round 2

> **Archived 2026-11-29** -- built and merged, here (PR #183) and in ffapi (branch `live-previews-2`, migration 128); ffbrowser has built its side. Left open, in [BACKLOG.md](../../projects/BACKLOG.md): E13 (waits on a browser measurement), the rest of the blank previews, the weak previews (Pickover Attractor, the 3D attractor's lighting), and `set_source`'s registry growth. Reference: [wasm/README.md](../../../wasm/README.md), "Live sessions".

Planned 2026-11-29, after the live session ([live-session.md](live-session.md),
steps 1-3) and preview configs ([previews.md](../../projects/previews.md) §5b) were
merged and tried in the browser. One branch here and one in ffapi, both
`live-previews-2`. Three later pieces get their own branches and their
own plans when this is done:

- path-traced solids in a session, then escape antialiasing beyond the
  supersample and motion blur;
- E11/F7, 1200x630 Open Graph images;
- E4, animation at time t (a design pass first).

What ffbrowser builds against this is in
[live-previews-2-for-ffbrowser.md](live-previews-2-for-ffbrowser.md), the
document handed over to it.

## 1. What the testing found

The user's notes from trying the live previews (2026-11-29), and whose
work each is:

| Found | Whose | What |
|---|---|---|
| A delay when panning or zooming a flame | both | Here: every view edit is a full restart (2.1). ffbrowser: no static picture shown while a live canvas waits. |
| The palette selector needs previews | both | Here: the palettes' colours in `describe` (2.4). ffbrowser: the strips. |
| Zoom, pan and rotation should step | here | `step` in `describe` (2.4). |
| Rotation needs a slider | here | Angles get a range (2.4). |
| Remove the Automatic Live Previews checkbox from the pages | ffbrowser | The Settings page keeps it. |
| Reference previews just repeat the picture | both | ffbrowser: interactive, larger, the item's parameters. Here: each key says what it belongs to (2.4). |
| Edit Copy for Rhai pages, a preview canvas, saving | both | ffbrowser: the editor page. Here: `set_source` (2.5). ffapi: the script routes exist (3). |
| Effects: Color first; curated items inside Color/Density | ffbrowser | The API already gives curated effects a `category` (3). |
| Simulations: Steps per frame does nothing, no pause, very slow | here | Three bugs (2.2, 2.3). |
| The IFS colourings' pictures are blank | here | Never exported (2.6). |
| The orbit-trap formulas' pictures are blank | here | Drawn with the default colouring (2.6). |

## 2. This repository

### 2.1 Live edits as the editor draws them

Every edit except tone and effects is a `Change::Restart`: the frame
reloads the whole config (`load_config`), clears the accumulation, and runs
however many dispatches the budget last settled on. So a drag waits on a
reload every frame, and then shows one frame's samples.

The editor's live preview (the Overwrite state in `app/render_mode.rs`,
the 100 ms window in `app/mod.rs`) does better, and the session copies it:

- **Restarts by what changed.** A view edit (zoom, pan, rotation, the 3D
  camera) only resets the accumulation; `compute_pass` takes the view as
  arguments, so nothing is uploaded. A flame edit uploads the flame
  (`update_flame`, as the app's flame-only update does). Only a structural
  edit, a new size or a new engine reloads the config. The sticky shader
  already keeps most of these from recompiling.
- **Overwrite while edits come in.** A frame within the overwrite window
  of an edit draws in overwrite mode (`FlameRenderer`'s `overwrite_mode`:
  the frame's samples replace the picture rather than averaging into it),
  at a fixed, small amount of work: a picture every frame at once, never a
  blank one. When the edits stop, the next frame restarts the accumulation
  and the picture refines, as in the app. `FrameOut` gains `preview: bool`.
- **Escape.** During edits, a coarser pixel scale (`set_pixel_scale`, as
  the app's governor uses while you interact), and full resolution once
  the edits stop.
- **Simulation.** A view edit recolours without stepping again (it does
  already); other edits as today.

**Built 2026-11-29:**
- `Change::View`: a flame's `ViewOnly` edits. They reset the accumulation
  (`FlameRenderer::reset`) without `load_config`. A flame edit still
  reloads the config; the sticky shader keeps that from recompiling, and
  the drag's cost was the frame's work, not the load (step 1).
- Previews: any edit that moves the picture (a view or a restart) opens a
  100 ms window, the editor's. Flames draw in overwrite mode at 4
  dispatches; escape uses `EscapeRenderer::set_preview`, the app's drag
  preview of a pixel in each 2x2 block. Preview frames skip a 3D flame's
  shadow-fit warm-up (a readback each frame). The frame after the window
  resets and takes the warm-up again.
- `restarted` is true for every frame that starts a new picture,
  previews included.
- The first picture and a resize are not edits.
- Not done: the escape picture under a preview is still re-prepared on
  every edit (`prepare_escape`). It is quick once the formula's IFS and
  coarse pass are cached.

### 2.2 The frame budget measures the work, not the frame

`Frames::adapt` times the whole frame and sizes the next frame's work from
it. A frame also pays fixed costs that do not shrink with the work: the
tail, the readback, the wait for the browser. When those alone exceed
1.3x the budget, the work falls to its floor and stays there: one flame
dispatch a frame, one simulation step a frame. That fits the "painfully
slow" simulations, and flames converge slowly for the same reason (not
yet measured in a browser; this is from the code).

The fix is to size the work from the time it adds. The session keeps an
estimate of the fixed part, from frames of different sizes (the time
against the work, a line through recent frames), and budgets only the
slope. A test runs frames with a simulated fixed cost above the budget and
checks that the work still grows.

**Built 2026-11-29** (`session::pace::Pacer`):
- The work gets what the fixed part leaves of the budget, and never less
  than half of it.
- A frame with no work (a paused simulation recolouring) measures the
  fixed part directly.
- One frame far dearer than the line is a hiccup and is left out. Two in
  a row raise the per-unit cost to the cheaper of the two, erring toward
  less work. A first version dropped the line instead; under a shared
  GPU (tests running side by side) that cost a half-speed probe frame
  every few seconds.
- A restart's flame frame runs the least work (4 dispatches), for a quick
  first picture after an edit. This was pulled forward from 2.1: with the
  pacer, a restart had begun to finish a small target in one long frame.

### 2.3 Simulations: Steps per frame, pause, the governor

- **Steps per frame is honoured.** Today it only sets the first frame's
  work; the budget decides after that, and editing it changes nothing.
- **A governor, so a large setting cannot hang the browser.** The app
  already has one: `SimGovernor` (`app/governor.rs`) keeps the steps a
  frame, which are the content's speed, and picks a coarser grid when they
  do not fit the frame (`sim_pick`, a pure function over a measured step
  cost). It lives in `app`, which the gallery module does not build, so
  `sim_pick` and the step-cost bookkeeping move to the library and both
  use them. The session picks the grid when a run starts and holds it
  (each pick resamples the field, a visible change), as the app does.
- **A hard ceiling on top**, because the web is less forgiving than the
  desktop. When even the smallest grid cannot fit the steps, the app lets
  the frame run long; the session runs fewer steps (the run plays slower
  than asked) and never submits more than a few budgets of estimated work
  in one frame. The steps go in several submissions, so no single GPU
  submission runs long enough to trip a watchdog. `FrameOut` reports the
  steps actually run and the grid scale picked, so the page can show it.
- **Pause.** `set_paused(true)`: frames recolour, re-tone and follow view
  edits, but do not step. Until now the only stop was the step cap, and
  `frame()` is also how edits are drawn, so the page could not pause by
  not calling it.

**Built 2026-11-29:**
- `sim_pick` and the step-cost identity moved to `sim::governor` (the
  app's `SimGovernor` imports them).
- The session's steps a frame are `Sim.StepsPerFrame`, exactly, once the
  step cost is known. Before that, a run starts at 4 steps and doubles
  each frame, so an expensive model's first frames are short.
- The grid is picked once the cost is known and held. It is picked again
  when the steps a frame, the config's scale or the model change. Unlike
  the app, it does not re-pick after 120 frames of being far wrong.
- The ceiling is four budgets of predicted work, and at least 100 ms.
  `run_steps` already splits a frame's steps into submissions, so no
  submission is longer than the frame.
- Paused frames are `converged`. A run let go at its cap goes on past it
  until the cap changes, as the app's Run does.
- A cap of 0 means no cap, as in the app. The session used to stop such
  a run at step 0.
- `FrameOut` / `FrameResult` gain `steps_run`, `grid_scale` (a share of
  the config's scale; none on a fixed grid) and `paused`.
- The preview configs use a fixed grid (`export_previews`), so in the
  browser's reference previews only the ceiling acts, not the grid
  governor.

### 2.4 `describe` and `keys`

- **`step`** on the view controls: rotation 1°; zoom a step on its log
  scale; pan a twentieth of the visible width, which depends on the zoom
  (the page describes pan again after a zoom). Parameters already carry
  theirs from `ParamDef`.
- **Angles get a range**: flame and escape rotation, pitch and yaw at
  ±180°, wrapping, as the simulation's rotation already is. With a range,
  the page can draw a slider.
- **Palette colours**: `describe("Palette")` gives each option as `{ name,
  colors }`, 32 colours sampled along the palette, so the page can draw a
  strip without fetching every palette.
- **What a key belongs to**: each `keys()` entry gains `owner` (`{ kind,
  name }`: the variation, effect, formula, colouring, model, ...), so a
  reference page can put its item's own parameters first.

**Built 2026-11-29:**
- `describe` gives `step` (added per step) or, for a log control,
  `step_factor` (multiplied, 1.1). Angles step a degree. A pan steps a
  twentieth of the visible extent: a flame's short side `4 / zoom`, the
  escape plane's height `4 / 2^zoom`, a simulation's `1 / zoom` of the
  grid. Exposure and gamma step 0.05, integers 1.
- The view's angles are ranged ±π with `wrap: true`.
- Palette options are `{ name, colors }`: 32 `#rrggbb` samples along each.
- `ParamEntry::owner` is in the library (`config::params_of`), so it is
  there for any caller, not only the session.
- Found on the way: `renderer::render::unknown_names` did not know a Rhai
  simulation model (only the built-ins), so `render()` and `Session`
  refused any config that carried one. It now asks the custom registry,
  as the colourings already did.

### 2.5 `set_source`: a preview of a script being edited

The Rhai editor's preview canvas puts the edited source into a running
session. `set_source(source)` replaces the script the session's config
runs: the custom formula, colouring, field, solid, variation, effect,
simulation model or colouring whose kind the source declares, or the one
the config already holds. It compiles as `compile()` does and returns its
result (`{ ok, errors: [{ line, column, message, stage }] }`); on errors
the session keeps the last good source and its picture. A kind with no
picture (a track, a planner) answers as such. Without this the page would
rewrite the config JSON and create a new Session on every edit.

**Built 2026-11-29** (`session::source`, `Doc::set_source`):
- Escape formulas, fields and solids take the formula's place, colourings
  the colouring's, parameters kept by name.
- A simulation model or colouring takes the base layer's place, and every
  layer's that ran the one it replaces.
- A variation moves every transform from an earlier version (by id, the
  app's `variations::custom::rekey`), or from the built-in its twin is a
  copy of (a twin calls itself `rhai_<built-in>`), to the new version.
  The flame carries only the versions it runs.
- An effect moves every instance of an earlier version, or of the
  built-in its twin is a copy of.
- Each edit registers under a new key, so nothing stale is drawn. A
  variation or effect without a UUID id (a built-in twin's copy) is given
  one, kept for the session and returned as `id_minted`. This is what the
  app's editor does on Use, minting the id into the file.
- A source that does not parse is checked as the kind last set, so the
  editor gets its errors with lines while someone types.
- Generators, modifiers and tracks are the script module's, so they get
  the check's `ok: false`, or an error.
- Known cost: every edit compiles and registers a new entry, and nothing
  unregisters old ones. A long editing session grows the registries a
  little each time; the browser debounces.

### 2.6 The blank previews

From [previews.md](../../projects/previews.md) §5, the ones the user found, plus the
rest of that list:

- **IFS colourings** (`ifs_distance`, `ifs_level`, `ifs_address`,
  `ifs_trap`, `ifs_measure`): the Catalog previews them, on a solid they
  apply to, but `export_previews` maps the Catalog's `SolidColoring` to no
  API kind, so the API's `coloring` entries for them never get a picture.
  The fix is to map it to `coloring` (their names do not collide with the
  escape colourings'). Their descriptions get one line: they colour solids
  and the Flame Attractor, not escape-time formulas.
- **The Flame Attractor solids** (`ifs_flame`, `ifs_flame_3d`) draw the
  config's flame, and the preview's default config has none. The fix is
  to preview them on a preset's flame.
- **The orbit formulas** (`orbits-*`, eleven curated Rhai formulas): their
  orbits never escape, so with the default colouring every pixel is
  inside, which draws black. Each file's header already says it is meant
  for Orbit Trap (a point trap at Scale 5) and the orbit averages. The fix
  is to let a formula name the colouring it is to be seen through: an
  optional `coloring` (and `coloring_params`) in `INFO`, applied when the
  formula is picked, by the panel, a script, a session and the preview
  alike, as a simulation preset names its colouring. Their descriptions
  say they are for orbit trapping.
- **The rest of §5** is a triage, done in this branch: the z-only and 3D
  variations get a 3D preview; the ones that plot their own points get a
  recipe where one exists, otherwise a line in their description;
  `image_trap` says it needs an image.
- `kaleidoscope_2`'s picture went up without its config on the last run
  (868 configs for 869 pictures). Find out why.

The pictures are re-rendered and uploaded with `export_previews --upload`.
The descriptions reach the API through the catalog and the curated sync.

**Built 2026-11-29** (rendered with `export_previews --only ... --out
output/preview-check` and looked at):
- IFS colourings: `SolidColoring` maps to `coloring`, and all five draw.
  Their descriptions (`locales/en.yml`, which feeds the engine catalog)
  say "for solids and the Flame Attractor, not escape-time formulas";
  Measure's says Flame Attractor only.
- The Flame Attractor: its colourings (Measure), `ifs_flame` and
  `ifs_flame_3d` preview on a config with a flame. In 2D that is the
  Sierpinski Gasket preset, a framed Flame Attractor already. In 3D it
  is the Sierpinski tetrahedron the solid's tests draw: a 2D flame has no
  volume, and drew blank. The 3D one draws dark: the default lights.
- Orbit formulas: a formula's `INFO` may name `coloring` and
  `coloring_params`, checked by the language. The Catalog's pick
  (`choose_plugin`, the previews' path) applies them with the `INFO`
  view: `escape::choose::info_changes`. The eleven blank `orbits-*` take:
  - Orbit Trap at Scale 5 where their header advised it (Chip,
    Gingerbread Man, Hopalong, Martin, Pickover Popcorn, Quadruptwo,
    Threeply);
  - Orbit Trap at its defaults for Dynamic System and Rossler;
  - the orbit averages at Scale 8 for Latoocarfian and Pickover
    Attractor. Those are chaotic attractors and read as texture whatever
    the colouring; Latoocarfian's swirls show, Pickover Attractor stays
    grain.

  Each has an `INFO.description` saying it is for orbit trapping.
- **`magn`, decided (the user, 2026-11-29: the editor applies it too).**
  The app defines a magnification as `4 / span`, what a running formula
  reads as `ctx.magn` (UF's `#magn`), so a plane `4 / magn` high is the
  app's own convention. The Catalog's pick and the Rhai editor's Use both
  apply it (`escape::choose::view_changes`); the editor had left it out,
  unsure whether UF's magnification 1 shows the same span. If it does
  not, a UF entry opens zoomed by a constant factor, a starting view
  only.
- Variations: `Full3D` and `Depth3D` variations preview in 3D. A z-only
  one gets `linear` beside it in the final, and a tilted camera. Seven of
  the blanks draw now: `zcone`, `zscale`, `ztranslate`, `zblur`,
  `inflateZ_1`, `extrude`, `julia3Dz` (`inflateZ_2`-`6` by the same
  rule; not re-rendered here).
- **Left open:** the variations that plot their own points or write
  colour (`julian3Dx`, `pre_dcztransl`, `sphere_volume`,
  `polyhedron_volume`, `pointgrid3d_wf`, `polarplot3d_wf`,
  `lsystem_path_3D` and the rest of the list above), `image_trap` (it
  needs an image) and `frothy-basin-coloring`. Each needs its own recipe
  or a description line; not done in this branch.

### 2.7 Rendering into a canvas (E13)

The session reads every frame back to the CPU, and the page then copies it
into a canvas. In a browser the readback is a `mapAsync` round trip per
frame, part of the fixed cost in 2.2. A session can draw straight into a
WebGPU canvas context instead: `Session.attach_canvas(canvas)`, then frames
present rather than read back (`pixels` empty; `snapshot()` reads back on
request, for a download). Measure the readback in a browser first (frame
time with and without it, at 512² and at a full-width canvas). If it is
small, leave it out of this branch.

### 2.8 Gaps

- **A flame naming a variation this build lacks** renders without that
  variation, silently. `render()` and `Session` refuse it, as they refuse
  unknown escape and simulation names (`unknown_names`), with the names in
  the error. A Rhai variation the flame carries is not unknown.
- **The measure colouring on the web.** On an escape solid it likely draws
  black, because the coarse measure pass it needs is skipped on wasm. This
  predates the session and affects `render()` too. Confirm it in the
  browser, then run the pass there or say why not.

**Built 2026-11-29:**
- **Unknown variations** are refused, each named once. Every preset and
  visual fixture is known.
- **The measure colouring.** The pass was not skipped: on wasm
  `ensure_coarse_now` starts it and returns, since a browser cannot block
  on a map. Nothing on the web collected it afterwards. The one-off
  render drew black, and a session stayed `coarse_pending`, so it was
  black and never converged.
  - `CoarseJob` now has an awaitable `landed()`; its map callback
    completes a oneshot.
  - `render()`'s escape setup awaits it on wasm
    (`EscapeRenderer::ensure_coarse_awaited`; natively unchanged, it
    blocks).
  - A session's escape frame asks each frame, as the app does, and walks
    the picture again when the pass lands.
  - From the code and native tests only: not yet seen in a browser.

### 2.9 Tests

Native, skipping without a GPU, beside the session's:

- Restarts by kind: a pan resets without a reload, an edit inside the
  window draws in overwrite mode, the frame after the window restarts.
- The budget with a fixed cost above it still grows the work.
- Steps per frame honoured; a setting too large for the frame lowers the
  grid, then the steps, never a frame past the ceiling; pause holds the
  step through edits.
- `describe`: steps, angle ranges, palette colours; `keys()` owners.
- `set_source`: a formula edit redraws; an error keeps the last picture
  and reports line and column.
- An IFS colouring and an orbit formula preview are not blank; a flame with
  an unknown variation is refused.

## 3. ffapi

Little, by design:

- **Saving a script online.** The routes are there (`POST /api/v1/scripts`,
  `POST /scripts/{id}/fork`). Check that a copy of a curated or built-in
  script saves as a new script of the user's (a curated item is not a
  script row to fork). If ffbrowser wants the copy to record what it came
  from, an optional `derived_from` (`{ kind, name }`) on scripts would do
  it. Add that only if ffbrowser asks.
- **Effect scripts' category** (corrected 2026-11-29: the plan said the
  API had it; ffbrowser found it does not). A Rhai effect declares its
  stage in `INFO.category` (`density`, else `color`). The API's scripts
  carry no such field, and `/types?kind=effect` lists only the WGSL
  catalog's effects. To add:
  - a nullable `category` on scripts of kind `effect`, taken from create,
    update and the curated import, and returned on every script response;
  - the client sending it: the curated manifest's script content, and
    `compile()` reporting an effect's category so the browser can send it
    on Save online.
- **Built 2026-11-29** (ffapi branch `live-previews-2`, migration 128):
  `scripts.category`, taken by create and update, served in the list and
  on the detail, stored and refreshed by the curated import. Here:
  `compile()` reports an effect's `category` (`storage::library::
  effect_category`: `density` when `INFO.category` says so, else
  `color`), and the curated manifest's effect scripts carry it.
- **`kaleidoscope_2`**, the one curated effect on the dev API, is a stale
  record. It is a copy of the built-in `kaleidoscope` effect's Rhai twin
  from a sync on 2026-11-26, made before the manifest stopped carrying
  built-in effects' twins. The manifest no longer has it (the test
  `twins_take_the_builtin_keys` holds that), so the next sync lists it as
  `gone` and `?retire=1` retires it. Its picture went up without a config
  for the same reason: a stale entry in `index.json`.
- **Descriptions and pictures** arrive through the catalog sync, the
  curated sync and `export_previews --upload`, with no code change.

## 4. Order

1. 2.2 and 2.3: the budget, Steps per frame, the governor, pause. These
   are bugs the user hit.
2. 2.1: restarts by kind and overwrite while editing.
3. 2.4 and 2.5: `describe`, `keys`, `set_source`. ffbrowser can start on
   its side once the shapes are fixed in `wasm/README.md`.
4. 2.6: the previews, then a re-upload.
5. 2.8: the gaps.
6. 2.7: measure, then decide.
7. ffapi's checks (3).

## 5. Decisions

- **Steps per frame and safety** (the user, 2026-11-29: "I'm a little
  nervous about a setting that could potentially crash the browser"): the
  setting is honoured through the app's grid governor, with a hard ceiling
  on top that slows the run before it lets a frame run long (2.3).
- **One branch here and one in ffapi**; the path tracer, Open Graph images
  and animation get their own later (the user, 2026-11-29).
