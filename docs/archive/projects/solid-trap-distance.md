# A solid's distance from its nearest pass to a trap

> **Archived 2026-12-16** -- finished: merged (PR #196). Its two open questions (section 7) and the flame walks' trap distance are in [BACKLOG.md](../../projects/BACKLOG.md).

**Status 2026-12-13:** built on branch `solid-trap-distance`, unmerged;
the user's five decisions (section 6) as made, and one addition the
measurement asked for, **Reach** (section 8). Not yet seen in the app.

## 1. Where it comes from

A shared Rhai solid, *Inversion Shell* (a Mandelbox-family solid that
inverts in a sphere, folds a box and adds c), draws its surface from the
closest its orbit comes to a sphere shell rather than from the last
iterate:

```
s.d = min(s.d, abs(length(s.z) - p.shell) / s.dr);   // in fn step
min(p.factor * s.d, p.max_step) - p.thickness         // fn distance
```

Its author noted that "the minimum distance encountered during
iterations is a useful estimator in itself, worth trying for formulas
where the final estimate gives noisy results", after Mikael Hvidtfeldt
Christensen's *Distance Estimated 3D Fractals* (blog.hvidtfeldts.net,
read 2026-12-13):

- **Part VIII (Epilogue), "Geometric Orbit Trapping"**: "During the orbit
  calculation the minimum distance to various geometric objects is stored
  (often the center, a sphere shell, or the x,y, and z-planes). But it is
  also possible to use orbit traps to define the geometry of the
  fractals." The estimate there, for a KIFS, is
  `d = min(d, trap(z) * pow(Scale, float(-n)))`, and "using a
  cylinder-function for trap(z)" gives "interesting geometric
  variations". It is a new geometry, not the same surface drawn cleaner.
- **Part V**: every estimate in the series is "only approximations --
  valid in the limit n -> infinity", so "you will often encounter noise
  and artifacts"; the cures named are a factor under 1 ("the Fudge Factor
  in Fragmentarium") and oversampling, and for points far away, "we can
  restrict the maximum DE step".

The shared script runs in the app today: the language already says it.
This plan makes it a switch on every solid that has an orbit, built-in or
the user's, with no script to write.

## 2. What it computes

At each iteration k, after the step: the trap's distance from the
iterate, divided by the running derivative, the least of them kept:

    nearest = min over k of  trap(z_k) / dr_k
    distance = nearest - Thickness;   step = min(Factor * distance, Max Step)

`trap(z)` is a shape's unsigned distance from the point, measured where
the colourings' trap is (`ifs_trap_point`: the iterate through the Orbit
transformations, when there are any), so the two agree:

| Trap | `trap(z)` | Its numbers |
|---|---|---|
| Point | `|z - centre|` | the centre (default the origin) |
| Sphere shell | `| |z| - R |` | R |
| Plane | `|z . axis - offset|` | the axis (x, y or z), the offset |
| Cylinder | `| |z - (z . axis) axis| - R |` | the axis, R |
| Box | `| sdBox(z - centre, half) |`: the box's signed distance (outside, the length of the overshoot past each face; inside, the nearest face), unsigned | the centre, the half-sizes |
| Torus | `| length(( |z_perp| - R, z . axis )) - r |`, `z_perp` the part across the axis | the axis, R (to the tube's centre), r (the tube's) |

The blog's list (centre, sphere shell, the three planes) and its cylinder
example, and a box and a torus (decision 2).

**It is not a bound.** Nothing makes `trap / dr` at most the way to the
surface it draws, so the march carries the shared script's two guards:
**Factor** (below 1 by default, measured: section 5, step 1) and **Max
Step** (a cap on any one step: far from the solid the derivative is small
and the reading large, the overstep the script's notes describe in Julia
mode). **Thickness** is taken off last, to thicken dust into surface, as
the script's.

## 3. Which solids

| Solid | Its derivative | Takes it |
|---|---|---|
| Mandelbox | `dr` | yes |
| Mandelbulb | `dr` | yes |
| Quaternion Julia | `dq` (the quaternion norm's) | yes |
| KIFS | `Scale^-k` (implicit) | yes: the blog's formula |
| A Rhai solid | its state's `dr` | yes, where it has one; refused (the control greyed, with the reason) where it has none |
| Flame, Flame 3D (the walks) | none: the distance comes from a walk over the inverse maps, not an orbit | no (greyed, with the reason) |

Every built-in solid's Rhai twin takes it as its built-in does, so the
twins stay pixel for pixel equal (`gpu_tests::Solid`).

## 4. How

- **Settings, the config's** (decision 1): one block on `EscapeConfig`,
  `solid_distance`, for whichever solid renders -- the mode (the solid's
  own, or its nearest pass to a trap), the trap and its numbers, Factor,
  Max Step, Thickness -- skip-if-default, so files without it stay as
  they are. Written through `ConfigPath`s (undo, animation tracks); in
  the per-picture uniform's free `fdata` slots, as `solid_detail` is
  (`fdata[45]`). Not in the solid's parameter block: every solid's own
  parameters start after the template's seven, and the built-in kernels
  read their slots by number.
- **The kernels**: each solid's loop gains, after its step, one line
  read from a shared helper (`ifs_trap_pass(z, dr)`), and its result one
  more (`ifs_trap_distance(res.distance, nearest)`). Spliced in only when
  the mode is on, as `march: "inside"` is (`assembler::MARCH_INSIDE`), so
  every solid's WGSL is byte for byte what it was with the mode off; a
  change of mode recompiles the solid, as a change of solid does. The
  Rhai solid template (`lang::wgsl::solid`) the same, on the state's
  `s_dr`.
- **The CPU twins** (`escape::ifs` tests' `Solid`) gain the same, so the
  GPU tests hold the new path pixel for pixel.
- **Everything that reads the distance follows**: the march, the hit
  refinement, the normal (finite differences of the distance: where the
  nearest iteration changes, a crease, which is the look), shadows,
  occlusion, the path tracer -- all through `ifs_distance_at`.
- **The panel**: a Distance section in the Escape panel's solid part,
  drawn by the one parameter renderer over the block's definitions;
  greyed for the walks and a Rhai solid without `dr`
  (`ui::visibility`, not a `matches!` in the panel).
- **The ball**: the march starts at the solid's ball. A bounded trap
  inside it keeps the shape inside it (an orbit that starts outside an
  escape-bounded solid's ball only grows, so it never comes back to the
  trap); a plane or a cylinder reaches past it, and the ball cuts the
  shape there (section 7).

## 5. Order of work

1. **Measure first**, before choosing defaults: on the Mandelbulb and
   the KIFS Menger (curved and flat, as lighting work is tested), each
   trap at a few sizes, how far `trap / dr` overshoots the way to the
   surface it draws (the true way found by a fine march, as
   `the_inverted_menger_example_never_oversteps` does). The Factor's
   default is the least that keeps the gate's samples from overstepping;
   Max Step's, the reading where the overshoot starts.
   **Measured 2026-12-13** (`measure_trap_distance_overstep`, ignored:
   it prints). Around points near each shape, the largest factor of the
   reading whose ball holds none of the shape, over 1,200 samples a
   solid and trap (traps sized to the ball: a shell at half of it, a
   cylinder of 0.3, a box of half-size 0.4, a torus 0.5 by 0.1, a point
   and a plane through the origin):
   - the KIFS (tetrahedron, Menger) and the Mandelbox (both scales): never
     under 0.5, mostly 0.7 to 1, every trap;
   - the quaternion Julia: the 5th percentile 0.35 to 0.7, the least 0.18
     (cylinder, box);
   - the Mandelbulb and its Julia: the 5th percentile 0.12 to 0.5, and a
     few points that no factor makes safe: not an overstep but a jump,
     where a neighbouring orbit runs an iteration more before it escapes
     and passes the trap (the bulb's own estimate is no bound either:
     1.7 times the distance beside a thin part);
   - readings past a whole ball (the bulb's Julia) the worst, a factor of
     0.12 at the 5th percentile: Max Step's case.
   So: **Factor 0.5** by default (the shared script's, safe for the KIFS
   and the box), **Max Step a quarter of the ball** (in the ball's units,
   so one default suits every solid), and the hint says to lower Factor to
   about 0.2 for the Mandelbulb. Seen again on the GPU at step 3.
2. The config block, its paths, the uniform slots.
3. The shared helper; the Mandelbox and Mandelbulb kernels; their CPU
   twins; the GPU test for the two.
4. The quaternion Julia and the KIFS; the Rhai template; the twins' test.
5. The panel section and its visibility; the walks and `dr`-less Rhai
   solids greyed.
6. Docs: ESCAPE.md (mode D), UI.md, CONFIG.md.

## 6. Decisions (the user, 2026-12-13)

1. **Where the settings live**: the config's, one block for whichever
   solid renders (not each solid's parameters, which would shift every
   solid's parameter slots).
2. **The traps**: point, sphere shell, plane, cylinder -- and a box and a
   torus too (each one more distance formula).
3. **Which iterations**: every one, from the first, as the blog's loop.
   Only the first few would draw a coarser shape (the later passes, at a
   large derivative, are the fine detail); the solid's Iterations already
   sets how far the detail goes, so no second count now.
4. **The walks** (Flame, Flame 3D): not this branch; a version for their
   walk later (BACKLOG, *Later branches*).
5. **The shared script**: not shipped for now.

## 7. Open

- An unbounded trap (a plane, a cylinder) drawn past the ball is cut off
  by it: acceptable, or a larger ball when one is chosen. Seen in step 1.
- Whether the mode wants its own colouring (the iteration the nearest
  pass was at), beside the trap colourings that exist.

## 8. As built (2026-12-13)

- **Reach**, a setting the plan did not have. With every iteration
  counted as it is, the Mandelbulb drew the whole disc of its ball for
  every trap (measured on the GPU and its twin alike): past the bailout
  the iterate is far from any trap, and `|z| / dr` there is `2 / log |z|`
  of Hart's estimate, so every ray stopped where it entered the ball. The
  reading is a linear model of the way to the trap, good only near it.
  Leaving out the iterates farther than a ball from the trap made the
  reading jump where one crossed that line: the safe factor fell to
  0.08-0.12 on the Menger's point trap and to 0 on the bulb. Kept but
  grown instead -- `trap / dr * max(1, trap / Reach)` -- it is
  continuous, and every iteration still counts (decision 3). Reach 1
  (the default) draws each trap's own shape on the bulb; at 4 the KIFS and
  the box measured as safe as with no reach at all, but the bulb was one
  smooth ball for every trap. A setting, then, with the trade-off in its
  hint.
- **The measurement again, at Reach 1** (`measure_trap_distance_overstep`;
  5th percentile safe factors): the KIFS 0.18-0.25 for a point trap and
  0.35-0.5 for the others; the Mandelbox 0.25-0.5 (point) and 0.5-1
  (others); the quaternion Julia 0.03-0.5 (the plane the worst); the bulb
  0-0.35. So **Factor 0.35** by default (was 0.5), the hint naming about
  0.2 for the bulb or a point trap; Max Step a quarter of the ball, as
  planned.
- **The quaternion Julia's trap** reads the point in render space -- the
  quaternion without its slice axis -- as its CPU twin, not the
  colourings' `q.yzw`.
- **The panel** shows the section for a solid with an orbit and a line
  saying why for one without (a flame's solid, a Rhai solid without
  `dr`), decided in the panel beside Surface Detail's own solid test
  rather than in `ui::visibility`, which answers per render mode.
- **Animation**: the block's sizes and the march's settings are targets
  (`ui::target_selector`) while the mode is on; the mode, the trap and
  the axis are choices and do not ramp.
- **Banding, reported 2026-12-14** (a KIFS at two levels, a plane trap,
  Factor 0.37): teeth along the edges and fan-shaped bands across the
  faces. Not the march: the GPU's hit mask matched the CPU twin's, edge
  for edge. The teeth were mostly the Branch Address colouring, flipping
  along the edges where the fold branch changes (half the flips on the
  Fire palette's black); the bands, the soft shadow reading the scaled
  distance as a clearance, 2.7 times too near, sampled at its steps. A
  second file showed the colours shifting with the zoom and the image
  size, and stripes at some: the hit sat `1 / Factor` pixels off the
  surface (2.8 at 0.358), and where two passes' slabs lie close, which one
  a ray stopped at -- and so its colour -- followed the pixel's size
  (Surface Detail at the Factor's value removed it). Fixed at the root:
  the distance is in true units (the reading less the Thickness), and the
  Factor and Max Step act on the march's step alone (`trap::STEPS`,
  the lines that advance a march, spliced), so the hit test is a pixel,
  the lighting reads the clearance as it is, and the Factor no longer
  thickens the surface: a Thickness set under the old rule wants dividing
  by the Factor to keep its look (0.0254 at 0.358 is 0.071). Left: the
  penumbra still steps where the shadow's steps are long (Quilez's improved
  soft shadow would mend it for every solid: the user's call), and hard
  self-shadow at a thickened slab's edges, black under an ambient of 0.
  Also measured: past the Reach the grown reading changes up to 2.8 times
  as fast as the distance (Reach 0.6), enough to overstep at Factor 0.37;
  not the cause here.
- **The gates**: `the_trap_distance_assembles_where_a_solid_has_an_orbit`
  (markers dropped with the mode off, one pass a step and valid WGSL
  with it on, the march's steps spliced only with it on,
  none in the flame walks, the Rhai template's only with `dr`); `the_trap_distance_renders_as_its_twin` (GPU, ignored: every
  trap on the Menger and the bulb, the shell on the box and the
  quaternion, against a CPU march of the twins, 0 pixels apart; the Rhai
  bulb as the built-in; each picture differs from the solid's own);
  `escape::trap` unit tests; the shader dumps unchanged.

