# fflame WASM modules — usage guide

Standalone WebAssembly modules extracted from the fractal-flame
renderer, built to power the Endless Gallery (and any other web
embedding). This guide is self-contained on purpose — copy it into
whatever repo consumes the modules.

| module | does | size (raw / gzip) | needs |
| --- | --- | --- | --- |
| `fae-script` | script + seed + params → FractalConfig JSON | 6.83 MB / 1.97 MB | nothing (pure CPU; worker-safe) |
| `fae-render` | FractalConfig JSON + dims → RGBA pixels, **any render mode** | 10.95 MB / 3.06 MB | WebGPU |

Measured 2026-11-28 (`release.py build --only gallery`, gzip -9). Where
the bytes go in `fae-render`: 4.0 MB of code and 6.9 MB of data,
the data mostly text -- the 640 variation twins' Rhai (2.26 MB, 380 KB
gzipped), which the planners read for a built-in's bounds and inverse on
the web, the 647 variations' WGSL (1.76 MB, 215 KB gzipped; in
`fae-script` too, which never renders), and the escape, simulation and
core shaders (about 1.2 MB). Serve both with compression.

`wasm/python` is not one of these: it is the library built for WASI,
the engine of the Python package ([python/README.md](../python/README.md)).

**One renderer.** `fae-render` renders every mode — 2D and 3D
flames, escape-time fractals and simulations. (A terrain config renders
as its 2D picture: the module is not built with the `terrain`
feature.) It is the only gallery renderer: the single-engine modules `fflame-flame`, `fflame-escape` and `fflame-sim` were retired on 2026-11-04.
The engines now use each other — an escape-time lens, transformation or
Flame Attractor names flame variations, and a simulation's layers can
be warped by the flame — and a module without the 646-variation
catalogue drew those configs wrong without saying so: a Flame
Attractor came out blank, a lens was skipped. What they saved was
about 0.4 MB gzip each.

**Browser support:** WebGPU is required for rendering — Chrome/Edge
113+, Firefox 121+; Safari behind a flag. There is no WebGL fallback
(the renderer is compute-shader based). The script module runs
anywhere wasm runs, including Node.

## Building

```bash
# from the source repo
cd wasm/script && wasm-pack build --target web --release
cd wasm/render && wasm-pack build --target web --release
```

The renderer crate carries a native smoke test — `cargo test --profile
gallery-test` in its directory — which renders a config of every engine
on the machine's GPU, among them a Flame Attractor that needs the
variation catalogue.

Each produces a `pkg/` directory (ES module + `.wasm`) that is the
whole deliverable — copy or publish it as-is. The `Cargo.toml`s
already carry the wasm-opt flags the bundled binaryen needs
(`--enable-bulk-memory`, `--enable-nontrapping-float-to-int`).

Serve over http(s) — wasm won't instantiate from `file://`. Serve the
`.wasm` files with `Content-Encoding` support if you can; both modules
are text-heavy (embedded WGSL) and compress ~4×.

## The contract between the modules

A **FractalConfig JSON string** — the same format as the desktop app's
`.fae` files, with skip-if-default field stability. The script
module emits it, the renderer consumes it, and any `.fae` file from
the desktop app works too. Treat it as an opaque pass-through: don't
re-serialize it (key order and float formatting are part of the
byte-level determinism guarantee).

## `fae-script`

```js
import init, * as script from "./pkg/fae_script.js";
await init();   // in Node: await init({ module_or_path: bytesOfTheWasmFile })
```

### Calls

```js
script.list_scripts()  // → JSON string
// [ { id, name, kind: "generator"|"modifier", summary,
//     flags: { norng, palette }, params: [ <decl>... ] }, ... ]
//
// flags.norng    — the script ignores the seed: every seed produces the
//                  same output, so don't build a seed-varying UI on it.
// flags.palette  — the script generates a palette (belongs in a palette
//                  picker as well as the modifier list).

script.script_source(id)          // → the script's source text, by id
script.collect_params(source)     // → {name, kind, flags, params} for arbitrary source
script.compile(kind, source)      // → check any Rhai source (see "Checking a Rhai source")

script.run(source, seed, paramsJson)               // generator: starts from the default config
script.run_on(source, seed, paramsJson, baseJson)  // modifier: applied to baseJson
// both → envelope JSON:
// { name, kind, warnings: [..], messages: [..],
//   config_json: "<FractalConfig JSON — pass through untouched>",
//   animation_json: "<.anim JSON>" | null }
```

- **`seed` is a `u64`, passed as a JS `BigInt`** (`run(src, 42n, "{}")`).
  See "Seeds" below.
- `paramsJson` is a `{key: value}` object string. Values by declared
  type: `float`/`int` → number, `bool` → boolean, `text` → string,
  `choice` → option name (case-insensitive) or index, `color` →
  `"#rrggbb"` or `[r, g, b]` (0–1 floats). Unknown keys are an
  **error**, not a warning. `"{}"` runs the declared defaults.
- `messages` are the script's `print()` output; `warnings` are
  non-fatal problems. All errors reject/throw with a message that
  includes the script's line number where one applies.
- `animation_json` is non-null when the script defined an animation
  (e.g. the turntable modifier): the same standalone `.anim` JSON the
  desktop CLI writes, carrying the flame as its `base_config`.

### Param declarations (`params` entries)

```
{type:"float"|"int",  key, label, default, min, max}
{type:"bool",         key, label, default}
{type:"choice",       key, label, options: [..], default: index}
{type:"text",         key, label, default, max_len}
{type:"color",        key, label, default: [r, g, b]}
```

### Composing a pipeline (the gallery's hallway + rooms)

Fold modifiers over a generator, every stage with the same seed `n` —
image `n` is then a pure function of (generator, rooms, n):

```js
let env = JSON.parse(script.run(genSource, n, "{}"));
for (const room of rooms) {
  env = JSON.parse(script.run_on(room.source, n, JSON.stringify(room.params), env.config_json));
}
// env.config_json → renderer
```

### Determinism guarantee

Script + seed + params ⇒ **byte-identical** `config_json` everywhere —
browser wasm, Node wasm, desktop CLI, Python bindings. The script RNG
is a pinned-algorithm PCG64-MCG with a fixed seed-expansion function;
neither can shift under a dependency bump. Enforced by
`tests/cli_parity.rs` (native, against committed CLI fixtures) and
`check_node_parity.mjs` (the built wasm artifact under Node).

### Seeds — a ring of 2⁶⁴

**Seeds are a circle, not a line.** The step after `u64::MAX` is `0`,
and the step before `0` is `u64::MAX`. A gallery is a loop, so walking
past either end continues rather than stopping or erroring.

```
… 18446744073709551614 → 18446744073709551615 → 0 → 1 → 2 …
                                      (wraps here)
```

- Full range **u64**: `0` … `18_446_744_073_709_551_615` (2⁶⁴−1).
  Nothing special happens at 2³² or 2⁵³ — those are language limits,
  not ring boundaries.
- **`-1` is the last position** (`2⁶⁴−1`), i.e. one step back from the
  start. Note it is *not* `2⁶³−1` — that value is `i64::MAX` and sits
  exactly halfway round the ring, an ordinary interior position.
- Any integer names a position: values are reduced modulo 2⁶⁴, so
  `2⁶⁴ ≡ 0`, `2⁶⁴+1 ≡ 1`, `-2 ≡ 2⁶⁴−2`.
- Distinct positions are unrelated random streams; consecutive seeds
  are deliberately scrambled far apart (SplitMix64 expansion), so
  "reroll = seed + 1" gives an unrelated flame and a walk never drifts
  through near-identical images.

Every door applies the same reduction, so a position means the same
thing wherever it is opened — verified by test at each one:

| door | how a seed is given | reduction |
| --- | --- | --- |
| JS / wasm | `BigInt` — `run(src, -1n, "{}")` | wasm-bindgen, mod 2⁶⁴ |
| Python | any `int` — `run_script(src, seed=-1)` | `x & (2**64 - 1)` |
| CLI | `--seed -1` | `i128 as u64` |
| Rust | `u64` | already on the ring |

**JS caveat — this is the one that bites.** `Number` is exact only to
2⁵³−1 (`9_007_199_254_740_991`), which is 1/2048th of the ring, and it
*rounds* rather than wrapping. Keep seeds as `BigInt` end to end:

```js
const onRing = (v) => BigInt.asUintN(64, v);   // the same mod 2^64
let seed = onRing(BigInt(urlValue));           // never parseInt/Number
seed = onRing(seed + 1n);                      // walks past the top to 0
```

Also avoid comparing seeds to decide how far to walk — `next < seed + n`
inverts once the value wraps. Count positions instead.

## `fae-render`

```js
import init, * as render from "./pkg/fae_render.js";
await init();
const found = JSON.parse(await render.probe());   // rejects with a clear message if WebGPU is unavailable
```

### Before rendering: requirements, probe, logging

- `render.requirements()` returns, as JSON and **without touching the
  GPU**, what the renderer asks of a device, in WebGPU's names:
  `{ api: "webgpu", features: { required: [], optional: [{ name, without }] },
  limits: { maxStorageBuffersPerShaderStage, maxStorageBufferBindingSize,
  maxBufferSize, maxTextureDimension2D } }`. The limits are WebGPU's own
  floors, so any WebGPU adapter qualifies; `without` says what renders
  differently on a device lacking an optional feature (no
  `float32-filterable`: density effects are skipped). The same facts
  every device the renderer makes is built from
  (`fae::gpu::requirements`), so a page's own check cannot drift from
  the module.
- `render.probe()` resolves to what it found:
  `{ ok, adapter: { name, backend, device_type, driver }, max_dimension,
  features: [...], missing: [...], degraded: [...] }`. `max_dimension` is
  the largest render a side on this device (the device's own
  `maxTextureDimension2D`, commonly 8192 or 16384).
- `render.compile(kind, source)` checks a Rhai source without the GPU:
  see "Checking a Rhai source" below.
- `render.set_log_level(level)`: `"off"`, `"error"` (the default),
  `"warn"` (a Rhai source that did not compile, with every diagnostic),
  `"info"`, `"debug"` or `"trace"`, to the browser console.

### Checking a Rhai source

Both modules have `compile(kind, source)`: the check the desktop Formula
Editor makes before Use (`storage::library::check`) --
the language, then what the kind builds (a colouring that colours
nothing, a variation's, an effect's or a simulation's module, a solid's
walk). It registers nothing and needs no GPU, so it can run as the user
types.

```js
const r = JSON.parse(render.compile("formula", source));   // "" reads the kind from the source
// { ok, kind: "formula", title,
//   errors: [ { line, column, message, stage } ],   // line/column 1-based, null when unknown
//   warnings: [ { line, column, message, stage: "lint" } ],
//   parameters: [ ... ] }                           // when ok: the API's Parameter shape
```

- `kind` is the API's name: `formula`, `coloring`, `field`,
  `field_coloring`, `solid`, `sim_model`, `sim_coloring`, `variation`,
  `effect`, and in **`fae-script` only** `track`, `generator`,
  `modifier`, `library`. The renderer's `compile()` answers those with a
  `"kind"` error: checking them needs the script host and the track
  runner, which the renderer does not carry (about 0.4 MB of code).
- `stage`: `"kind"` (the source is another kind than the one asked for,
  or none at all), `"check"` (parsing, names, types), `"build"` (the
  kind's own compile).
- `warnings`: what compiles but may not mean what it says, never a
  reason `ok` is false: operators mixed without parentheses whose Rhai
  precedence is not C's (`v0 + a ^ b` is `(v0 + a) ^ b`), each with its
  line and column and the stage `"lint"` (`lang::rhai::operator_mixes`).
- `parameters` are what a script published from this source carries
  (ffapi stores them as sent), including a GPU kind's, which
  `collect_params` refuses.
- `category`, an effect's alone: `density` when its `INFO.category` says
  so, else `color`. Send it with the script when saving (ffapi files the
  effect under it, migration 128).
- A shader the compiler produced that the GPU then refuses is not found
  here (the web build has no WGSL validator): `render()` reports it, as
  "the GPU refused the render".

### Render

```js
const t = await render.render(configJson, width, height, iterations, iterationsPerThread);
// t.pixels     Uint8Array, RGBA8, width*height*4 bytes
// t.width, t.height
// t.iterations actually run (number)
// t.ms         render wall time

ctx.putImageData(new ImageData(new Uint8ClampedArray(t.pixels), t.width, t.height), 0, 0);
// PNG, if wanted: canvas.toBlob(...) — the module ships no image codecs.
```

- `iterations` caps the total chaos-game budget; omit to use the
  config's own `max_iterations`. Rule of thumb: quality scales with
  iterations **per pixel** — 30M at 512×512 (~115/px) is a good tile,
  and a 2× larger edge wants ~4× the iterations for the same look.
- `iterationsPerThread` (optional, default 1024, clamped to 64–16384) is
  how many iterations each GPU thread runs in one dispatch. Orbits
  **persist across dispatches** — each thread resumes where the last
  dispatch left it, and burn-in is paid when the orbits start, not once
  per dispatch — so this slices the budget rather than setting how deep an
  orbit gets. It does not change the total budget (`iterations` does
  that) and the picture does not depend on it; the exact pixels do,
  because each dispatch seeds its own random streams. The default is
  the CLI's and Python's, so the same config and budget give their
  pixels on the same machine.
- **Inputs are treated as hostile**, because a config and a URL are both
  shareable artifacts:
  - dimensions are checked against the device's
    `max_texture_dimension_2d` (`probe()`'s `max_dimension`) and rejected
    with an error — they are not passed through to fail deeper. (Until
    2026-11-28 the module read this off the downlevel limits it
    requested and refused anything past 2048.)
  - the iteration budget is clamped to 8e9, from *both* the argument and
    the config's own `max_iterations` (an unclamped 5e11 ran for 90+
    seconds — a frozen tab);
  - wgpu validation and out-of-memory errors during a render are caught
    by error scopes and **fail the render** with the GPU's message,
    rather than panicking (a panic poisons the module until the page
    reloads) or coming back as a blank image;
  - **a config this build cannot draw is refused**, with the reason,
    rather than drawn with a default in its place: an escape formula or
    colouring, simulation model or colouring this build has no entry
    for, or a carried Rhai source that does not compile -- the error
    names it and gives the source's first error as `line:col: error:
    message`. (It used to render the engine's default: a Mandelbrot for
    a broken formula.)
  Renders still fail by returning `Err`; the module should never abort.
- **Serialize renders** (one at a time). The gallery uses a one-deep
  promise queue; concurrent calls would contend for the GPU and win
  nothing.
- GPU renders are *not* bit-reproducible across machines/backends —
  the config JSON is the deterministic artifact, pixels are not.
- Device lifecycle is internal: **one device and one renderer are
  reused across calls**, built on the first `render` and rebuilt only
  when the tile size changes (the old renderer is destroyed
  explicitly). A device per render was tried first and is what a long
  gallery scroll exhausted — WebGPU leaves dropped buffers to the JS
  GC, so `requestDevice` eventually failed with "Not enough memory
  left". Reuse also keeps the shader cache warm across configs that
  share a variation set. `render.release()` frees the device and
  everything on it when the page is done; the next `render` builds a
  new one. A simulation tile builds its grid afresh on every call and
  destroys it when the call returns.
- 3D configs (`render_mode: "3d"`) render exactly like the desktop
  app; nothing extra to do. Animation is **not** in this module: it
  renders stills. An Animation-wing consumer renders frames by
  applying the `.anim` track data to configs itself (API to come).

### Live sessions

A `Session` keeps a config and its engines between calls and draws a
frame at a time: drag to pan, wheel to zoom, sliders that re-render, a
flame that keeps sharpening, a simulation that keeps evolving
([docs/archive/projects/live-session.md](../docs/archive/projects/live-session.md)).

```js
const s = new render.Session(configJson);          // throws for a config it cannot draw
const f = await s.frame(width, height, 25);        // budget in ms (default 25)
ctx.putImageData(new ImageData(new Uint8ClampedArray(f.pixels), f.width, f.height), 0, 0);
// f.converged  nothing more to add until the next edit: stop calling
// f.progress   0..1 or undefined;  f.restarted  this frame began a new picture
// f.iterations a flame's samples;  f.step       a simulation's step
// f.steps_run  the steps this frame ran;  f.paused
// f.preview    a quick frame drawn while edits come in; the full picture follows
// f.samples    a path-traced solid's samples so far

s.set("Escape.MaxIter", "500");                    // JSON value; track or file names
s.set("Escape.Formula", '"weierstrass"');           // a pick does the panel's work
s.set("Palette", '"Fire"');                         // a library name, or the palette object
s.get("Escape.ZoomLog2");  s.describe("Escape.Coloring");  s.keys();
s.gesture('{"type":"zoom","wheel":-120,"x":300,"y":200}');
s.set_target('{"samples_per_pixel":400}');          // a flame's convergence; "null" = automatic
s.set_iterations_per_thread(1024);                 // a flame's dispatch length, 64-16384
s.set_paused(true);  s.paused();                   // a simulation held; keep calling frame()
s.set_source(rhaiText);                            // the Rhai editor's preview: JSON as compile()
s.set_animation(animJson, 30);  s.set_time(t);  s.time();   // an animation at a time
s.set_motion_blur(true);                           // over the animation's own setting
render.animation_info(animJson);  render.animation_config(animJson, baseJson, t);   // no session, no GPU
s.reseed();  s.config_json();
s.free();                                           // its GPU memory, now
```

- **A frame** goes on from the last one: a flame keeps accumulating to
  its target (automatic: about 115 samples a pixel, never past the
  config's `max_iterations`), an escape picture renders a chunk at a time
  until it is final, a simulation steps on to `sim.steps`, its cap (0:
  none). A flame's or escape picture's work follows the budget: the
  session fits a line through recent frames' times against their work,
  so the fixed costs of a frame (the tail, the readback) do not starve
  the work -- it keeps at least half the budget. A converged frame
  returns the last picture without GPU work.
- **While edits come in** (within 100 ms of the last), frames are
  previews (`preview: true`, never `converged`), as the app draws a drag:
  a flame's frame shows its own samples alone at the least work (the
  editor's overwrite mode), the edited view whole; an escape picture
  walks without its antialiasing (as the app's governor drops it while
  the picture moves), and a mode-D formula (an IFS attractor or solid)
  a pixel in each 2x2 block too, still in chunks: a slow view's preview
  may take several frames, its `progress` saying how far. The frame
  after the edits stop starts
  the full picture (`restarted: true`) and it refines from there. A
  flame's view edit (zoom, pan, rotation, the 3D camera) starts the
  samples over without reloading the flame; the first picture and a new
  size are not edits.
- **A simulation** runs on its config's grid (`sim.grid`, 512x512 when
  a file names none), whatever the canvas: the canvas only changes how
  the field is shown, so a session, the app and an export at any size run
  the same simulation. It runs its steps a frame (`Sim.StepsPerFrame`,
  1-4096) capped at what fits the frame budget, at least one -- from a
  few steps at a run's start, doubling until the step cost is known --
  so each frame shows a new step and the run plays slower than asked
  rather than let a frame run long; `steps_run` says how many ran. A
  page wanting the setting's full speed passes a larger budget.
  `set_paused(true)` holds it:
  frames still colour, tone and follow edits, but take no steps, and are
  `converged` (so a page can stop calling until something changes).
  Let go at its cap, a run goes on past it until the cap changes, as the
  app's Run does; `reseed()` starts over.
- **An edit** restarts the picture at the next frame (`restarted`) -- except a tone or
  effect edit (exposure, gamma, an effect's parameter), which tone-maps
  the samples it has again. Edits made while a frame is in flight apply
  to the next one; a second `frame()` on the same session while one is
  in flight is an error. Resizing is calling `frame()` at a new size.
- **`set_source(source)`** puts a Rhai script being edited in place of
  the one of its kind the config runs: an escape formula, field or solid
  in the formula's place, a colouring in the colouring's, a simulation
  model or colouring in the base layer's (and every layer's that ran the
  one replaced); a variation or effect moves every instance of an
  earlier version of it, or of the built-in its twin is a copy of, to
  the new version, weights and parameters kept. It is checked first, as
  `compile()` checks it; with errors the config is left as it was (the
  last good version keeps drawing) and the answer is the check's,
  `{ ok: false, errors }`. A source that does not parse mid-typing is
  checked as the kind last set. A variation or effect without an id of
  its own is given one, the same for the session, returned as
  `id_minted`. Debounce it: each call compiles.
- **`set` and `gesture`** return `{ changed: [{ key, value }],
  keys_changed }`; `keys_changed` means the controls to show moved (a
  formula picked: its parameters replace the old ones), so call `keys()`
  again. `describe` returns `{ type, key, label, default?, min?, max?,
  options?, angle?, wrap?, step? | step_factor? }` -- `type` one of
  `float`, `int`, `bool`, `choice`, `decimal` (an exact escape centre),
  `palette`, `text`, `color`; an angle says its stored unit
  (`"radians"`, `"degrees"`), shown in degrees, and the view's angles are
  ranged a half turn either way with `wrap: true`. `step` is added per
  step (an angle's is a degree; a pan's is a twentieth of what shows, so
  describe it again after a zoom); a log-scaled control's `step_factor`
  multiplies. A palette's `options` are `{ name, colors }`, 32 colours
  (`#rrggbb`) along each for a strip. `keys()` gives each parameter its
  `owner`, `{ kind, name }` (`variation`, `formula`, `field`, `solid`,
  `coloring`, `sim_model`, `sim_coloring`, `effect`), so a page can put
  an item's own first.
- **Gestures**, in canvas pixels from the top left: `{type:"pan", dx, dy}`,
  `{type:"zoom", wheel (DOM deltaY in pixels) or factor, x, y}`,
  `{type:"turn", dx, dy, x, y}` (a secondary or Ctrl drag),
  `{type:"pinch", factor, dx, dy, twist, x, y}`, `{type:"reset"}`; each
  may carry `fine: true` (a quarter of the motion, as Shift in the app)
  and `w, h` (needed before the first frame).
- **One device** serves every session and `render()`; `free()` releases
  exactly one session's renderers, and `release()` frees the device only
  when no session is alive. Every method throws rather than traps.
- **A solid in Path Traced or Auto** renders its lit walk, then path
  traces a call a frame (the tracer sizes its own calls on the GPU) to
  its `path.samples`; Auto shows the walk's picture until 8 samples.
  `samples` counts them; the converged frame is `render()`'s still.
- **An escape picture whose supersample the device cannot hold** at the
  canvas's size (in a browser often, its storage limit being small) is
  made up as `render()` makes it: further jittered renders, averaged, one
  at a time after the first settles. The first settled render shows
  until the last is in; the converged frame is `render()`'s still.
- **Terrains** (escape and simulation): the module carries them. A
  session draws a terrain as the app's viewport does -- its sections (or
  a simulation's ground, after each step), then a frame of its tier: lit
  passes folded in, Path Traced to its samples, Auto lit while the view
  moves and traced once it rests -- and converges to `render()`'s still.
  Gestures move its 3D camera.
- **An animation at a time** (`set_animation(anim_json, fps?)`, then
  `set_time(t)` each frame): a frame draws the session's config -- the
  animation's base -- with the tracks at the time applied. The time
  wraps by the animation's loop mode. Moving it is an edit of the keys
  the tracks write, so while it keeps moving the frames are previews,
  and at rest the picture refines, as the app plays. `set` edits the
  base; a key a track writes answers `overridden: true` (the track's
  value shows), and `keys()`/`describe()` mark it `animated: true`.
  Editing the tracks is the page's: it changes the animation JSON and
  sets it again. Keyframes and script tracks give the same values at any
  time in any order; signal smoothing follows the order of the calls; an
  audio file's signal holds still, with a warning. `animation_info` and
  `animation_config` give the same without a session or a GPU.
- **Under an animation**, a simulation whose `Sim.Steps` a track drives
  walks to the count at the time (a target: as many steps as fit a
  frame), and back before it runs again from the seed. A temporal effect
  (trails) carries its history over playback's small steps and starts a
  new one at a jump, as the app's viewport.
- **Motion blur** (the animation's `motion_blur`, or `set_motion_blur`):
  at rest the picture is the mean over the shutter, at its number of
  moments -- a flame's dispatches round the moments into one
  accumulation, an escape picture's renders averaged (with the
  antialiasing's offsets), a terrain's passes round the moments' views --
  at that many times a picture's work; previews stay sharp. An escape
  picture's equals `render()`'s with the same moments. Not yet a 2D
  simulation's or a path-traced solid's.

## Minimal end-to-end example

```html
<canvas id="c" width="512" height="512"></canvas>
<script type="module">
  import initScript, * as script from "./pkg-script/fae_script.js";
  import initRender, * as render from "./pkg-render/fae_render.js";

  await Promise.all([initScript(), initRender()]);
  await render.probe();

  const src = script.script_source("basic_random");
  const env = JSON.parse(script.run(src, 7n, "{}"));
  const t = await render.render(env.config_json, 512, 512, 30_000_000);

  document.getElementById("c").getContext("2d")
    .putImageData(new ImageData(new Uint8ClampedArray(t.pixels), 512, 512), 0, 0);
</script>
```

## Testing the modules

`python scripts/release.py gallery` runs both, before the modules
deploy; `release.py check` only checks they compile. One by hand:

```bash
cd wasm/script && cargo test --profile gallery-test   # CLI-parity: byte-identical fixtures
cd wasm/render && cargo test --profile gallery-test   # GPU smoke test (skips without an adapter)
node wasm/script/check_node_parity.mjs  # the BUILT wasm artifact vs the same fixtures
```
