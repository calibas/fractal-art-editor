# Resumable orbits: expensive escape-time formulas without a lost device

**Status 2026-12-10:** built and merged to main (`715c32a2`); not yet
tried in the editor's viewport (the app's 24 ms windows), which is what
is left before this doc is archived. The user's constraints: it must handle expensive escape-time
formulas, and it must add no overhead for everything else. What changed
from the plan while building: the windows are sized row by row (each
row's last measurement bounds the next; a row not measured is priced at
twice the costliest), not by the perturbed path's pacer and not by one
cost for the whole frame -- two sizings that failed are recorded in
`renderer/resume.rs`; a pixel finished in an earlier window returns at
once; the first band is capped at 64k pixels. Measured through the CLI:
the point-vortex scene at 1920 x 1080 in 46 s (longest window 188 ms),
the four-body at 320 x 240 in 44 s (377 ms), both of which lost the
device direct.

## 1. The failure

The other session's point-vortex and four-body formulas
(`output/fae_scripts_2026-12-10`, not in the repository) crash the
desktop app on any viewport render: Windows resets the driver when one
GPU submission runs past about two seconds, the device is lost, and the
app aborts (0xc0000409; the abort itself is
[BACKLOG.md](BACKLOG.md)'s device-loss item). The CLI has the same limit.

Measured on the GTX 1660 SUPER (GPU time, the shader compile excluded,
one renderer, `force_direct`):

| Formula (Taylor integrator) | 8x6 | 16x12 | 32x24 | 64x48 |
|---|---|---|---|---|
| Point vortices (Max Iterations 8,000) | 209 ms | 183 ms | 212 ms | 281 ms |
| Four body (Max Iterations 20,000) | 279 ms | 1,160 ms | device lost | -- |

At 8x6 (48 pixels) the GPU is nearly idle: the time is the slowest
pixel's orbit, run start to finish in one thread. A thread group waits
for its slowest member, so a few slow pixels together pass the limit.

## 2. Why the direct path cannot bound it today

The direct path (and the field path) has no per-pixel resume state: each
pixel runs its whole orbit in one dispatch. Its only bound is a row band
sized by pixel-iterations (`DIRECT_DISPATCH_BUDGET`, 2.5e11, shrink-only
by `DIRECT_BUDGET_SHIFT`), which assumes an iteration costs what a
built-in's does. These formulas' iterations cost hundreds of times that
(an order-8 Taylor series over six vortex pairs, in run-time-indexed
arrays), so a 1080p viewport at 8,000 iterations (1.6e10) is one band,
one dispatch. And no band can be thinner than the slowest pixel: one row
of the four-body view is already near the limit.

The perturbed path already does what is needed: per-pixel resume state
(`iter_state`), iteration windows (`iter_start`, `iter_end`) paced by
measured GPU time (`next_chunk`, `CostRegime`), the image refreshed every
chunk. A custom formula's state is the missing piece: it is whatever the
program's `start` returns, not a fixed struct.

## 3. The design

### 3.1 Who takes it: an estimate, then a breaker

Built-in formulas, and custom formulas whose orbits are cheap, keep the
direct path unchanged: same shader (the shader dumps prove it), same
dispatch. Only a formula estimated expensive takes the resumable path.

- **A per-step cost estimate** (`lang`, new): a weight for one pass of a
  program's loop, from its IR -- operations counted (a call or a complex
  multiply-divide heavier than an add), a loop with a constant trip count
  multiplied by it, one bounded by a parameter multiplied by the
  parameter's maximum, an unbounded one taken as heavy. Calibrated so the
  Mandelbrot's step is about 1. Computed once a compiled formula.
- **Routing:** a pixel's estimated cost is `weight x max_iter` (times the
  relief's extra orbits). Past a threshold -- chosen so one pixel stays
  far inside the driver's window on a slow GPU -- the render is resumable.
  Below it, the direct path, its band budget divided by the weight (a
  weight of 1, every built-in, is today's band exactly).
- **The breaker:** a direct band measured slow (`DIRECT_BAND_SLOW_MS`)
  on a custom formula marks that formula resumable for the session, as
  the band breaker halves the budget today. Shrink-only, like it.

### 3.2 The resume state

Per pixel, in one storage buffer (stride from the formula):

- the program's state, packed into 32-bit words: a float its bits, a
  complex two, an int, u32 or bool one, an array its elements. WGSL
  forbids `bool` in storage, so the program's own `FormulaState` cannot
  be stored as it is: the formula's WGSL gains `formula_pack` and
  `formula_unpack` (`lang::wgsl`, beside `formula_aux`), emitted only for
  a resumable compile;
- the colouring's accumulator (`vec4`, and an extended colouring's
  `ufc_ext`), the derivative `dz`, the pass count, the `aux` words, and
  the flags (done, escaped, converged), with the period check's
  checkpoint where the colouring asks for one.

Interior detection was left out at first (its snapshot is the whole state
again, and it is an optimisation); the period check stays. Since
2026-12-31 its snapshot is kept too, only the words it compares: without
it a formula whose orbits settle ran every one to the limit past the
threshold (3.6 s of GPU time for 0.04, a 300 x 300 Mandelbrot of 100
steps a pass at 200,000 passes).

### 3.3 The template

A template of its own, `RESUME_TEMPLATE`, for program formulas only, so
the direct template stays byte for byte. Each dispatch covers the frame
(or a band of it, below) for passes `iter_start..iter_end`: a pixel with
`iter_start == 0` starts its orbit (`formula_init`, the colouring's
start), any other loads its state; a pixel already done returns at once.
It runs until the window ends or its orbit ends, then stores the state,
and once done writes its colour, height and terminal record as the
direct template does. A pixel not done yet shows nothing (coverage 0)
until it is.

### 3.4 The dispatch

As the perturbed path: a chunk key restarts the window on any change of
what is iterated, and the next window is sized from measured GPU time
against the frame budget (the interactive target, or the CLI's 200 ms);
the first window is one pass. **Not the perturbed path's pacer itself**
(found reading it): its smallest chunk is 16 iterations and its seed is
calibrated for cheap ones, and 16 passes of the four-body step over a
1080p frame could pass the limit alone. The resumable path keeps its own:
one pass first, then sized from the completion time of the last window
(measured from when it was recorded, so it errs long), at most doubling
a window, one window in flight at a time. One pass of the whole frame is the
smallest unit, so if one pass over the frame measures past the budget
(an absurd step at an 8K export) the frame is also split into row bands.
The image is resolved after every window, so the picture fills in as it
goes. Device-loss attribution as for the perturbed path.

### 3.5 What it does not do

- Offset relief and Embossed relief run extra orbits beside each pixel:
  not resumable; the resumable path draws without them (the analytic
  slope still works).
- Perturbation is unchanged: a resumable formula renders direct, as a
  formula with `aux` words or a tangent does.
- Fields (mode B) and mode D are unchanged. A field with expensive terms
  has the same failure; the same state scheme would serve it later.

## 4. Order of work

1. **The estimate** (`lang`), with tests: the Mandelbrot about 1, the
   point-vortex step in the hundreds, loops counted by their bounds.
2. **Pack and unpack** in the formula's WGSL, and the state's size, with
   a GPU test: a state saved and loaded round-trips every type exactly.
3. **`RESUME_TEMPLATE`** in the assembler; the WGSL validity tests; the
   shader dumps unchanged.
4. **The renderer:** routing, the state buffer, the chunk loop and
   pacing, records, resolve, settle.
5. **The band budget divided by the weight**, and the breaker.
6. **Tests:**
   - a formula rendered resumable equals its direct render bit for bit
     at a small size (the arithmetic is the same, the state exact);
   - an expensive formula at a viewport size takes more than one window,
     and no window's GPU time passes the budget's bound -- measured at a
     size that is safe either way, never by risking a lost device;
   - built-in and cheap custom formulas route direct (and the shader
     dumps show their shaders unchanged);
   - the recolour cache over a resumable render.
7. **Docs:** ESCAPE.md (the paths), RENDERER.md if the governor changes.

## 5. Not verified

- The estimate's calibration across formulas: it decides routing, so its
  errors are either needless resumable renders (a little overhead) or a
  missed expensive one (the breaker's job, and the threshold's margin).
- That one pass over a 1080p frame of the four-body step stays well
  inside the window on this GPU (estimated tens of milliseconds; to be
  measured at small sizes and scaled).
