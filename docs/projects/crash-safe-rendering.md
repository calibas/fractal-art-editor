# Crash-safe rendering: survive a lost device, and do not walk back into it

**Status 2026-12-11:** planned for 0.7.0 ([v0.7.0-release.md](v0.7.0-release.md)).
Three decisions are the user's (section 5). Branch, when built:
`crash-safe-rendering`.

## 1. The problem

A heavy script can make the GPU driver reset (a submission past Windows'
~2 s watchdog). Since 2026-12-10 the app survives the losses whose
device-lost callback fires before a poll meets them
([BACKLOG.md](BACKLOG.md), the device-loss item), and resumable orbits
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

## 5. Decisions for the user

1. Previews of scripts the user loaded: **(a) auto, quarantined**
   (recommended) or (b) only on a click.
2. After a recovered loss, the viewport **stops and asks** (recommended),
   or redraws once more and stops on a second loss.
3. The loss budget: two losses in **two minutes** stop automatic rendering
   (recommended), or another count or span.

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
