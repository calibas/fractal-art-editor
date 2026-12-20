# WebAssembly (WASM) Build Guide

> **Two different WASM products.** This document is the **web app** —
> the full editor in a browser, built by `build-wasm.sh` / `.bat`. The
> other is the pair of headless **gallery modules** under `wasm/`
> (`render`, `script`), which take config JSON and return pixels; they
> are built with `wasm-pack` and documented in
> [wasm/README.md](../wasm/README.md).
>
> All three render engines work in the web app and in the gallery
> renderer `wasm/render`: every build carries them.

The live web app is `https://fractalsforall.com/editor/`; how it gets
there is [RELEASE.md §5](RELEASE.md).

## What runs in the browser

The same application as the desktop build: the library crate compiled
to `wasm32-unknown-unknown`, booted by `wasm_main` (`src/lib.rs`, a
`#[wasm_bindgen(start)]` function), drawing the same egui panels on a
canvas.

- **All four render modes** — 2D and 3D flames, escape-time fractals
  ([ESCAPE.md](main/ESCAPE.md)) and simulations
  ([SIMULATION.md](main/SIMULATION.md)).
- **The full variation registry** — 647 variations.
- **Colour modes** Palette, Speed and PathMap
  ([COLOR.md](main/COLOR.md)).
- **Presets** from `assets/presets.fae`, embedded in the module at
  compile time (`src/resources/presets.rs`).
- **Palette packs:** `starter_pack.json` is embedded; the other packs
  are listed by a manifest that `build.rs` generates from
  `assets/palettes/packs/` and are fetched on demand through
  `src/resources/` ([PALETTE_LIBRARY.md](main/PALETTE_LIBRARY.md)).
- **Files:** opening uses the browser's file picker
  (`trigger_browser_file_picker` in `src/app/mod.rs`, an
  `<input type="file">`) for `.fae` / `.flame` configs, animations,
  scripts and audio; saving and PNG export arrive as browser downloads
  (`trigger_browser_download`).
- **Settings** persist in the browser's `localStorage`
  (`src/storage/backend.rs`).
- **Online sync** ([ONLINE.md](main/ONLINE.md)).

What differs from desktop is mostly what a browser cannot do — list a
directory, block on the GPU, read a file without the user picking it.
The constraints that shape code are below.

## Building the web app

### Prerequisites

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.121
```

The CLI's version must match the `wasm-bindgen` crate in `Cargo.lock`
(0.2.121 at the time of writing); `wasm-bindgen` refuses a mismatch.

### Build

```bash
./build-wasm.sh            # Linux, macOS, Git Bash
build-wasm.bat             # Windows cmd
```

Both scripts do the same three things:

1. `cargo build --lib --target wasm32-unknown-unknown --profile dist`,
   with `RUSTFLAGS` set to `--cfg=web_sys_unstable_apis`,
   `--cfg getrandom_backend="wasm_js"`, `-C target-feature=+simd128`
   and a 64 MiB shadow stack (`-C link-arg=-zstack-size=67108864`).
   Setting `RUSTFLAGS` *replaces* the target's list in
   `.cargo/config.toml`, so the scripts repeat those flags; that file
   explains each one (getrandom 0.3's backend selection; the escape
   engine's vectorized bignum multiply; a default 1 MiB stack that
   overflows silently as `index out of bounds`).
2. `wasm-bindgen --target web --out-dir ./pkg` on the built module.
3. Copy `assets/palettes/packs/*.json` into `pkg/assets/palettes/packs/`.

The `.bat` runs `setlocal` first, so its `RUSTFLAGS` does not leak into
later native builds in the same window. The two scripts are parallel
implementations of one procedure and nothing checks that they agree
([RELEASE.md §7](RELEASE.md)).

### Profiles

| flag | profile | what it is for |
|---|---|---|
| (none) | `dist` | the shipped build: fat LTO, one codegen unit, stripped, `panic = "abort"`. About 16 MiB of `.wasm` (16.0 MiB when measured for the `dist-symbols` comment in `Cargo.toml`) |
| `--symbols` | `dist-symbols` | `dist`'s codegen exactly, with the symbol table kept (`strip = false`, `debug = false`). Writes the module and its JS glue to `./pkg-names/` and nothing to `./pkg`, which stays the shipped build; serve `pkg-names` in place of `pkg` to reproduce with names. 18.9 MiB against dist's 16.0 |
| `--debug` | `dist-debug` | debug info, debug assertions, overflow checks and unwinding panics, with thin LTO and 16 codegen units. A `debug_assert` or a wrapping subtraction fails at its source instead of corrupting an index somewhere else. Bigger and slower, and because it changes codegen it does not reproduce faults that depend on how the shipped build is optimized |

**`--dev-api`**, with any of the above: the editor talks to the local API
(ffapi on `http://localhost:3000`) instead of production
(`https://fractalsforall.com`). It sets `FAE_API_BASE_URL`, which
`build.rs` reads, for that build alone (the `.bat` keeps it inside its
`setlocal`), and `pkg/version.json` records the address as `api`.
`release.py sync-web` says in one prominent line whether it is copying a
DEV or a PRODUCTION editor build into ffbrowser, and copies either;
`deploy-web` refuses an editor build whose API is not the site it deploys
to -- a dev build on the live site would send every visitor's requests to
localhost.

Why `dist` and not `--release` (size, and the profile name recorded in
every PNG and in the Performance panel): [RELEASE.md §4c](RELEASE.md).
Why `dist-symbols` keeps `debug` off: emitting DWARF took the module
from 17 MB to 206 MB and changed its compile and instantiation timing
enough to hide the race it was built to catch (the comment on
`[profile.dist-symbols]` in `Cargo.toml`).

### Run locally

Serve the repository root (wasm will not instantiate from `file://`):

```bash
python -m http.server 8080      # or: npx serve
# open http://localhost:8080
```

`index.html` imports `./pkg/fae.js`. Palette packs are
fetched relative to the page, at `pkg/assets/palettes/packs/<file>`
(`WEB_PACKS_DIR`, read by `load_pack` in `src/resources/palettes.rs`) —
where the build copied them, so a local server and a deploy find them
the same way.

### Deploy

Upload `pkg/`, `index.html`, `css/` and `js/` (the virtual-keyboard
bridge). The list and the checks after an upload are in
[RELEASE.md §5](RELEASE.md).

The palette packs travel inside `pkg/` (`pkg/assets/palettes/packs/`),
which is where the web build fetches them; a unit test
(`both_wasm_build_scripts_copy_the_packs_where_the_web_build_fetches_them`)
holds both build scripts to that path. Builds before this fetched
`assets/palettes/packs/` beside the page, which the live site served
only from a hand-uploaded `/editor/assets/` copy; that copy is no longer
read. After a deploy, open a pack other than the embedded starter pack
in the Palette Library and check that it loads.

## JavaScript API — `WasmApi`

`src/wasm_api.rs` exports a `WasmApi` class (only in builds with the
`web-app` feature, which is on by default). It holds one config and
renders it headless — no canvas, no app — through the same
`renderer::render` the desktop CLI export uses
(`export_headless_wasm` in `src/app/export.rs`), so every render mode
works.

```javascript
import init, { WasmApi } from './pkg/fae.js';
await init();
const api = new WasmApi();
api.load_config_json(JSON.stringify(config));       // a .fae's JSON
const png = await api.export_png(800, 600, 256, false);
// width, height, iterations per thread, transparent [, premultiplied] -> Uint8Array (PNG, with metadata)
```

| method | does |
|---|---|
| `new WasmApi()` | an empty instance |
| `load_config_json(json)` | parse a `FractalConfig` |
| `load_config_from_url(url)` | read `?config=<base64 JSON>` or `?preset=<name>` from a URL |
| `load_preset(name)` | a built-in preset, by flame name (case-insensitive) |
| `get_preset_names()` | JSON array of preset names |
| `get_config_json()` | the loaded config, pretty-printed |
| `has_config()` | whether one is loaded |
| `export_png(w, h, ipt, transparent, premultiplied?)` | async; render and encode a PNG. `premultiplied` (optional, default false) is premultiplied alpha for a transparent export |
| `get_target_iterations()` / `set_target_iterations(n)` | the iteration target the next `export_png` renders to (set from the config's `max_iterations` on load) |
| `get_current_iterations()` / `get_progress()` | the **last export's** iterations, and that over the target; 0 before an export and after a load. An export is one awaited call, so there is nothing in flight to poll |
| `api_get_auth_status()`, `api_validate_token()` | online account state (cookie session) |
| `api_save_current_flame(name)`, `api_update_flame(id, name)`, `api_list_flames(page, per_page)`, `api_load_flame(id)`, `api_delete_flame(id)` | online flame storage, async ([ONLINE.md](main/ONLINE.md)) |
| `api_set_base_url(url)` | no-op, kept for old callers; the API URL is a compile-time constant |

The same file exports `PlanBench`, a test harness for Focused
Rendering's planner in the browser; `tests/visual/wasm/test_plan.py`
drives it.

## Gallery modules

The `wasm/` crates are separate, small modules — config JSON in, RGBA
out (`render`, `flame`, `escape`, `sim`), or script + seed in, config
out (`script`). Each is built with
`wasm-pack build --target web --release` in its own directory, does not
include the editor (they depend on this crate with
`default-features = false`, so `web-app` and `wasm_main` stay out), and
has its own `[profile.release]` tuned for size plus a `wasm-opt -Oz`
pass. Engines per module, from each `Cargo.toml`: `render` all three
(flame, escape-time, simulation), `flame` flame, `escape` escape-time,
`sim` simulation; `script` links all three, to generate configs. API, sizes and an
end-to-end example: [wasm/README.md](../wasm/README.md).
How they are gated and released: [RELEASE.md §5](RELEASE.md).

## Browser constraints

Rules for code that runs on the web. Desktop drivers tolerate most of
these violations, so a mistake shows up only in a browser — often as a
black canvas rather than an error.

- **WebGPU only.** There is no WebGL fallback: the renderer is built on
  compute shaders. Chrome / Edge 113+ and Firefox 121+ work; Safari's
  WebGPU is experimental; mobile browsers are limited.
- **`textureSample()` only in uniform control flow.** Inside a branch
  that varies per invocation, use `textureLoad()`. Browsers enforce
  the WGSL uniformity rules strictly.
- **Storage buffers per shader stage are scarce.** A browser counts
  every storage buffer in a bind group layout against
  `max_storage_buffers_per_shader_stage`, used or not — a fixed layout
  of eleven broke every flame on a laptop Chrome that allows ten. So
  the flame compute layout holds only the bindings its generated WGSL
  uses (`gpu::pipelines::used_bindings`, read from the source because
  naga is not in the web build), and the device asks for the adapter's
  own limit (`src/gpu/device.rs`). Two tests hold this:
  `a_layout_holds_every_binding_its_shader_uses` and
  `a_flame_renders_within_a_browsers_storage_limit`.
- **Limits start from `downlevel_webgl2_defaults()`** on the web, with
  storage-binding size, buffer size, 2D texture size and storage-buffer
  count raised to what the adapter reports. Every device the renderer
  makes -- the app's, the exports', the gallery module's -- takes its
  limits and features from one place, `src/gpu/requirements.rs`, which
  the gallery module also publishes as `requirements()`. A ceiling is
  read off the device (`device.limits()`), never off the request: a
  browser grants at least its defaults, so the downlevel request's 2048
  is not the device's.
- **No blocking device poll.** WebGPU cannot wait for the GPU, so
  nothing on the web may: GPU readbacks complete on a later frame, long
  work is a future polled a slice per frame (the Focused Rendering
  planner), and renderers that size their work from timing must not
  infer GPU cost from the gap between calls — on the web that gap is
  just the frame period (see the chunk sizing in
  `src/escape/renderer.rs`).
- **Firefox answers GPU callbacks late unless kicked.** Its GPU process
  notices finished work only when the page submits, or on a 100 ms
  timer, so a done callback, a buffer map or a present whose work
  finishes after its submit waits for the timer. Frame timing read that
  as a slow GPU: the editor's governor saw about 20 fps on a 120 Hz
  display, and the gallery module's pacer starved its previews.
  `src/gpu/kick.rs` submits an empty batch on a short timer while the
  app waits: after each editor frame until its work is done, through a
  session's frame, and in `gpu::settled`. Firefox only, by its user
  agent. A new wait on the GPU in a browser should come under one of these.
- **No directory listing.** Anything discovered by scanning a folder
  on desktop needs a build-time manifest on the web, as the palette
  packs have.
- **Panics abort.** `dist` sets `panic = "abort"`;
  `console_error_panic_hook` still prints the panic message to the
  console before the abort.

## Hunting a crash in the shipped build

A trap in the stripped `dist` bundle reaches the console as a bare
`RuntimeError: memory access out of bounds` (Chrome) or
`index out of bounds` (Firefox) at a byte offset, with no name.

1. **Read the offset before rebuilding.** An offset only means
   something against the module that produced it.
2. `python scripts/wasm-locate.py <offset|#index>` identifies the
   function containing it from `pkg/fae_bg.wasm` alone,
   using the string literals the function references and the export
   names that survive `strip`.
3. To keep names in the module, rebuild with `--symbols` (same
   codegen); for a bug that is not optimization-dependent, `--debug`
   turns on assertions and overflow checks so it fails at its source.

The investigation that produced these tools — and the tooling errors
that gave confident wrong answers on the way — is recorded in
[wasm-load-crash.md](archive/projects/wasm-load-crash.md).

### A lost device on Safari

Safari gives a lost device's reason, and in WebKit's source (2026-12)
`destroyed` comes from three places only:

- `device.destroy()`;
- 1,000 Metal command buffers made and not yet committed (`Queue.mm`).
  Every command encoder makes one, released when it is submitted or when
  the encoder is garbage-collected, so an encoder dropped unsubmitted
  each frame -- harmless on the desktop -- adds up;
- the page's GPU instance torn down in the GPU process, which destroys
  every device it holds.

In that source a GPU process killed for its memory, or a hang, is
`unknown` -- but a shipped Safari is older than WebKit's main, and both
iPhone failures below look like too much GPU work at once, so do not
rule a hang out on the reason alone. Never `return` from the frame loop
after its encoder is made: finish the frame, or submit what it holds.

**What an iPhone 13 showed (2026-12-09):**

- The editor lost its device while loading, and loaded with the GPU
  frame timer off. The timer's marks are empty passes with an end-of-pass
  timestamp, which lands after the work before it on Vulkan but not by
  any promise on Metal; a span that leaves the work out lets the governor
  run the full batch every frame. So the timer is off for an Apple GPU in
  a browser (`gpu::device::apple_gpu`), and `?gpu_timer=1` turns it on
  and logs its first spans (`GPU frame timer: frame ... ui ... engine
  ...`): spans near zero while the picture is heavy would confirm it.
- A Catalog preview of the GG Snowflake preset (20,000 steps of a
  512 x 512 grid) lost the device, while the preset played at its 30
  steps a frame. A poll returns at once in a browser, so the preview
  queued every step at once, 256 a submission. Now a headless simulation
  awaits the GPU between batches (`gpu::settled`), and a browser's
  submission is at most 32 steps (`WEB_MAX_STEPS_PER_SUBMIT`).
- The Coupled Turing Lattice's preview (`lattice4`: a 17 x 17 kernel,
  289 reads a cell a step, on the preview's 512 x 512 grid) still lost
  it: a fixed batch is wrong for some model. In a browser a headless
  simulation's batch is now sized by what the last one took, submission
  to "done", to about 100 ms (`render_sim`), from 4 steps.
- The Coupled Turing Lattice playing at more than 200 Steps per Frame
  lost it too. `run_steps` measured each submission by waiting on it,
  which returns at once in a browser, so a step read as free and the
  quality governor let any setting through: each frame queued more than
  the phone finished. Now in a browser each submission's done callback
  records its time (`WebStepTiming`), which the governor's cap
  (`steps_in`) and the next submission's size read, and the Run takes no
  steps while an earlier frame's are still on the GPU
  (`SimRenderer::busy`), so the queue stays a frame deep.
- Not a fault, but a cost: every escape-time or simulation preview makes
  a throwaway renderer for the tail ("FlameRenderer Created"), whose
  `load_config` compiles the flame's compute shaders, which the tail
  never runs ("Shaders recompiled during preset load").

**Switches for a phone**, read from the page's address (`url_param` in
`src/lib.rs`), logged at start (`URL switches: ...`):

- `?pixel_ratio=r`: the ratio the viewport's picture is shown at, in
  place of the web's cap of 1.5 (`WEB_MAX_PIXEL_RATIO`). An iPhone's
  egui works at 3; above the shown ratio egui draws the picture up.
  `pixel_ratio=1` runs no upscale pass (0.5's path); `pixel_ratio=3`
  draws up to the screen's pixels, as 0.6.0 did.
- `?gpu_timer=0`: the quality governor's GPU frame timer off (its
  timestamp-query passes, three a frame); `?gpu_timer=1` on where it is
  off by default (an Apple GPU), with its first 120 spans logged.

## Testing

- `python scripts/release.py check` compiles the library for
  `wasm32-unknown-unknown`, compiles both gallery crates and their
  tests, and checks the WASI module for pyfae (the
  `python module (WASI)` gate).
- `python scripts/release.py gallery` runs the gallery crates' tests
  before the modules deploy -- script parity, and `wasm/render`'s smoke
  tests, which render every engine -- and then builds pyfae and runs
  its tests.
- `tests/visual/wasm/test_wasm.py` renders the visual-suite configs in
  Chrome through `WasmApi.export_png`, driven by Selenium, and
  compares exact pixel hashes against `tests/visual/baseline/wasm/`.
- `tests/visual/wasm/test_plan.py` times the planner in the browser
  (`PlanBench`).

Details and commands: [TESTING-GUIDE.md §4](TESTING-GUIDE.md).

Older material — the original port, quick start and troubleshooting
notes — is in the archive: [README-WASM.md](archive/README-WASM.md),
[QUICKSTART-WASM.md](archive/QUICKSTART-WASM.md),
[WASM-TROUBLESHOOTING.md](archive/WASM-TROUBLESHOOTING.md),
[WASM-PROFILING.md](archive/WASM-PROFILING.md).
