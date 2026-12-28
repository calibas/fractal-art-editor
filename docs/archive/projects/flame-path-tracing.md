# Path tracing for 3D flames, and path tracing speed

> **Archived 2026-12-28** -- finished: merged (PR #205). Reference: [RENDERER.md](../../main/RENDERER.md) and [ESCAPE.md](../../main/ESCAPE.md). Adaptive sampling stays off by default for now (the user, 2026-12-28); that and the rest left are in [BACKLOG.md](../../projects/BACKLOG.md).

Started 2026-12-27, on the branch `flame-path-tracing`. The user, after the
prototype ([flame-3d-next.md](flame-3d-next.md), 3): "Let's continue with
path tracing, and we can go with your recommendations. I'd like to consider
ways of speeding up path tracing in all modes if possible."

## 1. Speed, measured

GTX 1660 SUPER. The code is on the branch `flame-path-proto`, not for merging.

### Flames: 17 to 35 times faster

Milliseconds a sample at 960x540, a grid of 384, sun, sky and one bounce:

| | Ball | Cup |
|---|---|---|
| The prototype: a buffer, cell by cell | 74-80 | 285-313 |
| The grid as a 3D texture, cell by cell | 57 | 221 |
| ... and each 8-cell block's densest cell | **2.2** | **17** |

- **Empty blocks are crossed in one step.** So are thin ones: a ray draws
  where it would next be stopped if the whole block were as dense as its
  densest cell, and is stopped there with the chance that its cell is as
  dense as that (delta tracking). Blocks thicker than an optical depth of
  0.5 a cell are walked cell by cell.
- **The light is the same**: the cup's mean is 0.33331 against 0.33333 at
  384, and 0.33714 against 0.33722 at 192.
- Making the texture from the counts takes 80 ms at 384.

By the pixel count, 1920x1080 is 9 to 70 ms a sample: fast enough for the
live view.

### Solids: the time is in the bounces

Milliseconds a sample at 480x270:

| | Menger Sponge | Mandelbulb |
|---|---|---|
| First surface, no shadows | 24 | 0.4 |
| ... with its lights' shadows | 37 | 0.9 |
| One bounce | 118 | 2.7 |
| Two (the default) | 184 | 3.9 |

**A grid of distances** (S5 of the older research, "measure first"), 256
cells a side, 12 to 152 ms to make. At 320x180, 64 samples, against a
reference of 512 (Menger) or 1024:

| | Menger | Mandelbulb | Mandelbox |
|---|---|---|---|
| As it is | 88 ms, error 3.0% | 2.2 ms, 8.8% | 0.6 ms, 0.9% |
| Every ray steps by the grid while far, exact when near | 66 ms, 6.5% | 3.8 ms, 42% | 0.5 ms, 11.5% |
| Bounces alone, stopped by the grid | 40 ms, 3.9%, 0.6% bright | 1.3 ms, 15%, 1.9% dark | 0.6 ms, 1.0% |

- **For exact rays: no.** The long steps a grid replaces are the cheap ones,
  and it moves the camera's hits, since these distance estimates are not
  strict bounds.
- **For bounces alone: about twice as fast**, a little wrong. At equal time
  it is slightly ahead of the exact tracer at 64 samples on the Menger, and
  behind once samples gather. Worth it for previews only, as an option.

### Terrains: not the slow ones

At 1920x1080 with their files' settings, 50 ms a sample (escape, the
seahorse) and 26 ms (simulation, the coral): 256 samples in 13 and 7
seconds.

### What is left for all modes

| | Expected | For |
|---|---|---|
| Fast bounces (above), an option for solids | about 2x, previews | solids |
| Adaptive sampling on by default (built, off) | 1.4x as shown, 1.95x by error, on average | every mode |
| A map solid's search started from its cell's pieces, not from the root | up to 2x by my estimate, exact; not measured | the Menger, flames as solids |
| A pass a bounce (wavefront), or the deeper fused rewrite | unknown; the first fused try was 2.6-3.5x slower | solids |

## 2. How a flame is path traced

The flame becomes the third geometry of `src/escape/path_core.rs`, beside
terrains and solids. So it gets what they have: every light with soft
shadows, gloss and metal, the skies, the studio, adaptive sampling and the
denoiser.

- **The first surface** is the solid render's: position, normal and colour
  at each pixel, gaps closed. No ray is cast for it.
- **Every other ray** goes through the grid, walked as above. What it meets
  has its cell's colour, and the way out of the mass about it as its normal.
- **A ray starts 1.5 cells off its surface.** Contact shadows finer than
  that are lost. The first surface's shadows keep the shadow maps where a
  light is sharp.
- **The grid is filled by the flame's own compute pass**, behind a shader
  flag: each plotted sample also adds to its cell, before the camera, so
  samples outside the picture count too. No second run of the flame.
- **The grid is in the world**: the part of a cube 1.1 times the view's
  long side, about the camera's target, that the flame's measured bounds
  reach. What is outside casts nothing.
- **384 cells a side** (counts 226 MB, colour 113, the texture 227), or
  256 (201 MB in all) where the device cannot hold that. The counts and
  colours go once the texture is made and the picture is finished.
- **Tracing begins once the picture is finished**, since a surface that
  still moves would restart it. Until then the lit picture shows.

## 3. Settings

- **Render tier** for a 3D flame with Solid Rendering on: Lit (the default,
  so no file changes), Path Traced, or Auto (lit while anything moves).
- The path tracer's settings block, the same as a solid's and a terrain's,
  without its lens: depth of field stays the present one.
- An export takes the sample count, as theirs do.

## 4. Order

1. The grid: the shader flag, the fill, the texture; a test that it holds
   the flame's samples where they are.
2. The flame as a geometry, in the renderer's own path (exports, command
   line, thumbnails); tests: a white ball under a white sky reads as the
   sky, the lit tier and the tracer agree on a sunlit ball, no light passes
   a closed wall.
3. The live view: tiers, progress, the governor.
4. The panel, animation and scripting paths, documentation.
5. Large exports that go through `HighResExporter`.
6. Then for all modes: Fast Bounces, and the map solids' search measured.

**Built so far** (2026-12-27): 1 to 5. Where they differ from the plan:

- **2x Antialiasing** (the export's, and the live view's at rest) traces a
  quarter of the samples in each of its pixels, so it costs no more.
- **The grid stops counting at two billion samples**, so no colour's sum
  outgrows its 32 bits in a long render.
- **A large export** (5) makes its grid from a small render of the flame
  first, then traces the picture in bands (`export/trace.rs`).
- **The gallery's sessions** trace too. They also never drew a flame's
  lighting edits until something else redrew the picture: fixed.
- **Exports smooth a solid's normals as the app does**, band by band, and
  mend a stray depth beside another stray: both left specks in the tracer,
  and the lit picture is better for them too.
- **A finished picture is lit once without the blend over the last frames**
  before it is traced: its opacity was still on its way there.
- **Under a sky a solid is as opaque as its surface**, whatever its share
  of the samples: by density alone, the sky showed through any but the
  densest. Only dust lets it through.
- The live view starts with one pause, up to about a second, while its
  shader compiles; then 64 samples at the viewport's size take about 2 s.
- Small previews of solids in the sessions counted the dispatches that look
  for the surface as samples, and could end with nothing drawn: fixed.
- Measured at 960x540, 64 samples and one export: the ball 3.9 s against 2.0
  lit, the cup 2.8 against 0.8.

**Step 6: a solid of many maps, 3.3 times faster, the same picture**
(2026-12-27). Not the plan's search from a cell's pieces, but a list of the
maps worth trying at each place (`escape::ifs_candidates`; ESCAPE.md, *The
flame becomes maps*): 1.3 to 1.9 of the Menger's 20, at every level, and
exact. Milliseconds a sample at 480x270:

| Menger Sponge | Before | Now |
|---|---|---|
| First surface, no shadows | 14 | 9 |
| ... with its lights' shadows | 28 | 14 |
| One bounce | 103 | 29 |
| Two (the default) | 178 | 50 |
| Two, at 1920x1080 | 3,200 | 970 |
| The lit tier, at 2560x1440 | 850 | 440 |

- Solids of fewer than six maps keep their old shader: for the tetrahedron's
  four, looking them up cost more than trying them.
- **Fast Bounces: not built.** A bounce of the Menger's costs a fifth of
  what it did, which was most of what the option was to win, and that at an
  error; for the Mandelbulb the option was behind the exact tracer at equal
  time.
- **Adaptive sampling on by default** is the one left, for every mode: 1.4x
  as shown, on average. The user's decision.

## 5. Risks

- **Browsers** allow few storage buffers a stage, and often 128 MB a
  binding. The grid is one binding; a browser may have to use 192 or 256.
- **Mirrors show cells.** Not yet looked at.
- **Narrow spaces** a few cells wide go dark (seen at 192 and 256).
