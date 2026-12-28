# 3D flames: previews, gaps and path tracing

> **Archived 2026-12-28** -- finished: 1 and 2 merged (PR #204), 3 became [flame-path-tracing.md](flame-path-tracing.md) (PR #205). Reference: [RENDERER.md](../../main/RENDERER.md).

Proposed 2026-12-27, after [flame-solids.md](flame-solids.md) (the surface
by mass, on the branch `flame-solids`). Decided the same day, all as
recommended (*Decisions*). Built so far: 1, previews, and 2, gaps, the same
day, and merged (PR #204). 3, path tracing, goes on in
[flame-path-tracing.md](flame-path-tracing.md). The aim, in the user's words: "give the 3D flames first-class treatment".

## 1. High-quality previews in the live view

Render the viewport at twice its size a side and scale it down: the 2x
Antialiasing of the PNG export, live.

What is there already: the Render Scale (100, 75, 50%), and every setting
measured in pixels follows it (`set_pixel_scale`).

Measured (GTX 1660 SUPER, the same samples a dispatch):

| | 1024x1024 | 2048x2048 |
|---|---|---|
| the cup, not solid | 45 ms | 73 |
| the cup, lit, shadows | 190 | 239 |
| a ball, lit, a shadow | 448 | 488 |
| the shade pass (960x540, then 1920x1080): cup, ball | 8, 3 | 29, 14 |

So a frame costs 1.1 to 1.6 times as much, not 4. What does cost 4 times as
much is a picture as bright and as settled in every small pixel: the tone
map is a logarithm, and dims thin parts where samples are few. The export
renders 4 times the iterations for that reason. Memory is 4 times as much
too, about 150 bytes a rendered pixel for a lit solid by my count: some
1.2 GB for a 1920x1080 view.

**Built** (Rendering > **2x Antialiasing at Rest**, off by default; how it
works: [RENDERER.md](../../main/RENDERER.md), *2x antialiasing at rest*). Two
things differ from the list below, which is the plan as it was:
- A setting of its own, not a 200% render scale: it acts on flames alone,
  and the Render Scale stays free to be 50% while editing.
- The finishing passes run 2.5 times a second at that size, not each frame:
  they took 50 ms a frame, and the governor left 6 million samples a second
  of 160. The cup at 300M (1.2G at 2x) finishes in 5 seconds in the app.

The work:
- 200% as a render scale, for flames (the escape engine has its own
  antialiasing), held to what the device can hold.
- A scale-down pass with the export's firefly clamp.
- The iteration limit times four, as the export has it.
- 1x while the picture is dragged or edited, 2x once it rests: a change of
  size starts the picture again, so only once it rests.
- Export Current Image, the pointer's pixel and the governor made to agree.

## 2. Filling small gaps

**Why Gap Fill does little today.** It fills a pixel only where no sample
fell at all. On the cup at its most (3) it changes 859 pixels at 30M
iterations and 4 at 300M. The gaps one sees do have samples: what is behind
shows through, or a stray.

**Proposed:** a pixel is a gap where the surface about it, on opposite sides
and at one depth, is nearer than its own. It then takes that surface's depth,
normal, colour and density, so that light and shadow see it closed.
- **The size in the world's units**, as Surface Thickness is: the same holes
  close at any zoom, size or antialiasing. Zoomed in far, a hole is wider
  than the search can reach (some 16 pixels) and opens again; that is a
  limit to state, not to hide.
- **Shadow maps closed alike**, or light leaks through a hole not seen.
- A real hole larger than the size stays; one smaller closes. That is the
  setting's meaning.

The old setting is in whole pixels. Files that use it keep it.

**Built** (Solid Rendering > **Close Gaps**, 0 by default; how it works:
[RENDERER.md](../../main/RENDERER.md), *Solid rendering*). Checked on a
Sierpinski carpet over a floor: at 0.1, all 64 holes of 0.074 close, none
of the 8 of 0.22 do, and the light through the small ones goes from its
shadow; a test holds that, for the renderer and the exporter. It costs 1 to
4 ms a frame at 960x540, and also works on an unlit solid.

**What the specks were.** The black pixels in the cup's haze were not gaps.
There the haze holds about as much as a surface needs, so chance makes one
pixel a surface and not the next; the one hides all behind it and stays
dark. The shade pass now takes a pixel far darker than its neighbours from
them, always, with no setting: lone dark pixels on the cup fall from 8024 to
3568 at 30M iterations and from 1340 to 1057 at 300M (those left are mostly
dark detail). An unlit solid has no shade pass, and keeps its specks.

Tried and dropped: a surface that fades while no sample is seen there. It
halved the strays at 30M, but let what is behind shine through thin real
surfaces.

## 3. Path tracing

**Yes, it is possible.** The path tracer (`src/escape/path_core.rs`: soft
light, bounces, metals, skies, denoiser) asks a geometry only what a ray
hits next and whether light gets through. Terrains and escape-time solids
answer today. A flame has no formula for that, but it can be collected: the
samples dropped in a grid of cells in the world.

**The difficulty is detail.** A grid as fine as the picture does not fit: 1024
cells a side is 4 GB at one number a cell.

**Proposed, both together:**
- What the eye sees first comes from the solid render: its surface, normal
  and colour at every pixel, as sharp as now.
- What light does after that (shadows, sky, bounces) is traced through the
  grid, where coarse cells hardly show, since that light is soft. 384 cells
  a side for density (226 MB) and 192 for colour (113 MB) is a first guess.
- A sharp light's shadow keeps the shadow map.

Known risks:
- Light leaking through walls thinner than a cell, and cells shadowing the
  surface they hold.
- Mirrors: a polished metal shows the grid's cells in its reflection.
  Rough ones hide them.
- No depth of field from the lens at first; the present one stays.
- Dust is not a surface. A ray is stopped in a cell by chance, by how dense
  it is, which is right for haze but noisier.
- A large attractor spreads the grid thin. It is fitted to the view, and
  what lies outside casts nothing.

**First, a prototype to judge by:** the ball and the cup, sky light and one
bounce, against the lit render, at grids of 192, 256 and 384, with the time a
sample takes. No interface. If the leaks or cells show there, it stops there.

### What the prototype showed

Made 2026-12-27, on the branch `flame-path-proto` (not for merging; an
ignored test, `a_flame_path_traced`). 300M iterations, 960x540, 64 samples a
pixel, one bounce, no denoiser, GTX 1660 SUPER.

**The light looks right.** The ball gets a soft shadow where it nears the
floor, and the floor's light on its underside. The cup's bowls light each
other. No cells show on either in a full-size look at 384.

**Cells do show at 192, and a little at 256**, in one place: the narrow space
between the cup's red bowl and its column goes black, being only a few cells
wide. With sky light alone, its brightness (of 255) is 40 at 192, 46 at 256 and 50 at
384, where the bowl's open pink wall is 45 at all three. So 384 is the
smallest grid that passed, and a flame with narrower spaces will show the
same at 384.

**A ray must start 1.5 cells off the surface.** From 0.8, cells shadow the
surface they hold, in dark spots, at all three grids.

**The time a sample takes, in milliseconds:**

| Grid | Memory | Ball, sun and sky | Cup, sky alone | Cup, sun and sky |
|---|---|---|---|---|
| 192 | 40 MB | 12 | 22 | 26 |
| 256 | 96 MB | 20 | 33 | 38 |
| 384 | 324 MB | 80 | 54 | 300 |

So 64 samples of the cup at 384 take 19 seconds, and by the pixel count some
77 at 1920x1080. The jump at 384 with the sun repeats; its cause is not
known. Nothing skips empty cells yet: each ray walks them one by one.

**Not tried:** metals and mirrors, skies with a picture, a close zoom, a soft
sun, the denoiser, any other flame. The grid's box was set by hand (6 and 8
units a side); a quarter of the cup's samples fell outside it and cast
nothing. The sky also adds light the lit render does not have, so a picture
switched to path tracing gets brighter unless the two are matched.

**Recommended: go on, at 384, speed first.** Skipping empty cells comes
first, with the cup, sun and sky, as the measure. If it stays near 300 ms,
path tracing is for exports, not the live view. After that: the box fitted to
the view, the existing denoiser and materials, then the interface (the render
tiers terrains have: Lit, Path Traced, Auto).

## Order

1. Previews at 2x: the smallest, and it shows everything after it better.
2. Gaps: the path tracer needs closed surfaces as well.
3. The path tracing prototype, then a decision.

## Decisions

| # | Question | Decided |
|---|---|---|
| N1 | 2x previews: for solids only, or every flame? | Every flame: nothing in it is about solids |
| N2 | 2x at once, or once the picture rests? | Once it rests |
| N3 | Gap size in the world's units? | Yes, replacing the pixel setting in the panel |
| N4 | Path tracing: the prototype before any interface? | Yes |
| N5 | Path tracing: go on from the prototype? | Yes, speed first (2026-12-27) |
