# Solid and lit 3D flames: what is wrong, and the options

**Status:** built on branch `flame-solids`, 2026-12-24, on the
recommended choices; waiting for review. *What was built* is next; the
research it came from follows as it was written.
Reported on `output/3dcup-new-solid.fae`: lighting a 3D flame gives holes,
bands, poor shadows, a middle that darkens with more iterations, and a
Metallic slider that jumps. How it works now:
[RENDERER.md](../main/RENDERER.md), *Solid rendering*; how it came to be:
[solid-rendering.md](../archive/projects/solid-rendering.md).

## What was built

The surface is found by mass (option A), in the view, the shadow maps and
the exports. How it works: [RENDERER.md](../main/RENDERER.md), *Solid
rendering*.

| # | Finding | Now |
|---|---|---|
| 1, 2 | never settles, shadows too | The reported cup is the same picture at 30M, 300M and 3G. A ball in dust (a test) moves an 8-pixel block by 3 levels of 255 at most from 20M to 400M |
| 3 | the material's viewer | Metallic 0 to 0.001 no longer jumps; roughness widens the highlight |
| 4 | elevation upside down | Right way up. Files of version 8 and before are converted, so their lights stay where they were (config version 9) |
| 5 | brightness is density | A slider, **Even Brightness**: 0 (default) as before, 1 the palette's colour, lit |
| 6 | rings and blotches | Two causes. Normals are a plane fitted to the depths, over a window their noise sets; dust is lit evenly. And the occlusion compared raw depths, so slopes occluded themselves and its 8 taps drew lines; it measures from the tangent plane now, with 24 |

Found in the review: a ball had a dark rim, 6 to 10 pixels wide at any
size. The shell behind a pixel's surface was measured from the pixel's
nearest part, so where the surface slopes steeply a pixel hid the rest of
its own. It is measured from the surface at the sample's own place in the
pixel now (`surface_tilt`), and a 960x540 render agrees with a 3840x2160
one scaled down. It costs 4 to 11% of a solid's dispatch, on top of the
table below.

And an outline, in three parts, gone under light:
- A surface turned away has more samples to a pixel, and so a light rim.
  The shade pass evens that out; a surface at 45 degrees stays as bright as
  it was, one facing the view is up to 1.4 times brighter, one edge-on dimmer.
- A pixel the front only partly covers hid all that is behind and was left
  dark. The shade pass mixes in what its neighbour shows behind the edge, by
  the share of samples (`edge_of`), so edges are smooth without antialiasing
  too, except against an empty background. For the shares to compare, the
  edge pixel's shell follows the slope its own side of the edge has
  (`surface_slope`): without, a ball's edge was nearly all floor, a hard step.
- `a_ball_has_no_outline` holds both. The price: some more bright points in
  the cup's dust (about 160 pixels at 300M).

Found on the way: the live view took hundreds of frames to reach its
brightness after a load or a drag (it read the share of samples a solid
keeps too seldom, and eased in from 1). It keeps up now.

**What it costs**, on a GTX 1660 SUPER:

| 1024x1024, a dispatch | before | now | now, in a long render |
|---|---|---|---|
| the cup, no shadow | 69 ms | 117 | |
| the cup, shadows | 89 | 172 | 105 |
| a ball, no shadow | 172 | 273 | |
| a ball, shadow | 221 | 425 | 204 |

The long render's figures are lower because, with evidence to spare, only
one iteration in 2 to 8 is counted (measured with shadows only). A flame that is neither solid nor lit
costs what it did. Memory: 40 bytes a pixel, and 40 MiB a light that casts
a shadow; where a buffer cannot be that large the view keeps the old rule,
and says so in the log.

### Thin sheets (branch `solid-occlusion`, 2026-12-28)

Reported on `output/jwf-rando-solid1.fae`: a curved sheet in front stayed
transparent up to about 5 billion iterations. The amount that makes a surface
is there 0.19 of a sample a pixel at 100M (1920x1080), so whether a pixel had
one was luck. Blocks of 16, 8 and 4 pixels now find surfaces besides, and tell
their pixels ([RENDERER.md](../main/RENDERER.md), *Tiles*). The sheet is opaque
at 100M, grainy; at 400M it is cleaner than the old picture at 6.4B.

What was learnt on the way:
- **A pixel's old depth may be a tile's.** `find` held a pixel at its old depth
  while it was due under 3 samples, "the nearest sample stands"; with tiles
  that depth was often their guess. It caused most of the holes in dense
  flames. The rule holds only where there are no tiles.
- **A tile knows the highest part of a dense, stepped shape, no more.** Its
  depth profile does not tell that from a thin sheet (tried); how its samples
  are spread over the pixels does, and so does a dense surface of the pixel's
  own close behind.
- **Pixels must listen from the first epoch.** To wait for the ninth gives
  dense flames their old quality at 12M, and the reported sheet its old glass
  at 100M (tried, measured, not kept).

| | before | now |
|---|---|---|
| the reported file, 1.6B, 1920x1080 | 3.05 s | 3.7 s |
| the cup, 400M | 1.3 s | 2.1 s |
| the cup, 6B | 16.6 s | 20.7 s |
| holes in a dense flame (`solid-hard`, 800x600) at 12M / 25M / 100M | 0.3 / 0.1 / 0.0% | 4.0 / 0.8 / 0.1% |

Memory: 20.5 bytes more a pixel. Left:
- A dense flame is grainier than it was below about 25 samples a pixel, so in
  thumbnails and for the first moments of the live view.
- Ragged specks at some edges of thin sheets at 400M, and shallow bumps.
- Why the cup costs 60% more is not known (contention on the tiles' counts
  is the first guess).
- The shadow maps' texels are found as before, by their own samples alone.

**Limits**
- A drag's frames have too few samples to find a surface by mass, and use
  the nearest sample, as before; the surface takes over when it ends, in
  about 16 frames.
- At low iterations a few dark dots remain on the cup (30M at 960x540).
  A 6400x3600 export at 13 samples a pixel dimples slightly.
- For about a second after a drag the brightness can still be up to 1.5
  times low, where the surface is moving.
- An edge against an empty background is stepped, as is every edge of an
  unlit solid. The PNG export's 2x Antialiasing smooths them, and so does
  the live view's, once it rests ([flame-3d-next.md](flame-3d-next.md)).
- Options B (absorption) and E (short rounds) were not taken further: B's
  bands need far more memory than A, and A settled.
- That JWildfire's light altitude has our new sense is not verified.

Even Brightness stays at 0 by default (D4, decided 2026-12-27).

**For the review:** the look. The six `solid-*` visual baselines were
re-made on 2026-12-27.

Before the next release: the API reads config version 9
(`scripts/release.py sync-api`).

## What was measured

Renders by the CLI at 960x540, one setting changed at a time, on the
reported file and on a plain sphere and floor (`solid_sphere`, `square`),
where the right answer is known.

| # | Finding | Evidence | State |
|---|---|---|---|
| 1 | **A solid flame never settles.** The surface is the nearest sample ever seen (`atomicMax`). A flame has rare stray samples nearly everywhere, so each pixel is in time claimed by one, which hides all behind it. | Lighting off, the picture is the same at 30M, 300M and 3G iterations. Solid alone goes from a cup with a dark middle to almost black. | Certain: a CPU copy of the rule does the same |
| 2 | **Shadows use the same rule** toward each light (`shadow_map_splat`), so strays shadow everything in time. | By the code; not isolated in a render | Very likely |
| 3 | **The material's viewer is in the wrong place.** `shade.wgsl` takes the eye at the camera's origin; a flame's projection puts it `1 / perspective` behind. Points on the near side are seen from behind, which reads as full glancing reflection. | Metallic 0 to 0.001 moves a sphere by 70/255. With the eye right: 1.3/255, and roughness shapes a highlight. Specular and gloss read the same vector. | Certain; one line |
| 4 | **Light elevation is upside down.** Elevation 60 lights a sphere from below. | Rendered. The escape solids' lights build theirs from the view's up | Certain |
| 5 | **Brightness is still density.** A solid's brightness follows how many samples its surface got, so slope, Surface Thickness and the lights all change it. | An unlit, one-colour floor is a gradient; the sphere darkens as the thickness falls | Certain; whether it is wrong is a choice |
| 6 | **Rings in the shading** of smooth surfaces: the normals come from the noisy nearest depth, inside a shell of fixed thickness. | Bullseyes on the plain sphere | Seen, cause not isolated |

**What works:** on real surfaces -- the sphere on its floor -- occlusion,
shading and shadows are right and stay the same from 30M to 3G. The
pipeline is sound; its idea of a surface does not suit a flame.

## The options for 1 and 2

Tried in a CPU prototype of the reported flame (640x360 to 960x540, up to
600M samples), not on a GPU.

**A. Surface by mass.** One depth a pixel, as now, but the depth where a
set share of the flame's mass is in front, not the first sample. Strays
weigh too little to count. Where a pixel never reaches it there is no
surface, and the samples show as the flame does. The same in the shadow
maps.
- The cup is solid, lit, without holes; its surface covers 31.6% of the
  picture at 30M and 31.2% at 300M.
- The normals, shadows, depth of field and material passes stay.
- Open: blotches where a pixel is near the threshold, now surface, now
  not (a soft edge is the likely answer, not tried); how a GPU finds that
  depth while the picture builds up.

**B. Absorption.** Each sample dimmed by the mass in front of it, toward
the eye and each light: one dial from glass to solid.
- With 256 depth slices a pixel it looks best: soft shadows, no threshold,
  30M and 600M alike but for noise.
- Too heavy so: 256 words a pixel is 2.1 GB at 1080p. 64 slices still
  bands (530 MB); 16 is blocky (133 MB). Four moments a pixel (about
  40 MB) and adaptive slices came out dark, the surface hiding itself:
  my versions lacked the slack the slices had, so they are not ruled out.

**C. A density volume.** Built in 2026 and removed: a grid that fits in
memory cannot hold a flame's filaments. Not proposed again.

**D. Keep nearest, reject strays** (a sample must have neighbours). Less
work, but strays gather neighbours as samples grow: it delays 1 rather
than ending it. By reasoning, not tried.

**E. Many short rounds.** Nearest-sample rounds of a fixed length, their
pictures averaged, as stochastic transparency does (Enderton et al. 2010).
It settles, and needs little new code; how solid it looks would depend on
the round's length. Not tried; a cheap baseline for step 2.

**What others do** (searched 2026-12-24):
- **JWildfire keeps the nearest sample too**, with no rejection of strays,
  and its shadow maps are a maximum with a constant bias
  ([source](https://github.com/thargor6/JWildfire/blob/master/src/org/jwildfire/create/tina/base/raster/RasterFloatIntForSolidRendering.java)).
  So here it is no standard to match: by that code it has fault 1 as well.
- Point-cloud renderers average the samples within 1% of the nearest
  ([Schuetz et al. 2021](https://arxiv.org/pdf/2104.07526)): our shell, and
  still hung on the nearest.
- For B: the moment method's authors report leaks with four moments and
  advise six for shadows
  ([2018](https://cg.ivd.kit.edu/publications/2018/mboit/Muenstermann2018-MBOIT.pdf));
  a [wavelet form](https://arxiv.org/pdf/2201.00094) of about 16 numbers a
  pixel looks the better fit for our integer sums (our inference).
- A one-value running quantile
  ([frugal streaming](https://arxiv.org/pdf/1407.1121)) keeps jittering at
  a fixed step and is poorly defined between two sheets, so a few slices,
  then finer ones around the crossing, is the safer first try for A.
- Nothing found applies any of this to flames.

**Recommended: A, with B's per-sample light for the dust later** if A's
edges need it.

## Proposed steps

Each ends with pictures to look at, and stops there if they are not good.

1. **The certain bugs**: 3 and 4, and the jump a barely glossy coat still
   makes at glancing angles (its reflection there does not fade with the
   gloss; the escape solids share that code).
2. **Find the depth by mass on the GPU.** First a few depth slices a pixel,
   narrowed around the crossing over the first batches; then, if that is
   too heavy, a running estimate a pixel. E as the baseline. *Gate:* the cup the same at 30M, 300M and 3G; the
   sphere and floor as now; its cost in speed and memory known; within the
   browsers' storage-buffer limit.
3. **The same depth for the shadow maps**, and the tiled and CPU exports,
   which have their own copies of the rule.
4. **The edge between surface and dust**: soft, and dust lit without a
   normal.
5. **Quality**: the rings (6), then brightness (5).

## Decisions

- **D1.** A as the direction, or B first for its look at a much higher cost?
- **D2.** Elevation: fixing it moves the lights of every saved lit 3D
  flame. Convert old files so they look the same (recommended), or let
  them change? Files saved before could hold a negative elevation chosen
  to work around the bug.
- **D3.** Old solid files will look different after step 2: replace the old
  rule (recommended; it has no settled picture to keep), or keep it as a
  choice?
- **D4.** Should a solid's brightness stay its density (5), or be the
  palette's colour, lit, as the escape solids are? Can wait for step 5.

## Files

`output/solid-study/` (not in git): the test configs, `proto.py`,
`proto2.py` and `proto3.py`, and the sheets (`compare.png` first).
