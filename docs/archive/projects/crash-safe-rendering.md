# Crash-safe rendering: survive a lost device, and do not walk back into it

> **Archived 2026-12-12** -- finished: merged (PR #193) and checked in the app by the user. Reference: [UI.md](../../main/UI.md) (*After a lost GPU device*), [TESTING-GUIDE.md](../../TESTING-GUIDE.md) (*A lost GPU device, simulated*), [RELEASE.md](../../RELEASE.md) (the `dist-desktop` profile).

**Status 2026-12-12: DONE**, merged (PR #193), for 0.7.0
([v0.7.0-release.md](../../projects/v0.7.0-release.md)); all three decisions made
(section 5). How the build differs from the plan, and what was measured:
section 7. The user checked it in the app, the preview path included.

## 1. The problem

A heavy script can make the GPU driver reset (a submission past Windows'
~2 s watchdog). Since 2026-12-10 the app survives the losses whose
device-lost callback fires before a poll meets them
([BACKLOG.md](../../projects/BACKLOG.md), the device-loss item), and resumable orbits
removed the heavy escape-time formulas' resets. Two things remain, the
user's (2026-12-11):

1. **A loss met first by a poll still aborts the app.** wgpu 29 (and 30)
   raises a lost device in `Device::poll` as a fatal error, and the dist
   build is `panic = "abort"`.
2. **Recovering is not always the right answer.** A rebuilt device that
   renders the same thing again loses itself again. The worst case today:
   a script loaded into the Catalog has its preview rendered at once
   (`ui::inventory_preview::Previews::generate_one`, whenever its row is
   drawn), and previews are cached only when they finish
   (`storage::thumbnail_cache`). A preview that crashes the app is tried
   again the next time the list is shown: the Catalog is unusable while the
   script is there. A viewport that keeps drawing the picture that lost the
   device, or the next frame of an animation, loops the same way.

(The app opens on the first preset, not the last session's picture, so
there is no loop at startup itself.)

## 2. Survive: an unwinding desktop build (the user's pick, 2026-12-11)

- **A desktop profile that unwinds**, `dist-desktop`: `dist` with
  `panic = "unwind"`. The web build stays `dist` (`abort`). `build.rs`
  already gives any custom profile the deployed API; the profile's name is
  what PNG metadata records. `release.py`'s desktop build,
  `scripts/make_windows_zip.py` and `scripts/make_macos_app.py` point at
  `target/dist-desktop/`. RELEASE.md and CLAUDE.md name it.
- **Caught where a loss can be met:** around the frame (`App::render`, the
  redraw handler) and around a Catalog preview. A caught panic while the
  device-lost flag is up (`gpu::device::lost_pending`) is a lost device:
  the frame is abandoned and the rebuild runs. Any other panic is resumed:
  a bug still crashes, as it should.
- The panic hook (`main.rs`) marks a caught panic as recovered in
  crash.log, so the log tells a survived loss from a crash.
- Background threads (the orbit worker, exports on their own device) are
  not covered: an export has its own device and its own error path.

## 3. Do not walk back into it: quarantine what was rendering

**A breadcrumb.** Before GPU work on something identifiable, the app writes
what it is to a small file in the data directory, `gpu_inflight.json`, and
clears it when that work finishes or is replaced:
- a Catalog (or Fractal Browser) preview: the entry's key;
- the viewport: the picture's identity (the config's hash, its name) when
  it starts rendering a new one -- not every frame.

**After a loss** (recovered), and **at startup after an abnormal exit** (the
breadcrumb is still there), what it names is quarantined:
- **A preview** is not rendered again on its own. Its tile says the GPU
  stopped while drawing it, with **Try again** (which takes it off the
  list). The quarantine list persists (`gpu_quarantine.json`), so a
  restart does not undo it; deleting or editing the entry clears it.
- **The viewport** stops rendering and shows the last picture it had, with
  a banner: the GPU stopped while drawing this; **Render again**, or
  **Undo** (the edit that led to it) -- nothing drawn until one is chosen.
  An animation playing pauses.

**A loss budget.** A second loss within two minutes of a recovery stops all
automatic GPU work -- previews, the viewport, a playing animation -- until
the user resumes from the banner. No rebuild loop.

## 4. Previews of the user's own scripts

The breadcrumb makes a crashing preview cost one crash, not a loop. The
question is whether it should cost even that (section 5, decision 1):
- **(a) Auto, quarantined** (recommended): a loaded script's preview is
  rendered as now; one that loses the device is quarantined (with the
  unwinding build, usually without the app going down at all).
- **(b) On request:** previews of scripts the user loaded (not shipped,
  not adopted from the online library) are drawn only on a click.

## 5. Decisions (the user, 2026-12-11: every recommendation)

1. Previews of scripts the user loaded: **auto, quarantined** (4a).
2. After a recovered loss, the viewport **stops and asks**: the last
   picture kept, Render again or Undo.
3. The loss budget: **two losses in two minutes** stop automatic rendering
   until the user resumes.

## 6. Order of work

1. The `dist-desktop` profile and the release scripts; check that a dist
   build still ships (size measured against `dist`).
2. The catches around the frame and a preview; the panic hook's mark.
3. The breadcrumb and the quarantine (previews, then the viewport).
4. The loss budget and the banner.
5. Tests:
   - a test-only switch injects the fatal poll's panic at a chosen poll, so
     the recovery path runs without a real driver reset (resets are not
     induced on purpose);
   - a preview whose render panics so is quarantined, persisted, and
     released by Try again;
   - the breadcrumb left by a "crashed" run quarantines on the next start;
   - two injected losses in a row stop automatic rendering.
6. Docs: UI.md (the banner, the preview tile), RELEASE.md (the profile),
   CLAUDE.md (the build line), BACKLOG (the device-loss item closed).

## 7. As built (2026-12-11)

The code is `gpu::recovery` (the quarantine, the breadcrumb, `LossPolicy`,
`guarded_preview`, the placeholder), the catch in the redraw handler
(`app/mod.rs`, around `App::update` + `App::render`), `gpu::device::Frame`,
the banner (`PanelViewer::gpu_hold_banner`), and the Rendering menu's and
the Catalog info pane's Try Again.

Where it differs from the plan:
- **One catch, around the frame.** Catalog and Fractal Browser previews
  render inside the frame (after the UI), so the frame's catch covers
  them; `guarded_preview` keeps the breadcrumb up while one renders, and a
  preview whose device was lost without a panic (the callback fired in a
  poll that returned) returns nothing and stays in flight for the
  recovery to quarantine.
- **The viewport is not breadcrumbed on disk.** The app opens on the first
  preset, so a viewport that lost the device cannot loop at startup; its
  hold is in memory only. The breadcrumb is the previews'.
- **After the rebuild the viewport is blank**, not the last picture: the
  picture's textures belonged to the lost device. The banner says what
  happened.
- **A quarantined preview's key is its config's hash** (FNV-1a over its
  JSON), so the same picture is quarantined in every gallery. Its tile is
  a dark square crossed in red (`recovery::placeholder`), shown and never
  cached; Try Again (the info pane: that entry; the Rendering menu, while
  any are stopped: all, the names in its tooltip) lets it out, and the
  galleries drop their placeholder textures (`recovery::releases`).
- **The test switch is an environment variable**, desktop builds:
  `FAE_SIMULATE_DEVICE_LOSS=<viewport|preview>[:<count>]` raises the
  device-lost flags and panics with wgpu's fatal poll's message at that
  point, the first `count` times. Unit tests cover the policy (a
  preview's panic leaves it in flight; the recovery quarantines it,
  persisted, released by Try again; a loss with none in flight holds the
  viewport; a second within two minutes holds all, never loosened; a
  breadcrumb left by a run that went down quarantines at the next start)
  against an in-memory store, never the user's files.
- **The web app** keeps `abort`: a loss there is the page's reload notice
  as before. Its Catalog previews write the breadcrumb (localStorage), so
  a reload after a loss quarantines the preview that caused it; the
  Fractal Browser's web previews are not guarded.

**Found by the simulated loss:** the frame's surface texture. A panic
mid-frame drops the acquired `SurfaceTexture` while unwinding, and wgpu
skips its discard while a thread panics (and on a lost device the discard
is itself a fatal error). The surface then still counts its swapchain
image as acquired, and dropping the surface in the rebuild trips
wgpu-hal's "SwapchainAcquireSemaphore that is still in use" assert -- an
abort. Leaving the old surface alive instead fails too: the new surface
cannot configure ("Native window is in use"). `gpu::device::Frame` wraps
the frame and, when a panic drops it, calls `Texture::destroy` on the
surface texture, which releases the swapchain image without asking
whether the device lives (wgpu-core 29's `Texture::destroy`, its
`Surface` arm). The rebuild's opening poll is skipped on a lost device.

**The unwinding build's cost** (2026-12-11, the same tree as `dist` and
`dist-desktop`, Windows, GTX 1660 SUPER):

| | `dist` (abort) | `dist-desktop` (unwind) |
|---|---|---|
| Binary | 35.4 MB | 48.8 MB (+38%) |
| Zipped (deflate 9) | 13.7 MB | 16.7 MB (+22%) |
| Building the crate (fat LTO, deps fresh) | 12m 0s | 13m 2s (+9%) |
| CLI exports, 800x600, the visual suite's 2d/3d/solid/escape/sim folders (259 configs), median of 3 alternating rounds | 168.6 s | 167.5 s (0.994) |

No speed cost: every folder within run-to-run noise (0.965-1.006). The
size is the unwind tables and landing pads.

**Seen in the app** (release build, `FAE_SIMULATE_DEVICE_LOSS`): one
viewport loss rebuilt the GPU and showed the banner, Render Again drew the
picture; two in a row held everything ("stopped twice", Resume). The
preview path was not driven in the app (the Catalog has to be opened by
hand): to check, run with `FAE_SIMULATE_DEVICE_LOSS=preview` and open the
Catalog -- the first preview drawn becomes a crossed tile, the rest
render, and Try Again draws it.
