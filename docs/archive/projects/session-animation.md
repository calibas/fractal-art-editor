# Live sessions: animation at time t (E4)

> **Archived 2026-11-30** -- built and merged (PR #186), then two fixes from the browser's testing: a zoom re-tones the flame, and `set_iterations_per_thread` (64-16384, previews too). Left out, in [BACKLOG.md](../../projects/BACKLOG.md): motion blur for a 2D simulation and a path-traced solid in a session (the export blurs both). Reference: [wasm/README.md](../../../wasm/README.md), "Live sessions".

Design pass, 2026-11-29; branch `session-animation` once decided. The last
of the three later branches from live previews round 2: ffbrowser's E4 (its
`docs/editor-requests-live-previews.md`), agreed as proposed, and motion
blur, moved here from the path-traced branch (its D1).

ffbrowser asked for:

```ts
animation_open(anim_json: string): number
animation_config(handle: number, t_seconds: number): string
animation_info(handle: number): string     // { duration, loop_mode, tracks: [...] }
animation_close(handle: number): void
// and with E3: a session takes a time -- set_time(t), then frames
```

## 1. What exists (from the code)

- **`animation::FrameSource`** (the video export's and Python's): an
  animation over its base config, a frame's config by
  `AnimationController::evaluate_at_time` and `apply_animation_values`,
  and its motion-blur moments (`moment_configs`). Frame-indexed at an
  fps, and walked in order, because signal smoothing keeps state.
- **Python's animation API** (`wasm/python`, the template ffbrowser
  names) renders frame `n` on engines kept between frames:
  - a simulation runs on from the last frame's step;
  - a temporal effect's history is rebuilt by rendering the frames it
    remembers, unseen, when a frame comes out of order
    (`effects::warmup_frames`);
  - the moments are blended into each frame.
- **Tracks:**
  - Keyframes are pure in t.
  - Rhai script tracks are scrub-safe: a stateful one's state at t is
    replayed from a checkpoint each second, so any order of times sees
    the same values.
  - Signal tracks read the animation's own generators (LFOs and the
    like), which need no audio. An audio file's signal never reaches an
    export, and holds still with a warning there.
  - Signal smoothing keeps state, so it depends on the order of
    evaluation. That is the one order-dependent part.
- **Motion blur** is the animation's own setting (`MotionBlur { enabled,
  shutter, samples }`): each frame is the average over a shutter about
  its time, at `samples` moments.
- **Track targets are the session's keys** (E3's string keys, the track
  names), so a track and a `set` speak of the same thing.

## 2. The design

### 2.1 The API

```ts
// The session: an animation over its config, at a time.
session.set_animation(anim_json: string | null, fps?: number): string
    // -> { duration, loop_mode, tracks: [{ target, kind }], warnings }; null takes it off
session.set_time(t_seconds: number): void
session.time(): number
// keys() and describe(): an animated key says  animated: true

// Without a session or a GPU (a page that wants a frame's config).
animation_info(anim_json: string): string
animation_config(anim_json: string, base_json: string | null, t_seconds: number): string
```

The handle-based `animation_open/config/close` collapses into these. The
session holds the animation, and the stateless pair parses its input
each call, which is cheap beside a frame. If ffbrowser wants handles
anyway, they are a thin layer over the same code.

### 2.2 A frame at time t

- **The session's config is the base.** A frame draws the base with the
  tracks applied at the session's time. The track values go through the
  setter, as a script's `set` does, so their keys' update types decide
  what the frame does: a zoom track is a view change, and a variation's
  weight restarts the flame. Each value is an edit like any other.
- **Playback is the page's clock.** The page calls `set_time` each
  animation frame, then `frame()`. While the time moves, frames are
  previews: the least work, as during a drag. When it stops, the picture
  refines and converges. So playback is as smooth as editing, and a
  paused frame is a full picture.
- `fps` (30 by default) is the frame grid the temporal effects and the
  simulation's frames count in, as a video's.

### 2.3 Simulations under a timeline

A run is not invertible. Under a timeline, the config's step count at t
is a **target**, as the app treats it (`sim.steps` "a CAP to the panel's
transport and a TARGET to the animation timeline"):
- forward, the frames walk to it within their budget and say so (`step`
  short of the target until it is reached; not converged before);
- backward, the run starts again from the seed and walks to it, as the
  app does.

A long jump takes several frames, which is honest. Pause (E5's
`set_paused`) does not apply under a timeline: the time decides.

### 2.4 Temporal effects

A temporal effect (multi-pass, with history) remembers the frames before.
Playing forward at the page's fps, the frames are that history. When the
time jumps (a scrub), the session renders the frames the effect
remembers, unseen, before the frame, as Python and the video export do
(`effects::warmup_frames`). The effect clock is the video's
(`EffectClock::video(frame, fps)`).

### 2.5 Motion blur

When the animation's motion blur is on and the time rests, the picture
becomes the mean of its moments, built progressively as the escape
accumulation is: each engine's own way, as `render()` does.
- **Flames:** the moments' samples in one accumulation.
- **Escape:** the moments' renders averaged, with the AA offsets.
- **Simulations:** the moments' colourings averaged.
- **Terrains:** `render_viewport_moments`.

During playback the previews are unblurred. Converged once every moment
is in; the still equals `render()` given the same moments.

### 2.6 Edits under a timeline

`set` edits the base. A key a track drives is overwritten at every frame,
so its edit shows nothing. Such a key says `animated: true` in `keys()`
and `describe()`, and `set` on it answers `overridden: true` with the
change, not an error: the page can draw it read-only, or offer to edit the
track. **Editing tracks** is the page's: it holds the animation JSON,
edits keyframes there, and calls `set_animation` again. The session binds
the new animation and keeps its time.

### 2.7 What the session cannot give

- **Audio signals** hold still, with the warning the export gives.
- **Signal smoothing** follows the order of the session's `set_time`
  calls. Played forward at the session's fps it matches the video; after
  a scrub it settles over its own time constant. Keyframes, scripts and
  unsmoothed generators are exact at any t.
- **Size.** Rhai script tracks run Rhai, so the renderer module carries
  the Rhai evaluator. It already carries the parser, for formulas. The
  cost is measured before the branch is merged and reported in
  `wasm/README.md`'s size table.

## 3. Tests

- Without a GPU:
  - `animation_config` at t equals `FrameSource`'s config at the matching
    frame, for keyframe, script (stateful too) and generator tracks;
  - `animation_info` lists the tracks;
  - an animated key says so;
  - `set` on one answers `overridden`.
- **A flame session under a timeline:** `set_time` moves the picture,
  frames while it moves are previews, and the resting frame converges to
  `render()` of `animation_config` at t.
- **A simulation:** forward to a target over frames, then backward
  reseeds; the resting frame equals the Python module's frame at the
  matching index.
- **A temporal effect:** a scrub's frame equals the frame reached by
  playing up to it.
- **Motion blur:** the resting frame equals `render()` with the moments,
  for a flame and an escape picture.

## 4. Phases

1. The animation in the session and the stateless pair: `set_animation`,
   `set_time`, tracks through the setter, previews while the time moves,
   `animated` and `overridden`, the size measured.
2. Simulations under the timeline; temporal effects across a jump.
3. Motion blur at rest.

## 5. Decisions (the user, 2026-11-29)

- **D1** "Only in the renderer module if it's just a small size
  increase": measured with the time-t evaluation linked in (`wasm/render`,
  release, before wasm-bindgen), 13.53 to 13.76 MB raw (+1.7%) and 3.33
  to 3.39 MB gzipped (+58 KB, +1.8%), about what terrains cost. Kept in
  the renderer module.
- **D2** The session's `set_animation` / `set_time` and the stateless
  `animation_info` / `animation_config`.
- **D3** Previews during animation, as the app plays.
- **D4** Allowed: `overridden: true`, keys `animated`.
- **D5** Motion blur included, at rest; the page decides whether to offer
  it.

**Phase 1 built 2026-11-29** (`session::timeline`):
- `Doc::set_animation` / `set_time` / `time`; the config a frame draws is
  the base with the tracks at the time.
- `FrameSource::values_at_time` / `config_at_time`.
- Edits rebind the animation to the new base.
- Wrapping by the loop mode; `animated` and `overridden`.
- `animation_info` / `animation_config` in the module.
- A flame that played rests on the config at its time: the same picture
  as a cold session's, but not the same pixels, because orbits persist
  across view edits by design. The test holds it to that picture
  against another time's.

**Phase 2 built 2026-11-29:**
- **Simulations:** a track on `Sim.Steps` makes the count a target
  (`TimelineFrame::steps_follow_time`). The frames walk to it, as many
  steps as fit the frame. Going back before it reseeds and walks again,
  landing exactly where a run straight there does. Pause does not apply.
- **Temporal effects:** the effect clock under an animation is the app's
  viewport's (`renderer::effect_timeline`, moved from the app). A small
  step plays on, the same moment re-reads, and a jump starts a new
  history. This replaces 2.4's warmup: a scrub does not render the
  remembered frames, as the viewport does not (the trail effect
  remembers 240). The video export still warms up, and its frames are
  exact.

**Phase 3 built 2026-11-29**: motion blur at rest, from the animation's
setting or `set_motion_blur` (D5: the page decides whether to offer it).
- **Flames:** the dispatches round the moments (`set_moment`, whole
  rounds) into one accumulation, as `render()`; `restore_frame` when the
  blur goes.
- **Escape pictures:** the accumulation's items are moment by offset. A
  new moment's flame or texture is prepared first, as `render()` does,
  and the resting picture equals `render()`'s exactly.
- **Terrains:** `render_viewport_moments` over the frame's ground (the
  viewport's way; an export with moments that change the ground draws a
  ground each).
- **Left out:** a 2D simulation (its moments are each a run's state) and
  a path-traced solid (a trace a moment). Both need machinery of their
  own: the export still blurs them; a session draws them sharp.

## 6. The questions as they were put

- **D1. Where tracks run:** in the renderer module (recommended:
  `frame()` needs the config at t every frame, and a round trip through
  the script module each frame would be the page's to manage), at the
  Rhai evaluator's size, measured in phase 1. The alternative is the
  script module computing configs and the session taking them via a
  `set_config`.
- **D2. The API:** the session's `set_animation` / `set_time` and the
  stateless `animation_info` / `animation_config` (recommended), or
  ffbrowser's handle-based four as well.
- **D3. Playback:** the page's clock, previews while the time moves, a
  full picture at rest (recommended); or every played frame converged
  first (exact frames, slow playback).
- **D4. Edits on animated keys:** allowed with `overridden: true` and
  keys flagged `animated` (recommended), or refused.
- **D5. Motion blur:** at rest only (recommended), or in playback too, at
  `samples` times a frame's cost.
