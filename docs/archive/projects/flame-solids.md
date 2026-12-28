# Solid and lit 3D flames: what is wrong, and the options

> **Archived 2026-12-28** -- finished: merged (PR #204; *Thin sheets* in PR #205). Reference: [RENDERER.md](../../main/RENDERER.md), *Solid rendering*. What is left is in [BACKLOG.md](../../projects/BACKLOG.md).

**Status:** built 2026-12-24 on the recommended choices, reviewed and
merged 2026-12-27. *What was built* is next; the
research it came from follows as it was written.
Reported on `output/3dcup-new-solid.fae`: lighting a 3D flame gives holes,
bands, poor shadows, a middle that darkens with more iterations, and a
Metallic slider that jumps. How it works now:
[RENDERER.md](../../main/RENDERER.md), *Solid rendering*; how it came to be:
[solid-rendering.md](solid-rendering.md).

## What was built

The surface is found by mass (option A), in the view, the shadow maps and
the exports. How it works: [RENDERER.md](../../main/RENDERER.md), *Solid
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
one was luck; and one whose first samples were of what is behind crept
towards the front, four ranges an epoch.

**First answer, withdrawn: tiles.** Blocks of 16, 8 and 4 pixels found
surfaces and told their pixels. The sheet was opaque, and everything was
worse: dimpled at any length, black rectangles at the edges at a low Surface
Density, artifacts where a surface curves. Two causes: a block's depth is one
value for many pixels, and it gave way to the pixels' own by the amount due,
which at a density of 0.0001 never comes. It was judged by opacity and holes,
and never by smoothness; the measures below are the ones to use.

**What it does now** ([RENDERER.md](../../main/RENDERER.md), *A sheet too thin
for a pixel to see*): each pixel keeps the exact depth of its nearest sample,
and one due under one of the amount asks the pixels within 4 of it whether
theirs lie on a plane. Everything else is the pixel's own counts, as before;
from one of the amount on they always say where the surface is, and a sheet
flat to a twentieth of a pixel gives only its exact depth, which the counts
would pit.

Dimples are the light's changes over 2 to 6 pixels, in percent; see-through is
how far the colour is from the settled picture's, of 255. The file above,
1920x1080, its front sheet / the one behind:

| | before | tiles | now |
|---|---|---|---|
| see-through, 400M | 11 / 18 | 1 / 1 | 5.5 / 3.9 |
| dimples, 1.6B | 7.5 / 8.4 | 6.7 / 2.5 | 2.9 / 1.2 |
| dimples, 20B | 1.8 / 1.1 | 5.6 / 7.9 | 1.2 / 0.7 |
| dimples at density 0.0001 and thickness 0.001, 1.6B | 8.7 / 7.4 | 4.1 / 1.3 | 2.8 / 1.2 |
| holes in a dense flame (`solid-hard`, 800x600) at 12M / 25M | 0.3 / 0.1% | 4.0 / 0.8% | 0.3 / 0.1% |
| time, 1.6B | 5.3 s | 3.6 s | 3.5 s |
| time, the cup, 400M | 1.3 s | 2.1 s | 1.8 s |

Memory: 12 bytes more a pixel. What was learnt:
- **The nearest sample is a sheet's only while samples are few.** From about
  one of the amount on it is dust's; the pixel must then judge alone.
- **A guess is for a pixel that is surrounded.** Past a sheet's edge the
  samples are all to one side.
- **Dimples come from depth read out of slices.** A sheet's samples lie on it
  exactly; the plane through them has no noise.
- **A low Surface Density never leaves the neighbours.** At 0.0001 a pixel is
  still due under one of the amount at 40 billion (2x antialiasing), so what
  the rule gets wrong stays wrong at any length. The user's comparison at
  those settings found three things that shorter renders had not: a broken
  line where a sheet turns edge-on (no plane is it there: none steeper than
  2 pixels a pixel is guessed or drawn now); clumps of dust taken for sheets
  (a sheet's samples lie on it to a quarter of Surface Thickness and an
  eighth of a pixel, dust's do not); and pixels that had never asked read as
  if they had, moving to their nearest sample every epoch. A fourth, at the
  default settings: small round pits on a smooth sheet, from pixels that had
  gone back to judging alone. The first cure let the plane decide there too,
  and long renders then ignored Surface Density: a wall thinner than it was
  solid at 40 billion.
- **Judge against a converged picture**, not the build before: 960x540 at 2.5
  billion has the samples a pixel of 1080p at 10 billion, and 40 billion of
  the old build is the reference. The error, of 255, before / now: the file
  above 3.5 / 2.2, the cup lit 15.5 / 15.8, path traced 19.7 / 19.9.

Left:
- At 100M the sheet is opaque and grainy: 4 pixels in 5 have no sample of it.
- A very bright line behind a sheet leaves a faint trace of its colour on it:
  5 of 255 at 1.6B in the file above, 1 at 6.4B.
- At the lowest Surface Density the cup's inner wall has slightly more dark
  specks near the spire: 0.52% of it at 1080p, 2x antialiasing and 40 billion,
  0.41% before.
- At a very low Surface Density a flame's own dust is a surface, as it was;
  it now shows at fewer iterations (the cup at 0.0001).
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
