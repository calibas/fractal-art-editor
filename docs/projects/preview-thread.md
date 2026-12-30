# Previews off the window's thread

**Status:** started 2026-12-29 on branch `preview-thread` (the user: "let's
do preview slicing"). It replaces the plan of 2026-11-04, which would have
drawn a preview a few milliseconds a frame on the window's own thread; that
plan is in git (`docs/experimental/preview-slicing.md`).

## The problem

On the desktop a preview is one blocking render in the window's frame. The
window stands still for all of it: 0.1 s for most, 3 s for the heaviest
simulations, 52 s for one formula, two minutes at most
(`renderer::PREVIEW_BUDGET`). The same is true of:

- the Catalog's and the Fractal Browser's previews;
- the Start panel's search for a random picture, up to eight looks a
  picture, and the Random Generator's batches;
- Julia From Here and Dive, which look for a place first;
- the Textures panel's previews, and a texture made for the viewport;
- the thumbnail Save Online uploads.

The web has no blocking wait, and since 2026-12-29 gives the page its turn
between pieces of GPU work (`gpu::settled`). It keeps that.

## The design: a thread, with a GPU device of its own

One background thread draws all of these on its own device
(`gpu::background`), and hands the picture back.

**Why not slices.** A slice ends at a GPU wait, and compiling a shader is
one call with no wait in it. The first preview of a formula or a heavy
variation would still stop the window for its compile. A thread takes the
compile off the window too, and nothing in the engines has to learn to
stop part way.

**Why a device of its own.** On the window's device, the thread's wait and
the window's submit take the same lock in wgpu, and a dispatch queued by the
thread delays the window's next frame past wgpu's one second, which it
reports as a lost device (seen with video exports, 2026-12-16;
`RenderJob::shares_gpu`). The PNG and terrain exports already run this way.
A preview that loses its device then need not take the window's with it.

**What it costs.** A second device's memory while previews are drawn; it is
dropped after half a minute without work.

## What has to change

1. **The registries are read as snapshots.** `global_registry()` and
   `global_effect_registry()` hand out read locks that callers hold for a
   whole function, and a second read inside one deadlocks as soon as another
   thread waits to write. With a drawing thread that is the normal case, not
   a rare one. A reader gets an `Arc` of the registry as it stood; a writer
   changes a copy if one is still being read.
2. **The worker**, `gpu::background`: jobs in a queue, what the user asked
   for (a search, an upload) before what a gallery fills in; the device made
   when first needed, made again after a loss, dropped when idle.
3. **State the engines keep process-wide** -- the escape engine's progress,
   its diagnostics, the calls in flight a lost device is blamed on, the "GPU
   lost" flag -- exists twice, the window's and the worker's
   (`background::Sided`), so a preview does not move the panel's readout and
   a loss is blamed on what was drawing on that device. The budgets the
   breakers learn stay shared: a lesson about the card is good for both.
4. **Short GPU work beside the window.** The window shares the card, and one
   dispatch cannot be interrupted. `RenderJob::shares_gpu` already does this
   for a flame; escape-time chunks and simulation batches follow it.
5. **A loss is counted once.** Drivers often take every device down
   together. Whoever notices first takes the previews in flight and counts
   the loss against them; the window, rebuilding, sees that a preview was to
   blame and does not hold the viewport.
6. **Closing the app** with a preview in flight is not the preview's fault:
   the note of what was drawing is cleared on the way out.
7. **The callers move over**, sharing one path with the web: start the next,
   take what landed.

## Decisions

1. **The budget a frame:** no longer a question; the window waits for
   nothing.
2. **Pause while the picture is dragged, edited or played:** decided by
   measuring (step 5 below).
3. **Keeping one renderer across previews:** no. It would save compiles, and
   they no longer hold anything up.
4. **Scope:** everything in the list above.

## Order of work

1. The registries as snapshots.
2. The worker, the sided state, the loss counting; tests.
3. Short GPU work in the escape and simulation loops.
4. The callers: the two galleries, the Start panel, textures, the thumbnail.
5. Measure in the app: frame times while the Catalog fills, still and while
   the picture is playing; a simulated loss
   (`FAE_SIMULATE_DEVICE_LOSS=preview`); closing the app mid-preview.
6. The web build, checked in Chrome; docs.
