# Simulation grids: one size, from the config

> **Archived 2026-11-30** -- built and merged (PR #187), and followed by the resolve filters (PR #188: bicubic and Mitchell by default, an exact box, the Actual fit, all in config v8). Left open, in [BACKLOG.md](../../projects/BACKLOG.md): colouring a simulation once and resampling the picture (the minifying filters' 16-tap cap). Reference: [SIMULATION.md](../../main/SIMULATION.md).

Status: planned 2026-11-30, branch `sim-grid`. Decided with the user the
same day (the decisions below are theirs).

## Why

A simulation's picture is the state of a run at a step count, and the
grid's size is part of the run: features form at the grid's own scale.
Until now a grid could be *bound* to the viewport (`SimGrid::Viewport
{ scale }`, "cells per pixel", the default), and its size came from six
places: the viewport or the canvas, the quality governor (12.5-100% while
a run plays, the field resampled), the Rendering menu's render scale, the
video export's quality rung, the export's size (PNG and CLI), and the
grid lock that held a run's grid through a window resize
(`app/sim_lock.rs`). The editor, full screen and an export could each run
a different simulation from one file, and the governor changed a
browser's resolution as it played.

The zoom and pan (`sim.view`) already move the picture without touching
the run, so cells per pixel is no longer needed to frame one.

## Decisions

- **D1. One grid, the config's.** `SimGrid` is a width and a height,
  always; no bound grid, no cells per pixel, no "Bind grid to viewport".
  The wire keeps its shape (`{"fixed": {"width", "height"}}`), so files
  and the browser read it as before.
- **D2. 512x512 is the default** for a config that names none (most of
  the testing has been at that size). Because the default changes, the
  grid is always written: an older reader would fill a missing one with
  its own old default.
- **D3. Old bound grids become `image_size x scale`** (config v8; 16-8192
  a side): what Export PNG rendered for them. Also a v7 config with a sim
  block and no grid (the old default, scale 1), and a v7 simulation with
  no sim block at all.
- **D4. The governor caps steps per frame, nothing else.** While a run
  plays (the transport, or a timeline driving the steps) with the Quality
  Governor on: at most the steps whose measured cost fits the frame's GPU
  share, at least one -- so a frame shows a new step without waiting on
  more than it can do. Off, Steps per Frame as set. Under a timeline the
  run trails the playhead and catches up at rest; the video export is
  unaffected. A live session already caps so; its grid governor goes.
- **D5. Resizing is explicit.** The grid's width and height fields, a
  *Resize to viewport* button and a *Resize to Output Size* button, in
  the Simulation panel's Settings, with a small readout of the grid's size
  and the zoom. Not while a run is active: the controls are disabled until
  it is paused or stopped.
- **D6. A resize restarts the run from its seed**, as a new seed does: a
  different grid is a different run. Undo, redo, loading a file or a
  script that changes the grid mid-run are let through and restart it the
  same way (they replace the config).
- **D7. The View panel's Output Size gains "Current screen"**: the
  monitor's size in physical pixels (a browser's screen times its device
  pixel ratio). A one-off set, stored in the config like any size.

## What goes

- `SimGrid::Viewport`, `cells_for`, `is_bound`; the paths
  `Sim.GridMode` and `Sim.GridScale` (`ConfigPath::SimGridMode`,
  `SimGridScale`, `UpdateType::SimResample`); the Rhai `grid_viewport`.
- The governor's grid scales (`sim_pick`, `SIM_SCALES`, the app's
  `SimGovernor` scale and *Fit to target*), the field resampler that
  carried a run into a governed grid (`request_resample`, `carry_field`,
  its shader), and the grid lock (`app/sim_lock.rs`, `ui::SimLock`, the
  lock in `letterbox_shape`).
- The render scale, the video export's quality rung, and the PNG/CLI
  export plan acting on a grid; a texture recipe's grid from the viewport.
- In the live session: the grid governor and `FrameResult.grid_scale`.

## What it gives

The same run in the editor, full screen, a PNG or video export at any
size, a gallery thumbnail and a live session, from the same file. The
viewport's size and shape decide only how the field is shown (the fit,
letterbox or cover; the upscale filter), as a flame's do; with the
viewport letterbox setting on, the framing matches too.

## Steps

1. **Config:** `SimGrid { width, height }` (wire unchanged), default
   512x512, always written; the v7->v8 arm (D3); the two grid paths and
   `SimResample` removed; the Rhai `grid_viewport` removed.
2. **Renderer and exports:** the grid from the config only
   (`SimRenderer`); the field resampler removed; the render scale, the
   quality rung, the export plan and texture recipes no longer size a
   grid; calibration on a fixed grid.
3. **Governor:** the app caps steps per frame (D4), its grid scales and
   the grid lock removed; the session's grid governor and `grid_scale`
   removed.
4. **UI:** the Settings' grid controls, readout and two resize buttons,
   disabled during a run (D5); the View panel's Current screen (D7); the
   tooltips and the governor's text.
5. **Content and docs:** the two GG Snowflake presets carry 512x512 (the
   size their gallery previews were rendered at, so the previews hold);
   SIMULATION.md, UI.md, CONFIG.md, SCRIPTING.md, wasm/README.md; the
   engine contract regenerated; ffapi told if its shape moved.

## Tests

- The v7->v8 arm: bound grids at `image_size x scale`, a missing grid, a
  simulation with no sim block, a flame config left alone; a v8 file's
  grid always written.
- The governor's cap: never above Steps per Frame, never below one.
- The same picture from a session at two canvas sizes and from `render()`
  at a third (the grid no longer follows any of them).
- Existing simulation tests, the visual suite's 107 simulation configs
  (all fixed already: they must not move).
