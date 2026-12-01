# Live sessions: path-traced solids and antialiasing

> **Archived 2026-11-30** -- built and merged (PR #184): path-traced solids, antialiasing past the affordable grid by accumulation, terrains in the gallery module and in sessions. Motion blur moved to [session-animation.md](session-animation.md).

Planned 2026-11-29, branch `session-path-traced`. The first of the three
later branches from live previews round 2
([live-previews-2.md](live-previews-2.md)): a session
should draw everything the one-off `render()` draws (the user's D2 of the
live session plan, [live-session.md](live-session.md)).
What it still lacks, read from the code:

| `render()` draws | A session today |
|---|---|
| A solid's path-traced tier (`render_solid_still`, to `path.samples`) | The lit walk only, whatever the tier |
| Antialiasing past the affordable grid: further jittered renders, averaged, when the grid is clamped | Stops at the clamped grid |
| Motion blur, when the job carries an animation's moments | (no moments: no timeline) |
| Escape and simulation terrains (desktop builds only) | Flat, as the gallery module's `render()` |

## 1. The path-traced tier

The app's viewport already traces progressively:
`EscapeRenderer::trace_solid_viewport(config, palette, frame_ms)` does
about `frame_ms` of GPU work a call, in bands of rows, and says whether
there is more. It sizes its bands by its own measured cost
(`queue.on_submitted_work_done`, which a browser reports too), and the
escape output switches to the traced picture by itself (`output_view`).
`render()` uses the same tracer, to the sample count in one call.

A session's escape frame, for a solid in Path Traced or Auto:

- **First the walk**, as now: the lit picture renders and settles. In
  Auto that is the picture until the tracer has `PATH_SHOW_SAMPLES` (8);
  in Path Traced the traced picture shows from its first band, as in the
  app.
- **Then the tracer, a call a frame**, with the session's budget as its
  `frame_ms`. The session's pacer does not size this work: the tracer has
  its own model, measured on the GPU it runs on, which is better than
  frame timing.
- **Converged** when the tracer has nothing more: its sample count, or
  adaptive sampling's convergence. `progress` is its samples over the
  target, and `FrameOut` gains `samples`, the path samples so far.
- **Edits.** A restart starts the trace over (`reset_solid_path`). While
  edits come in, frames are the walk's drag preview, as now: the traced
  picture is hidden, so a drag stays responsive. A tone edit restarts
  the trace by itself, because exposure and gamma enter the sky's light
  (`path_settings().restart_key()`).
- A path-traced solid's walk renders at supersample 1, as `render()`
  draws it: the tracer's jitter is its antialiasing.
- **The check:** a session's converged frame equals `render()`'s still
  of the same config. The sum of N samples does not depend on how the
  rows were banded. If it turns out to, the test compares within a
  tolerance and says why.

**Built 2026-11-29**: as above. The walk of a path-traced solid renders
at supersample 1. The tracer's calls get the session's budget, and its
frames are not the pacer's to learn from (`None` work). The converged
frame equals `render()`'s still in Path Traced and in Auto (the band
partition changes nothing). A test with a tight budget checks that the
trace spreads over frames.

## 2. Antialiasing past the affordable grid

`render()` asks for the config's supersample; the escape renderer clamps
the grid to what fits (`affordable_supersample`: a 1.5 GB render budget,
the device's largest storage buffer binding and texture). It makes up the
rest by accumulation: `extra = ceil(asked / got)` per axis, `extra²`
renders each displaced within the pixel (`sample_grid`), averaged
(`ImageAverage`). The session stops at the clamped grid, so its settled
picture is coarser than `render()`'s. That happens most in a browser,
whose storage binding limit is often 128 MiB (WebGPU's default), on an
enlarged canvas at a high supersample.

The session does the same, progressively:

- After the first render settles, if `extra > 1`, the accumulation begins
  with that render, and each later offset renders in chunks over frames
  and folds in when it settles.
- **What shows meanwhile:** the first settled render, until the last
  offset is in, then the average. A partial average holds the mean at
  partial coverage (straight alpha), which would composite faded over
  the background.
- **Converged** after the last offset; `progress` counts offsets and the
  current one's chunks.
- **The check:** a session's settled frame equals `render()`'s at a size
  and supersample where the grid is clamped (a test hook lowers the
  budget, rather than allocating gigabytes).

**Built 2026-11-29**: as above. A test-only cap on the render pixels
(`escape::renderer::RENDER_PX_CAP`, per thread) clamps the grid without
gigabytes; the settled frame equals `render()`'s average exactly.

## 3. Motion blur belongs to E4 (decided, D1)

`render()` blurs only when its job carries moments, and moments are an
animation's frames around a time t (`animation::export::moment_configs`,
over an `AnimationController`). A session has no timeline until E4's
`set_time(t)`. Motion blur is planned with E4, where a time and a shutter
exist (the user, 2026-11-29).

## 4. Terrains in the gallery module (D2)

The gallery module is built without the `terrain` feature, so `render()`
and a session draw an escape or simulation terrain config as the flat
picture, without saying so. The browser shows a curated terrain fractal
wrong, in its static picture as well as live.

Measured 2026-11-29 (`cargo build --release --target
wasm32-unknown-unknown` in `wasm/render`, before wasm-bindgen): the
feature costs 199 KB of the module's 13.31 MB (+1.5%), 67 KB gzipped of
3.26 MB (+2.1%). Size is no reason to leave it out. The work is:

- **`render()`** draws terrains once the feature is on: its dispatch
  already goes to the terrain paths. They have not been run in a browser,
  though. A terrain section renderer waits on the GPU between sections,
  and on the web a poll returns at once, the trap the measure colouring
  fell into. Each wait needs checking and, where it blocks, making
  awaitable.
- **A session** needs terrain frames: the terrain renderers' own
  progressive passes and their tiers (lit, path-traced, Auto), and
  their 3D camera's gestures. That is a branch's worth.

The options were: a, refuse terrains; b, turn the feature on for
`render()` only; c, b plus live terrain sessions. **Decided: c** (the
user, 2026-11-29: "It doesn't seem like too much extra work if we're
already talking about supporting path-traced solids").

### The design

Both terrains are progressive already, as the app's viewport drives
them:

- **Escape terrain** (`escape::footprint::EscapeTerrain`): `update`
  renders the sections the view wants, a few a call, and
  `render_viewport` draws a frame of its tier. The lit tier folds the
  export's own jittered passes into its accumulation; Path Traced traces
  to `path.samples`; Auto draws lit while the view moves and traces when
  it rests, showing it from 8 samples. Any change to the view or the
  ground restarts them. Each says whether there is more.
- **Simulation terrain** (`sim::terrain::SimTerrain`): `update` makes the
  ground from the field after each colouring, and `render_viewport` does
  the same as the escape terrain's.

So:

- **A session's terrain frame** is one turn: the sections (escape) or the
  ground (simulation, after its steps and colouring), then
  `render_viewport`, then the tail on `output_view`. **Converged** when
  neither has more, and for a simulation when the run is held or at its
  cap. The measure colouring's coarse pass is asked for each frame, as
  the app does.
- **Gestures** already go through `camera::gesture`, which has the
  terrain cameras (`ViewKind::EscapeTerrain`, `SimTerrain`). They come
  with the feature.
- **`render()` in a browser** cannot take the desktop's still path: its
  loops wait on the GPU through blocking polls and synchronous callbacks,
  which return at once in a browser (the measure colouring's trap). On
  wasm it runs the session's loop to the end, awaiting the GPU between
  turns (a `queue.on_submitted_work_done` future). The desktop keeps the
  still path.
- **The check:** a session's converged terrain frame against the desktop
  `render()` still, lit and path-traced, for an escape and a simulation
  terrain: equal, or within a stated tolerance if the viewport's and the
  still's passes are ordered differently.
- **Allocation:** a terrain's size check (`EscapeTerrain::
  allocation_error`) refuses a canvas the device cannot hold, as
  `render()` does, rather than drawing black.

**Built 2026-11-29**:
- The feature in `wasm/render`.
- `Frames::escape_terrain_frame`, and the simulation frame's terrain
  step. The pacer leaves them alone: the sections and tiers pace
  themselves.
- `render()` on wasm through `renderer::render::escape_terrain_progressive`
  / `sim_terrain_progressive` (`gpu::settled` between turns), for a sharp
  frame at the terrain's own size; the still path past 2048 a side, or
  blurred.
- A build without `terrain` refuses terrain configs.
- Every tier of both terrains converges to the desktop still exactly, and
  so does the progressive loop.
- Found on the way: the terrain tiers' Auto showed the traced picture
  only from 8 samples, so at a target under 8 it showed the lit tier for
  ever, in the app's viewport too. It now shows from
  `min(8, target)`, as the escape solid's rule always did.

## 5. Tests

Native, skipping without a GPU:

- **Path tier:**
  - a Path Traced solid's session converges to `render()`'s still;
  - Auto shows the lit picture before 8 samples and the traced one after;
  - an edit restarts the trace and the drag frames are the walk's
    preview;
  - an exposure edit restarts the trace.
- **Accumulation:** a clamped grid's settled frame equals `render()`'s;
  the picture before the last offset is the first render, not a faded
  mean.
- **Terrains:** an escape and a simulation terrain session each
  converge to the desktop still, lit and path-traced; a camera gesture
  restarts it; the gallery crate's tests (built with `terrain` now)
  render a terrain through `render()` and get the terrain, not the flat
  picture.

## 6. Steps

1. The path-traced solid tier (1).
2. The accumulation (2).
3. Terrains: the feature in the gallery module; terrain frames in the
   session, escape and simulation; `render()`'s terrain on wasm through
   the progressive loop (4).
4. `wasm/README.md`; the smoke tests.

## 7. Decisions (the user, 2026-11-29)

- **D1.** Motion blur moves to the E4 branch.
- **D2.** Terrains in the gallery, live in sessions too (c).
