# Focused Rendering in a video: one plan for a run of frames

> **Archived 2026-12-16** -- finished: stages 1 to 3 and the device-loss fix merged with `deep-zoom-symmetry` (PR #197). Reference: [FOCUSED-RENDERING.md](../../main/FOCUSED-RENDERING.md). Stage 4 and the rest in [BACKLOG.md](../../projects/BACKLOG.md) (*Flame deep zoom*).

**Status 2026-12-16:** stages 1 to 3 built and on in the export
(section 9); stage 4 (rates through a run) not. On `deep-zoom-symmetry`.
Asked by the user: plan reuse for video exports, "something similar to
escape-zooms and the reference orbit".

## 1. Today

A video export renders its frames with one renderer
(`animation::export::export_animation`), and each frame goes through
`render_with`, whose `load_config` plans for exactly that frame's view,
inline (`FlameRenderer::update_cylinders`). Read from the code, not
measured:

- every frame pays a whole plan: 2 to 4 s for Julian Disc, 1 to 7 s for
  a sampled flame at depth, however little the view moved since the last
  frame;
- nothing of the app's plan reuse applies: no plan in reserve, no draw
  rates learned from the render, no plan on the way;
- motion blur's moments are not drawn under Focused Rendering (a plan
  is one view's), which this does not change.

A plan the forward search composes (an affine flame) takes under a
millisecond and is not what this is about.

## 2. What the escape engine does

Its reference orbit is kept in a one-slot cache (`escape::reference::
OrbitCache`): "during a continuous zoom the center is unchanged, so one
orbit serves every frame; deepening appends. A pan or precision change
replaces the slot." A request a little off the slot's is served by it,
relocated.

## 3. The same for a plan

A plan holds every word that reaches its disc, so **it is a complete
plan for any view inside that disc** -- what the app's plan in reserve
rests on. In a zoom or a pan the views of consecutive frames lie inside
one another or side by side.

**A run** is consecutive frames that one plan serves:

- the flame's dynamics are the same through it (the renderer's flame
  key: transforms, xaos, post-symmetry, the planner and completeness
  chosen) -- a frame whose flame moves is planned for itself, as today;
- the plan's disc holds every frame's view;
- and it is at most `K` times the radius of the smallest of them, so a
  frame wastes no more than a plan in reserve does in the app (`K` = 2,
  the app's margin).

**The schedule is made from the views alone, before anything is
drawn**: the frames in order, a run extended while the disc about its
views stays within `K` of its smallest. So the same video is planned the
same way on any machine (a plan's limit is already work, not time:
[plan-controls.md](plan-controls.md)). A zoom about a point is then one
plan an octave: 27 plans for a zoom of 1e8, where 2,000 frames made
2,000.

The disc a run is planned for is the disc about its views, not the first
frame's grown: a zoom in ends at the run's centre, a pan runs through
it.

## 4. What sharing a plan costs a frame, and what to do about it

A plan wider than the view lands fewer of its samples in the frame:
measured in the app on Julian Disc, 11 to 24% for a plan of the view and
3 to 6% for one of twice its radius. Two consequences in a video, where
each frame has a fixed count of iterations:

1. **Grain that pulses.** Through a run the landing share falls as the
   view shrinks inside the plan, then jumps back at the next plan. With
   the same iterations a frame the grain would breathe once a run. A
   frame's budget has to be **the samples that land in it**, not the
   samples drawn: the kernel already counts what lands
   (`FRAME_COVERAGE`), so a frame is drawn until that count reaches its
   target.
2. **More samples drawn.** Up to `K^2` of them at a run's end. Against
   that, the rates a plan learns from the render
   ([plan-reuse.md](plan-reuse.md), part D): which of its words land in
   the frame at all, the others drawn rarely. In a zoom in the views are
   nested, so a word that does not land in one frame does not land in
   the next, and what was learned carries through the run. (In a pan it
   does not, and the rates start again.)

## 5. Deepening

The escape cache appends to its orbit as a zoom deepens. The analogue: a
run's plan made from the last run's -- its words cover a disc that holds
the new one, so the planner would start from them and not from the root.
Whether that saves anything is to be measured first: the planners' time
is in their deep levels, and a forward search's shallow ones are cheap.
Not in the first stages.

## 6. Stages, each with its gate

1. **The schedule.** A pure function of the frames' views and flame
   keys; `K`; counted on a zoom, a pan and a zoom with the flame moving.
   Gate (CPU): every frame's view is inside its run's disc and within
   `K`; a frame whose flame differs starts a run; the same frames give
   the same schedule.
2. **The export draws a run with its plan.** The renderer takes a plan
   made for a disc it is told (`show_plan`, a test's today), the frame's
   view its own. Gate (GPU): a frame of a run drawn through the run's
   plan is the frame drawn through a plan of its own, by density; a
   short zoom exported both ways, plans made and time counted.
3. **A frame's budget is what lands.** Gate: through a run the landed
   count a frame is the target, and the grain (a block's variance over
   its mean) does not step at a run's first frame.
4. **Rates through a run** (nested views). Gate: the same frames, fewer
   samples drawn, the same density.
5. Deepening, if stage 2's counts say the plans are still most of an
   export's time.

## 7. For the user to decide

1. **`K`**: 2 (the app's), or wider for fewer plans and more waste.
2. **Stage 3 changes how long a frame takes**: one near a run's end
   draws up to four times the samples for the same picture. The
   alternative is the same iterations a frame and grain that breathes.
   Recommended: the landed count.
3. **How far to go on this branch**: stages 1 to 3 are what make a deep
   zoom video cheap and even; 4 is the speed back; 5 is a maybe.

## 8. Not in this

Motion blur under Focused Rendering. A flame that changes from frame to
frame. Composed plans. The high-resolution still's plan
(`compute_kernel::plan_view`), which is one view already.

## 9. As built

### Stage 1: the schedule (2026-12-16)

`scene::runs`: `schedule(frames, k)` over `Frame { key, view }` gives the
`Run { first, frames, disc }`s in order, every frame in exactly one. A
run is extended while the next frame has its key and the disc about the
run's views and the next stays within `k` of the smallest of them. A
frame without a key (no plan drawn) is a run of one. Nothing in it is
drawn or timed.

The disc about two views is the smallest that holds both, **and a few
ulps of the centres more**: found by the pan's test, where a disc that
held its views in exact arithmetic missed one by the rounding of a
coordinate. Deep that is no small part of a radius (1e-4 of it at 1e12).

Counted (CPU tests, `scene::runs::tests`):

| frames | `k` = 1.25 | 2 | 4 |
|---|---|---|---|
| a zoom about a point to 1e8, 2,000 frames (in or out) | 80 plans | 27 | 14 |
| a pan of ten view radii at 1e6, 1,000 frames | | 5 (200 frames each) | |
| a still, 50 frames | | 1 | |
| a flame that moves every frame, 50 frames | | 50 | |

Each test holds every schedule to: the runs are the frames in order;
a run's frames share a key, lie in its disc, and the disc is within `k`
of each. `k` under 1 or no number shares only frames of the very same
view; a view that is no view shares nothing.

### Stage 2, the renderer's half: a frame drawn through its run's plan (2026-12-16)

`FlameRenderer::set_plan_disc(Some(disc))`: the frames loaded after it
are a run's. `load_config` plans for the disc when the first of them
comes and every later one draws through that plan -- nothing is planned,
only the shift a replay's offsets are taken about is written for the
frame's view (`write_cylinder_shift`, what a pan under a wide plan does
in the app). `run_frame(config, w, h)` is a frame as the schedule reads
it; `plans_made()` counts the plans asked for.

- **A run is its key and its disc** (`run_key`: the frame's key, the
  pieces opened, the heaviest sample): another of either plans again.
- **A frame whose view the disc does not hold is planned for itself.**
- **A composed plan is not shared.** It is packed about one view's
  centre, so each frame makes its own, as before; the run's disc costs
  such a flame one plan more (under a millisecond).
- A plan that does not pay AT THE DISC is not drawn by its run's frames,
  where one for a frame's own view might have been: the same picture
  from the plain render. Only at zooms where a plan gains under four
  times.

**Gate** (`a_runs_frame_is_its_own_plans_frame`, GPU, by density in six
replicates against the frame through its own plan):

| the frame | plans | blocks judged | over 5 | the view's light, ratio |
|---|---|---|---|---|
| Julian Disc at 3,000, the last frame of a zoom in by two | 1 for both frames | 144 | 0 | 1.0005 |
| the same, a frame of a pan (the disc 0.9 of a radius off) | 1 | 144 | 0 | 0.9999 |
| a gasket at 3,000 (composed), the last of a zoom in by two | 3: the disc's and each frame's | 46 | 0 | 1.0000 |

A disc that does not hold the frame's view: the frame's own plan.

**What it saves** (`what_a_run_saves_a_zoom`): Julian Disc from 1,500 to
6,000 in 24 frames, loaded as an export loads them.

| | plans | to load and start every frame |
|---|---|---|
| a plan a frame | 24 | 34.7 s |
| a plan a run | 2 | 3.6 s |

**What it costs, measured in the same gate**: through the run's plan
0.060 of the samples drawn land in the last frame of the zoom (0.057 in
the pan's), through its own 0.237. A factor of four, as section 4 said.

**The export does not use it yet.** Wired in with the same iterations a
frame, a run's last frame would have a quarter of its first frame's
samples and the grain would breathe once a run: a worse video than
today's, faster. So the export's half waits for decision 2 of section 7
-- with stage 3 (a frame's budget counted in what lands), or with the
breathing accepted.

### Decided (2026-12-16)

The user took the recommendations: `K` = 2, as the app's plan margin
(the export reads the machine's "plan beyond the view" setting); a
frame's budget counted so it lands what its own plan would (stage 3);
and the export turned on, to try a video and see what the grain does.

### Stage 2, the export's half, and stage 3: a frame's budget (2026-12-16)

`AnimationExportConfig::plans` (`VideoPlans { shared, even, margin }`,
all on by default; the app fills it from the Rendering panel's Deep Zoom section:
"Video: share plans between frames", "Video: even grain through a shared
plan", and the plan margin). `export_animation` reads every frame's view
and plan key before it draws (`FrameSource::fresh`), makes the schedule,
and tells the renderer each run's disc; a run of one frame is planned as
before. `AnimationExportResult::plans_made` and the export's summary say
how many plans were made.

**Stage 3 is not a count of what lands; it is the areas.** A plan for a
disc lands its samples in a view inside it by their areas, near enough:
measured 3.95 at twice the radius. So a frame drawn through its run's
plan draws `(disc radius / view radius)^2` times its iterations
(`RenderJob::run_budget`, applied only where the renderer does draw
through a run's plan: `draws_run_plan`). That is decided before anything
is drawn, like the schedule: the same video on any machine, and no
readback in the frame's loop. Where the picture's light is far from even
across the disc it is approximate.

**Gates.**

- `a_shared_plans_frame_lands_what_its_own_would` (GPU): the last frame
  of a zoom in by two on Julian Disc through `render_with`, 40 million
  iterations.

  | | drawn | landed | of its own plan's |
  |---|---|---|---|
  | its own plan | 41.8 million | 9.84 million | 1.00 |
  | the run's plan, the same samples | 41.8 million | 2.47 million | 0.25 |
  | the run's plan, the frame's budget | 161.3 million | 9.50 million | 0.97 |

- `a_zoom_exports_with_a_plan_a_run` (GPU and ffmpeg): Julian Disc from
  1,500 to 6,000 in 24 frames of 512 by 288 at 8 million iterations,
  written to `output/video-plans-*.mp4`.

  | | plans | time |
  |---|---|---|
  | a plan a frame | 24 | about 30 s |
  | shared, the same samples a frame | 2 | 5.3 s |
  | shared, the frame's budget | 2 | 6.2 s |

**To look at**: `output/video-plans-shared-same-samples.mp4` is the
grain that breathes; `-shared-even.mp4` is the same frames with the
budget; `-a-plan-a-frame.mp4` is the export as it was.

**Not done.**

- Stage 4, rates through a run: a shared plan drawn with learned rates
  would land several times more (6.0 times for a wide plan in the app),
  and the budget would then have to be what lands, measured. Exports
  learn no rates today.
- Motion blur's moments under Focused Rendering (as before).
- The command line's `export-animation` shares plans with the defaults;
  it has no flags for them.
- Not seen in the app: the two menu rows were compiled, not looked at.

### The app's device lost during an export (found and fixed 2026-12-16)

Reported by the user: the crash recovery kept firing through a video
export with a plan, and the export seemed slower. `crash.log` held 185
"wgpu DEVICE LOST" lines from 15:54 on, one every 10 to 25 s, and none
before this build. They are the APP's device (only it has the lost
callback); the export, on its own device, carried on.

`render_with`'s flame loop submitted every dispatch of a frame and
waited once at the end. A frame drawn through its run's plan now draws
up to four times the samples, and no plan made on the CPU sits between
frames, so tens of seconds of GPU work went into the queue at once,
frame after frame. The app's device, drawing nothing but its UI (the
viewport frozen; after two losses everything held), was what the
driver's timeout took.

**The fix**: the loop keeps at most two submissions queued, waiting on
the one before last (`render::IN_FLIGHT`). Pictures are bit-identical (a
640 by 360 frame of the reported Grand Julian, `--deterministic`), and
the time is the same: a 2-billion-sample 1280 by 720 frame took 5.7 to
5.9 s bounded, 5.9 s unbounded.

**Inferred, not reproduced**: the losses were not made again here (a
driver timeout is not induced on purpose on this machine). That the
bound ends them is to be seen in the next export.

**The bound did not end it** (the user, the same evening: it "worked for
a while", then the app's device was lost again and the UI kept resetting
until the export ended; after it, recovery held). crash.log: from 18:07
a loss every 4 to 5 s, in bursts of about 40 s with quiet gaps as long.
What was found since, measured:

- **Not a driver timeout.** Windows logged no display-driver reset
  (event 4101) all day, through 400-odd losses. wgpu reports the loss as
  "Unexpected error variant": a Vulkan call on the app's device returned
  a result wgpu does not expect from it (a lost device, from a call whose
  error mapping has no case for one, reads so).
- **Not a long dispatch.** One dispatch of a 1080p Julian Disc frame
  through a run's plan takes about 100 ms even at zoom a million
  (`plan_gates::how_long_a_video_frames_dispatch_takes`; scaled up from
  small dispatches it reads 90 to 460 ms, which overstates it). A
  dispatch cap was tried and taken out again: nothing for it to cut.
- **Not memory.** A deep 1080p export peaks at 1.46 GB of the card's
  6 GB, the desktop included (`what_a_deep_video_export_does`, with
  `nvidia-smi` beside it).
- **Not reproduced without the app.** A second device in the same
  process, clearing a 1080p target every 16 ms and waiting on it, beside
  a 90-frame deep export with and without NVENC (the user's encoder): not
  lost, its slowest frame 0.28 s (`MEM_BYSTANDER=1`).

So it is something of the app's own device beside an export -- the
window's swapchain is what the headless test lacks. **To find it**,
crash.log now says, at each loss, how long the device had lived and the
export's frame and step (`gpu::activity::export_note`), and records the
rebuilds a surface error asks for, which went only to a console the
release build does not have. Open until the next export says more.

**Found and fixed (the same evening).** With the user's leave, the
export was run inside the app itself (a startup hook, kept out of the
code: `output/debug-export-hook.patch`): a Julian Disc zoom from 3,000
at 1080p, 150 frames -- 25 losses of the app's device, every one about a
second into a frame's drawing. Bisected, 70 s each:

| | losses |
|---|---|
| as it was (shared plans, NVENC) | 7 |
| CPU encoder | 7 |
| plans not shared (a plan a frame) | 0 |
| Focused Rendering off | 0 |
| dispatches a quarter as long, two queued | 7 |
| each dispatch waited on before the next | **0** |

**The cause** is in wgpu. The app's window asks for its next image
with a timeout of one second (`wgpu-core`'s `FRAME_TIMEOUT_MS`), and
`wgpu-hal`'s swapchain acquire maps a TIMEOUT from its fence wait through
`map_host_device_oom_and_lost_err`, which has no case for it: "Unexpected
error variant", and wgpu-core loses the device. The image is late only
while another device keeps the card busy with work queued behind work
for over a second -- what shared plans do, a frame of up to four times
the samples after another with no plan made on the CPU between them.

**The fix**: a video export started from the app waits on each
dispatch before it submits the next (`RenderJob::shares_gpu`,
`AnimationExportConfig::shares_gpu`), so the window's frame is never
behind a queue. In the app, the same export: 0 losses, 189 s (188 s
with the losses). It costs a render about 2.5% alone on the card (a
2-billion-sample frame, 5.0 s to 5.1 s), so the command line keeps two
queued.

Not reported to wgpu yet; any work that keeps the card busy past a
second beside a window can meet it (an escape export, a heavy flame).
