# Backlog

Everything still open, in one place (consolidated 2026-11-11). Each item
says what it is and why it is open, and links the doc that holds the
detail -- most now in [docs/archive/](../archive/), the plans not yet
started in [docs/experimental/](../experimental/). Items found already
built when this was written were left out; the archived docs may still
list them as open.

When an item becomes a project, give it a plan in `docs/projects/` and
take it off this list. When one is done or dropped, delete its line.

**The next release, 0.8.0:** [v0.8.0-release.md](v0.8.0-release.md) is
its one list -- what is on `main` since 0.7.0, what is going in and the
checks before shipping.

**3D simulations:** [simulation-3d.md](simulation-3d.md) -- built
on branch `simulation-3d`, for 0.8.0.

**The fractal research review:** [fractal-research-review.md](fractal-research-review.md)
-- new official plugins for the online catalog, a category at a time, and
the app features they ask for.

**Active elsewhere:** the
API update plan ([api-updates.md](../archive/projects/api-updates.md); step 4 built on
branches, [rhai-scripts-online.md](../archive/projects/rhai-scripts-online.md)) and
the size study ([size-study.md](size-study.md)).

---

## Decisions waiting on the user

Each blocks the items it names; most carry a recommendation in their doc.

1. **Texture source for flames**: where a flame's texture(s) come from.
   Blocks texture-sampling variations (colormap_wf, displacemap_wf,
   post_bumpmap_wf, text_wf, svg_wf, plane_wf's colormap) and textures
   in other kinds. [variation-port-blockers.md](../archive/projects/variation-port-blockers.md)
   §"Texture / image sampling (#2)".
2. **D7, per kind**: whether the Rhai twins replace their built-ins.
   Decided: effects (all sixteen), escape colourings (all 28) and escape
   formulas (fourteen, by the 5% line; the rest paused, under *Rhai and
   the formula language*). Open: variations, simulations, solids,
   fields. Input from the size study. [rhai-plugins.md](../archive/projects/rhai-plugins.md) §"Decisions".
3. **Float-threshold parameters**: keep as Float, or add a
   `legacy_import` shim (hypercrop.zero, tile_reverse.reversal,
   cpow3_wf.discrete_spread, waves2b.pwx/pwy, hexaplay3D/hexnix3D.majp).
   [VARIATIONS_TODOS.md](../archive/projects/VARIATIONS_TODOS.md) §"Float-threshold dispatch".
4. **The prepost family**: is `VariationPhase::PrePost` worth building
   for prepost_affine / prepost_circlize / prepost_mobius.
   [VARIATIONS_TODOS.md](../archive/projects/VARIATIONS_TODOS.md) §"Prepost (priority-2) variations".
5. **Rhai overloads by arity**: support, or keep refusing (`lang/rhai.rs`).
   [rhai-plugins.md](../archive/projects/rhai-plugins.md) §"Not given a branch".
6. **C3**: a built-in WGSL variation as a formula step, and the UF maps
   uf-transforms-review found missing, as Rhai variations.
   [rhai-plugins.md](../archive/projects/rhai-plugins.md) §"Left from the KIFS and variations plan".
7. **The web taking twins' bounds for built-ins**: confirm (built that
   way; one line in `ifs_ball::derived`). The other half of this item,
   whether P9 lets the forward difference forms go, was answered by
   measurement on 2026-12-09: they stay.
   [rhai-one-form.md](../archive/projects/rhai-one-form.md) §"Step 3".
8. **Resuming UF support** (formula-language item 4), then UF classes
   and plug-ins (item 5). [escape-formula-language.md](../archive/projects/escape-formula-language.md)
   §"After phase 4".
9. **Simulation D1/D3**: preview vs video without a Steps track (a or b);
   stable ids for layers, colour layers and couplings so tracks can
   target them. [escape-sim-followups.md](../archive/projects/escape-sim-followups.md).
10. **Path tracer levers** left open, and adaptive sampling's default (off
    for now, by the user on 2026-12-28; about 1.4x faster in every mode).
    [escape-sim-followups.md](../archive/projects/escape-sim-followups.md) §"TODO: the solid path tracer's speed".
11. **A light's size apart from its shadow sharpness.**
    [escape-sim-followups.md](../archive/projects/escape-sim-followups.md) §"3D views: not built".
12. **Online assets**: a solid's texture targets (orientation/concavity,
    or one texture); contacting Poly Haven.
    [online-assets.md](../experimental/online-assets.md) §"Still open".
13. **Camera lens everywhere**: three decisions before starting.
    [camera-lens-everywhere.md](../experimental/camera-lens-everywhere.md) §"5".
14. **Web app loading on demand**: is splitting off the language module
    and audio worth 1.7 of 6.5 MB gzip, or are variations-as-data
    enough; serve built-in variation files from `pkg/assets/` or the
    API. Now part of [small-modules.md](small-modules.md) (2026-12-28), with
    its decisions; the research is [wasm-modules.md](../experimental/wasm-modules.md) §"4", §"5".
15. **Effect twins in a browser**: run them by hand -- now with the
    multi-pass ones (`distance_field`, Bloom's pyramids, Trails' history)
    on WebGPU. [rhai-plugins.md](../archive/projects/rhai-plugins.md) §"P2".
16. **The volume emitters** (polyhedron_volume, sphere_volume) as Rhai
    twins: possible later work. [rhai-plugins.md](../archive/projects/rhai-plugins.md) §"P7".
17. **pyfae's copied code**: the review the user will detail
    (six copies). [pyfflame.md](../archive/projects/pyfflame.md) §"4".
The API's own decisions (variation slot cap, `simulation` in
`render_modes`, which effect WGSL the API holds) belong to the API plan
and [v0.6.0-release.md](../archive/projects/v0.6.0-release.md).

---

## Variations

- **85 variations without `# Authors`**; `arcsech` left of the
  hyperbolic group; 30 Apophysis Plugin Pack entries carry the pack
  placeholder. Research only, no invented names.
  [VARIATIONS_TODOS.md](../archive/projects/VARIATIONS_TODOS.md) §"Author attribution research".
- **Enum candidates**: `iconattractor_js.preset_id` (render and name
  the 17 presets); `subflame_wf.color_mode` range.
  §"Enum candidates — deferred".
- **Render comparisons never run**: the `disc3` sqrt clamp
  (`stub_recoveries2.rs`), `wave3` artifacts, and four DC checks
  (dc_linear/dc_bubble on mixed transforms, dc_bubble Java vs C++,
  colorscale_wf `reset_z`, its TC source). §"Numerical edge-case
  divergence", §"Direct-color (DC) port decisions to verify".
- **DC gradient mode 1** (nearest palette) unsupported.
  §"Direct-color (DC) infrastructure".
- **Effect parameter descriptions** mostly empty: data entry.
  §"Effects metadata".
- **Persistent-state ports** (10): brownian_js, curliecue, dc_dmodulus,
  dc_cracklep_wf, nblur, pre_stabilize, recurrenceplot, scrambly,
  sphtiling3v2, ztwister. [variation-port-blockers.md](../archive/projects/variation-port-blockers.md) §"Persistent state (#6)".
- **32 DC_BaseFunc derivatives**: dc_acrilic, apollonian, base,
  circlesblue, circuits, ducks, escher, fractaldots, gnarly, grid3d,
  hexagons, hoshi, hyperbolictile, kaleidocomplex, kaleidoscopic,
  kaleidotile, kaliset, kaliset2, layers, mandala, mandbrot, menger,
  randomoctree, rotations, squares, starsfield, tesla, tree, tritile,
  truchet, turbulence, voronoise. Tens of hours. §"DC_BaseFunc derivatives".
- **Primitives infrastructure** (17): dragon_js, gosperisland_js,
  gpattern, hexes, hilbert_js, htree_js, inversion, koch_js, lsystem_js,
  mandala, mandala2, nsudoku, rsquares_js, sunvoroni, taprats, tree_js,
  triantruchet. (`lsystem_path`/`lsystem_tree` draw the look under other
  names, so JWF flames do not import.) §"Primitives infrastructure (#7)".
- **Other blocked**: falloff3 family (coefficient table);
  metaballs3d_wf (host-precomputed buffer, `wgsl_data_init`); subflame
  variants ringsubflame, glynns3subfl, starfractal; post_depth
  (pre-affine read in post); post_smartcrop (mid-iteration accumulator);
  pre_recip (complex inverse hyperbolics); bwrands, crob, gdoffs,
  grid3d_wf, knots3d, polylogarithm, dla_wf / dla3d_wf (CPU precompute),
  maurer_lines; glsl_randomoctree (needs a cost model);
  fract_formula_julia_wf / _mand_wf (infix DSL). §"Other abstract base
  classes (#8)" and on.
- **`log_apo` alias to `log`**: trivial (`cylinder_apo` is aliased).
  §"Already covered in registry".
- **Cut family** (18): 13 with JWF GPU code (cut_fun, wood, truchet,
  truchetweaving, mandala, kleinian, spiralcb, magfield, alientext,
  triantess, randomtile, shapes, spots); 5 to hand-port from Java
  (cut_c, triskel, btruchet, tstruchet, 2ewangtile).
  [jwf-common-variations-port.md](../archive/projects/jwf-common-variations-port.md) §"Cut family — TODO".
- **`buddhabrot_mode`** in the six fract_*_wf variations: accepted,
  not implemented. §"Group E". **isosfplot3d_wf** needs a formula
  evaluator (or hard-coded presets). §"Also unblocked by doHide".
- **Variation twins**: 7 left -- mondrianomies (refused for its
  host-baked table; retry now that parameter storage landed),
  analytic_blur / analytic_gaussian_blur / subflame_wf /
  pre_subflame_wf (out of plan), the two volume emitters (decision 16).
  [rhai-plugins.md](../archive/projects/rhai-plugins.md) §"P7".

## .flame import (JWildfire / Apophysis)

- **Mobius's unprefixed parameters** (from the File Converter, 2026-12-21):
  Apophysis names mobius's parameters `Re_A`, `Im_A` ... `Im_D` with no
  `mobius_` prefix, as Chaotica's `.chaos` does (the converter reads them
  there). This import matches a parameter to its variation by prefix
  (`mobius_re_a`; ours are `re_a` ... `im_d`), so a bare `Re_A` is
  probably dropped. Needs a real Apophysis mobius `.flame` to confirm the
  naming (and its case) before the reader changes; the converter left its
  `.flame` reader alone for the same reason.
- **Zoom for non-1920 `size`**: import computes `zoom = scale/200 ×
  cam_zoom` and ignores `image_size`; which dimension drives the zoom,
  and where 200 comes from. [jwf-features.md](../archive/projects/jwf-features.md) §"`size`".
- **Variation order limits**: per flame, not per transform; a variation
  cannot appear twice in one transform; accumulate after replace does
  not match. §"Variation order preservation".
- **Dropped on import**: per-transform `color_type`, `mod_*` colour
  modulators, `wfield_*` noise fields. §"Per-transform `color_type`" and on.
- **The true 12-coefficient affine** (zx/yz): deferred until a use case.
- **Tone mapping from Apophysis** is an approximation, by decision (the
  user, 2026-12-20): gamma, gamma threshold, brightness and vibrancy do
  not carry over exactly, and Apophysis is not consistent with itself.
  The gamma threshold's import bends logarithmically since then
  (`flame_xml::gamma_threshold_from_apo`: 0.01 -> 66, 2.5 -> 250, not
  5050). Source notes from that day: Apophysis's `ImageMaker.pas` and
  flam3's `rect.c` compare the threshold unscaled with the quantity our
  shader's `fp3` is; Apophysis's text parser divides `brightness` by
  `BRIGHT_ADJUST` (2.3), which we multiply by (its XML reader was not
  found).

## Rhai and the formula language

- **Script version history**: the server keeps a script's current source
  and an optimistic version counter (and snapshots for the museum's
  published ones); a browsable history of every version is not built.
  [rhai-scripts-online.md](../archive/projects/rhai-scripts-online.md) §"4".
- **Many resources in one file**, as palette packs: a UF or Fractint
  file's entries in the pickers, an entry each; the pickers hide such
  files for now (L2).
  [one-list.md](../archive/projects/one-list.md) §"Later".
- **Per-kind registries**: registry, failure memory and provenance are
  still per kind; a track naming a variation key a later Use replaced;
  subflame transforms not re-keyed by Use.
  [rhai-plugins.md](../archive/projects/rhai-plugins.md) §"P1".
- **Layouts outside simulations**: a grid's fill and warning
  (`LayoutSpec::without_cpu`); a layout for CPU scripts
  (`param_show_if`). §"What is left, as branches".
- **Effect downloads' WGSL is not parsed before registration**;
  `ApiVariation` / `ApiEffectStage` unused. §"Review". A downloaded
  effect is one pass: a multi-pass module (no `fs_main`) the API serves to
  reader 7 would register and fail to compile, harmless while every
  multi-pass effect is a built-in the app has
  ([multipass-effects.md](../archive/projects/multipass-effects.md)).
- **KIFS leftovers**: a formula's Live re-apply after an edit to a
  variation it calls; a hybrid member carrying its variation; a Rhai
  variation's state inside a formula; C4 transformation gaps (none in
  mode B, Orbit only in mode D, clipping, a colouring's start reading the
  Orbit map); a function parameter named like a built-in.
  §"Left from the KIFS and variations plan".
- **Unexplained slowdowns** under the gate: Brusselator2 twin 2-3%, LIC
  3-4%. §"Not given a branch".
- **rhai-one-form leftovers**: juliascope-rays' ~1% extra light in block
  66 at 1e4 (next lead: the free orbit inside a targeted render);
  optional `call_batch` chunking; a dual walker for exact Rhai Jacobians.
  [rhai-one-form.md](../archive/projects/rhai-one-form.md).
- **Script tracks**: a track's own parameters as animation targets;
  `import` in tracks; computed/pattern targets (`transform.*.weight`);
  signal-track smoothing onto fixed steps (scrub differs from play today).
  [rhai-tracks.md](../archive/projects/rhai-tracks.md).
- **Rhai Editor** (was the Formula Editor): compiles on the UI thread (giant UF entries freeze
  it 6-8 s); error spans not underlined.
  [escape-formula-language.md](../archive/projects/escape-formula-language.md) §"After phase 4".
- **Formula language internals**: derivative temporaries as
  pass-locals (shrinks every formula with a derivative); screen-sized
  arrays, per-pixel orbit buffers, dynamic arrays.
- **UF (paused, decision 8)**: params past 256 floats (64 until 2026-12-21), colouring state past
  32, ~150 small mismatches, `random(seed)`, `.ugr` gradients; classes,
  `.ulb`, `.upr`; UF `#color` (refused, `check.rs`); `.uxf` transforms;
  KF `.kfr` hybrid import.
- **Retire native formulas** where twins match (D7; the line: no more
  than 5% slower on every path the built-in has, the median of several
  runs where a view is quick; user 2026-11-13). Fourteen retired on
  branch `retire-escape-builtins` (Spider, Cactus, Exponential,
  Tetration, Collatz, Lambda Sine, Lattès, Origami, Barnsley,
  Littlewood, Novaretti, Trig, Manowar, Newton;
  [ESCAPE.md](../main/ESCAPE.md#retired-built-ins)). The twins' GPU
  slowdowns since 2026-10-16 are fixed (bisected to the escape margin's
  commit). Custom formulas and colourings are compiled for their
  structural parameters (ESCAPE.md, *Structural parameters*). Left, at
  depth (twin against built-in, ms): Magnet 6.2-6.6 against 5.8-7.1
  (median +5%, on the line), Nova 6.3-6.5 against 5.3, McMullen 9-11
  against 6-7, Ducks 9.3 against 6.0, Kaliset 5.9 against 4.4, Phoenix
  15-16 against 12-13, Multibrot 9.5 against 7.5, Lambda, the deep
  Mandelbrot (zoom 42: the reference and table builds), the Tricorn and
  Ship interiors (the nucleus search's interpreted slope pass: 12 ms of
  the Tricorn's 38, 50 of the Ship's 102) and the Ship at floatexp (2x).
  On the direct path only Feather (+4 to +8%, median +6%) and McMullen
  (+6%) remain. A custom BLA table's build (24 interpreted steps an
  entry) could skip its ring check for exactly quadratic steps. Earlier prerequisites: compress custom
  orbits in the store, flatten references to in-place big floats,
  Newton's `z^p sin z - 1` at a basin boundary, the scaled rung's f32
  reference sums (Ducks). §"After phase 4" item 6.
- **The colouring built-ins' code**: all 28 retired to their twins
  2026-11-14 on branch `retire-escape-builtins`
  ([ESCAPE.md](../main/ESCAPE.md#retired-built-ins); Curvature Average
  at +5.7% on the direct path, accepted). A texture layer still draws
  its built-in colouring, and the built-ins stay as the parity tests'
  reference.
- **Held structural keyframes** (formula source and name as one target);
  a formula randomiser. §"Phase 4 … step 8".
- **An API formula corpus**: curated formulas online, now part of
  [curated-content.md](../archive/projects/curated-content.md). (The formula library itself
  is in the Catalog: [catalog.md](../archive/projects/catalog.md).)
  §"Phase 5: distribution".

## Escape-time

- **The perturbed path without timestamp queries is never measured**
  (found 2026-12-22): `ts_prepare` returns false on such a device, so
  `ts_after_dispatch` is never called and its completion-time fallback
  (`gpu_done_pending`) never runs. In a browser without the feature a
  deep zoom's chunks stay at the static seed. Not simply switched on: a
  completion errs long by a frame or two, against a 10 ms target, and
  would shrink the chunks (as the resumable windows' did, before their
  wall-clock floor). Needs that floor, and testing in Firefox and Safari.
- **Colouring pipeline candidates**: P8 separate inside colouring, P9
  phase add, P10 OKLab palette interpolation and a finer table; O1
  ordered dither on 8-bit export; a deeper itinerary that survives zoom; Sphere
  average debanding; full coloured layers with UF merge modes.
  [escape-coloring-survey.md](../archive/projects/escape-coloring-survey.md).
- **Splits' deep zoom** (`fn image_gap`); series approximation
  (unmeasured against BLA); row banding of the perturbed path; NTT GPU
  reference orbits (go/no-go never run); spectral rendering.
  [escape-sim-followups.md](../archive/projects/escape-sim-followups.md) §"The escape engine: not built".
- **`timeline_of_a_cached_revisit`** fails, since before 2026-09-02.
- **Deep rung BLA** costs a little in chaotic views.
- **Motion-blur leftovers**: the viewport's path-traced solid, per-thread
  time for flames, a terrain's lit-pass timing, the API field.
- **Auto contrast: save the fit, show it, hold it** (proposed 2026-12-03,
  for later). Found with the browser fixes (`ab1d7ec6`..`79e99391`): in a
  browser the fit is measured after the picture finishes and lands a
  frame later, so a first load shows the picture briefly without it, and
  a zoom shows none at all until it rests (each step starts a new
  drawing, which never finishes mid-zoom; the desktop finishes and
  measures within the frame). The fit (`ContrastFit`, `escape/renderer.rs`)
  is small: Auto range is `lo`, `hi`; Flatten adds the screen plane (3);
  Equalize is 256 quantiles; a texture layer adds its own `lo`, `hi`.
  - **Saved with the config**: an optional `escape.contrast.fit`
    (skip-if-default; readers before it keep it through `config::unread`),
    applied as soon as a config loads -- no first-load flash, and an
    export or a video frame draws with the saved fit instead of
    measuring its own.
  - **Hold** (a checkbox by the mode): freeze the current fit, as
    terrains already do (`pin_contrast`, `escape/footprint.rs`). Zooming,
    panning and animating keep one mapping: no re-measuring, no
    brightness pumping between frames, and the viewport, exports and
    videos agree. Holding writes the fit into the config.
  - **Shown, then editable**: the measured range as a readout ("Range:
    lo..hi"); while held, its numbers editable -- a manual range, levels
    for the colouring's value.
  - **Zoom in a browser**: the drawing (iterate) passes never apply
    contrast (`assembler.rs`, *the iterate passes never apply contrast*),
    so a held or last-measured fit reaches the picture only through a
    redraw. The fix there is the contrast uniform (binding 6) in every
    iterate template -- direct, perturbed, mode D, fields -- drawing with
    the held fit, or the last view's while a new one is measured.

## Effects

- **Warping effects alias where they shrink the picture** (found
  2026-11-30; the user will revisit in the effects review). Kaleidoscope
  below zoom 0.5 and Tunnel toward its centre minify their input with
  one bilinear read and no mips. Effects read level 0 on purpose
  (`textureSampleLevel(.., 0.0)`: automatic levels and derivatives need
  uniform control flow, which a compiled effect cannot promise, and a
  browser fails silently without it). Proposed: a sampling call in the
  effect language taking a position and how much the effect shrinks the
  picture there (Kaleidoscope `1/zoom`; Tunnel from its `1/radius`
  mapping), read at that mip level; the effect chain builds a mip chain
  of the input only for an effect that uses it. One read a pixel, exact
  at any shrinking, no cost to other effects. Rejected for now:
  supersampling an effect (several shifted runs of its pass), 4x the
  pass everywhere and still aliased past about 4x shrinking. The 2x
  export already antialiases effects, at 4x the cost of everything.

## Simulations

- **Script access**: `escape.formula` takes only `FORMULAS` (field and
  IFS refused, `script/api.rs`); no `escape.preset`; curated per-group
  functions later. [escape-sim-followups.md](../archive/projects/escape-sim-followups.md) §"D2".
- **3D simulations, left for later**
  ([simulation-3d.md](simulation-3d.md)): Dendrite 3D; cells packed into
  fewer bits, for blocks past 33 million cells; ice that refracts; a stack
  coloured by its step; a slice of a block as a texture.
- **A simulation terrain has no surface texture.**
  [surface-textures.md](../archive/projects/surface-textures.md).
- **Colour a simulation once, then resample the picture** (proposed
  2026-11-30, deferred by the user). The colour pass shades every cell
  each output pixel's filter covers, up to 16x16 a pixel
  (`resolve_body`, `src/sim/assembler.rs`), so the minifying filters are
  capped at 16 taps an axis: past it a tap stands for a run of cells and a
  fine pattern aliases again -- from 16 cells a pixel for the box, from 4
  for Mitchell (it reaches two pixels each way). Colouring the grid once
  at its own size (one shade a cell) and resampling that picture (a mip
  chain, or any filter over a coloured texture) is cheaper and has no
  cap. The upscale path is unaffected.
- **Split the field: what neighbours read, apart from the rest**
  (measured 2026-12-31, GTX 1660 SUPER, 2048 x 2048, a bare step shader;
  ours matches it). A step moves 32 bytes a cell (`Rgba32Float` read and
  written) and is bound by that, not by arithmetic or our loop. Nearly
  every model keeps an age in `z`, which no neighbour reads. Two fields,
  `Rg32Float` (or `R32Float` for a model of one number) for the
  neighbours and `Rg32Float` for the cell's own, in place of one:

  | reads a cell | now, ms a step | `rg` + `rg` | `r` + `rg` |
  |---|---|---|---|
  | 5 | 0.516 | 0.349 | 0.298 |
  | 9 | 0.527 | 0.457 | 0.409 |
  | 25 | 0.909 | 0.870 | 0.822 |
  | 121 | 3.289 | 3.236 | 3.202 |

  So up to 1.7x for the lightest models, 1.15x to 1.3x for Gray-Scott
  and its kind, nearly nothing for the wide ones; while the colouring,
  the warp, the couplings, the pyramid, the distance field and the seed
  all read the field as one texture of four. Kobayashi and the coupled
  lattices use all four channels and stay as they are. Storage buffers
  were no faster than the narrow textures, and several steps a dispatch
  over tiles in workgroup memory gained at most a fifth more.

## 3D: solids, terrains, lighting, path tracer

- **Distance estimates for basin solids** (item 12): `INFO.march:
  "inside"` works, but a convergent (basin) solid has no engine help;
  Quaternion Basins uses a heuristic (remaining error over the tangent's
  norm). Researched 2026-12-21:
  [basin-distance-estimates.md](../experimental/basin-distance-estimates.md)
  -- the band-free log form, signed by basin and marched `"inside"`; three
  tiers. Tier 1 built 2026-12-21: the recipe in ESCAPE.md (*A basin
  solid*) and `solid-newton-basins.rhai`, checked against a brute-force
  distance and on the GPU (band-free shading where the heuristic is
  grainy). Tier 2 merged 2026-12-22 (PR #200)
  ([solid-tangent.md](../archive/projects/solid-tangent.md)): `INFO.tangent: "position"`,
  `ctx.dpos` / `dpos_scale` / `stretch` / `dstretch`, the example on it;
  tier 3 too, `ctx.basin_distance(s.z)` (the order and the root's
  constant estimated from the last three steps). Left: colourings of
  solids reading the columns; `ctx.order` and a convergent smooth count
  (research 6.4's extras).
- **Solid 3D flames, what is left** of PRs #204 and #205:
  - Path traced, `3dcup-new-solid.fae` has black, tooth-like shadows under
    its purple ring; with thin sheets and without, so from the path tracing.
    Cause not looked into.
  - Shadow maps still find a thin sheet by each texel's own samples.
  - At 100M iterations a very thin sheet is opaque but grainy.
  - A sharp mirror shows the light grid's cells; gaps a few cells wide go
    dark.
  [flame-solids.md](../archive/projects/flame-solids.md) §"Thin sheets",
  [flame-path-tracing.md](../archive/projects/flame-path-tracing.md) §"5".
- **Flame solids**: reflection/environment maps (the coat reflects only
  an ambient sky); bump mapping; per-transform materials; positional
  point lights (skipped by choice); per-light shadow strength (import
  takes the max); JWF AO mapping (needs A/B renders).
  [solid-rendering-todo.md](../archive/projects/solid-rendering-todo.md).
- **DoF**: on the tiled export (skipped with a warning, `high_res.rs`);
  reset-free DoF sliders in solid mode; CoC cap scaled for supersampling.
- **AA and shadows**: 2x AA in WASM; 4x (with a use case); shadow map
  resolution setting; shadows on the CPU export path.
- **Solid performance**: half-resolution DoF gather and interactive
  shading; early shadow-splat subsampling; shade-chain bind-group caching
  (made every frame, `shade_pass.rs`); hoist the shadow basis.
- **Escape 3D views not built**: iteration transformations for every
  solid (needs a step factor); a point light on a terrain; more than 4
  lights; placing a light by click or fly-mode key; emissive geometry; a
  Paper preset; presets showing the skies; Halayka's principled surface.
  [escape-sim-followups.md](../archive/projects/escape-sim-followups.md) §"3D views: not built".
- **Path tracer levers**: S2 fused rewrite or S3 wavefront; D6 learned
  denoiser; V3 blue noise; V4 Russian roulette from the first bounce; S4
  compile in/out; S5 distance cache (measured: no for
  exact rays, about 2x for bounces alone;
  [flame-path-tracing.md](../archive/projects/flame-path-tracing.md) §"1"); Zirr outlier re-weighting (decision 10).
- **Surface textures**: material maps; 2D relief anchored to the picture;
  canvas/sand/hammered-metal kinds; displacement at section ingest.
  [surface-textures.md](../archive/projects/surface-textures.md) §"Steps".

## Flame deep zoom (Focused Rendering)

**A general planner, merged 2026-12-16 (PR #197)**, the ladder
([general-deep-zoom.md](general-deep-zoom.md), branch
`general-deep-zoom`): step 1 built (the third planner, desktop, f32,
deterministic maps) and step 2 (colour carried through the replay; xaos
planned, by the forward planner and the ladder), step 3 (draws inside
variations: built, right, mostly not worth drawing, switched off; its
remaining part parked) and post-symmetry (the forward planner and the
ladder), and of step 4 (past f32) its items 1 to 4: plans the forward
planner and the ladder make are carried in offsets through differences
derived from the variations' Rhai twins (11 of the corpus's 18 such
flames; not seen in the app), and its item 6: the ladder's own climb in
offsets, so it plans a carried flame to about 1e12 (2 to 7 s at 1e8 to
1e12 on the test flames; up to its 20 s budget where the plan is many
long words -- the CPU's share of a sweep is the next thing to cut). Next:
item 5, the colour beside the offsets; an arm or a draw in a carried
plan; then the inverses for the Flame Attractor only. **The planner by
choice, a plan's limit counted in work instead of time, and the
machine's settings** are built ([plan-controls.md](../archive/projects/plan-controls.md)),
not seen in the app. Before these, plans that follow the view
([plan-reuse.md](../archive/projects/plan-reuse.md)).

Opt-in, the older coverage work paused. Agreed order: **C14, then C13, C15**;
C16 unplaced. Detail: [deep-zoom-tracker.md](../archive/deep-zoom/deep-zoom-tracker.md).
P9 (offsets by Jacobian chains) was first in that order and is dropped:
measured on 2026-12-09, a linear carry is hundreds of pixels off on
every flame, so the per-kernel forward difference forms stay (the
tracker's P9 has the table).

- **`a_targeted_export_is_the_targeted_render` fails** (an ignored GPU test,
  seen 2026-12-28; before the thin sheets alike, older not checked). *grand
  julian final-7*: the lit pixels agree to 0.89 (0.9 asked) and a block is
  29% off; *julian-disc 1e8*: the export is 7% darker (5% allowed). A real
  difference of the export, or limits a later change outgrew: not looked into.
- **C14**: one refinement mechanism for RNG-bearing maps (fixes C7's holes).
- **C13**: every final through the render's own code (blocks
  hypertile1/julia3D finals; low urgency).
- **C15**: kernels as registry entries (`InverseDef`); when the next
  kernel is added.
- **C16**: the GPU planner's f32 drops landing children at 1e5-1e6
  (0.1-3.7%); visibility unknown; likely fix: lower `GPU_PLAN_RADIUS`.
- **C17**: Speed colour under targeting uses the free orbit's step (quick
  fix: decline; right fix: the word's last symbol). Opacity, the rest of
  it, was fixed 2026-12-30.
- **A forced sample is hidden by the free iteration's hide flag** (`CanHide`,
  the `cut_*` variations), not its word's last step's: the same kind of
  mistake as C17's opacity.
- **Undone copies in the ladder** (`Chain::folded`): only the forward planner
  leaves them out, so a tiling of nonlinear shapes is refused by a zoom of
  a few thousand.
- **Grand Julian at zoom 20 lights a few blocks at the view's lower left in
  the plain render that its plan never does** (the walk's; 1.3% of the
  light, 22 of 256 blocks). Found 2026-12-30 beside the opacity fix, there
  without it; not looked into.
- **C4** Schottky flames (Möbius analysis); **C5** over the forward word
  cap; **C6** blur-beside-kernel draw conditioned on the target; **C7**
  leftovers (pole tail, geometric candidate test); **C11** accuracy
  tails at 1e6/1e8.
- **P2** patterns instead of paths (measure first); **P3** step 2, a
  deeper word cap (dense replay table), work budget vs time budget;
  **P4** keep-or-carry in one GPU submission; **P5** the first plan in
  the browser (38-50 ms of compiles); **E2** 3D Focused Rendering
  ([planner-experiments.md](../experimental/planner-experiments.md)).
- **Precision and bounds**: zoom past f64's pan (~1e12-1e13); the
  references' cost on the web; colour (DC/RGB) for forward bounds; 9
  `Unbounded` flames need hand bounds; julian-disc's cover leaks 34% at
  256 discs; branch hover highlight in the word editor.
- **Seen 2026-12-16, not chased**: on a Grand Julian at 4.5 million a
  render through a GPU-made plan and a CPU-made one (`FAE_PLAN_CPU=1`)
  differ by over half in 59 of 10,080 lit 8x8 blocks, total light equal
  ([plan-reuse.md](../archive/projects/plan-reuse.md), the last section). And the heaviest
  sample's cap withholds light by a bound where no rates are learned (an
  export): the bound could be reported in the Paths panel.
- **Video** ([video-plans.md](../archive/projects/video-plans.md)): learned rates through a
  run of frames (stage 4); motion blur under Focused Rendering; flags
  for `export-animation`; the grain still shifts at each run's start with
  even grain on (seen by the user; not looked into, by choice).
- **Plans that follow the view, not started** ([plan-reuse.md](../archive/projects/plan-reuse.md)):
  the cut (a view's plan filtered from the wide one; for the walk it
  needs a per-word landing mask), the ladder's kept levels, pacing; the
  ~150 ms frame a large plan lands on (packed on the render's thread); a
  drag that outruns the wide plan. `max_iterations` counts samples drawn,
  not landed, so how finished a picture is at its limit depends on how
  much of its plan lands.
- **Plan controls, small** ([plan-controls.md](../archive/projects/plan-controls.md)): the
  web's blocking forward search is still cut after 1.5 s; a capped plan's
  line does not say how far through its limit a finished plan got.
- **Small**: Metal and Firefox never run; new strings English only.

## Web app and builds

- **Live sessions, left from round 2**
  ([live-previews-2.md](../archive/projects/live-previews-2.md)):
  - **E13, rendering into a canvas**: measure the per-frame readback's
    cost in a browser first (frame time with and without it, at 512² and
    at a full-width canvas); build `attach_canvas` only if it matters.
  - **The rest of the blank previews**: the variations that plot their
    own points or write colour (`julian3Dx`, `pre_dcztransl`,
    `sphere_volume`, `polyhedron_volume`, `pointgrid3d_wf`,
    `polarplot3d_wf`, `lsystem_path_3D`, and the others listed in
    [previews.md](../archive/projects/previews.md) §5), `image_trap` (needs an image) and
    `frothy-basin-coloring`: a recipe each, or a description line.
  - **Weak previews**: Pickover Attractor reads as grain under every
    colouring (its orbits are chaotic); the 3D Flame Attractor draws dark
    under the default lights.
  - **`set_source` grows the registries**: every edit registers a new
    version and none is unregistered; harmless at the browser's debounce,
    worth a cap if long editing sessions show it.
  - **Not yet seen in a browser** at the time of archiving: the measure
    colouring collected on wasm.

- **Web gaps against the desktop**: video (WebCodecs on `FrameSource`);
  signal file load/save (greyed in a signal track's Signal file source; to build, phones included); HDRI skies (none on the web,
  `environment.rs`); CJK fonts; deep zoom's orbit worker and store;
  Detect Period; the planner budget at 8M; naga validation and derived
  bounds; 2x supersample and terrain background export; persistent
  caches; VSync and device-lost rebuild.
  [wasm-modules.md](../experimental/wasm-modules.md) §"2".
- **Web-only warnings** (deprecated web-sys, desktop-only code).
  [doc-review-findings.md](../archive/projects/doc-review-findings.md) §"Still open".
- **Browser export gaps**: texture layers not generated; the custom-size
  export never run in a page ([v0.6.0-release.md](../archive/projects/v0.6.0-release.md)).
- **Load on demand** (A variations as data, B a language module, C
  wasm-split): [small-modules.md](small-modules.md) and decision 14.
- **`ship`'s stages**, found in the 0.6.0 run: not stages yet, the
  previews upload, and a curated sync that `deploy-api` skipped for want
  of `FFAPI_TOKEN`. (Its order is fixed: `deploy-web` accepts builds
  whose HEAD changed only `scripts/` and `docs/`, 2026-12-17.)
  [v0.6.0-release.md](../archive/projects/v0.6.0-release.md) §"After `ship`".

## Python (pyfae)

[pyfflame.md](../archive/projects/pyfflame.md) §"5", §"6".

- **Backend gaps**: no depth/stencil, vertex/index buffers, bundles,
  timestamps; error scopes always empty (OOM checks see nothing);
  audio-file signal tracks not loaded; a panic traps the module.
- **Backlog**: a transform proxy, palette access, bulk field views;
  linked/final, post-affine, xaos, subflames, solo, post-symmetry,
  effects; type stubs, PyPI, an API reference; animations from Python,
  seed batches, `_repr_png_`, numpy, `python -m pyfae convert`.
- **The copied-code review** (decision 17).

## App, UI and code health

- **Tooltips on a touch screen**: put off by the user 2026-12-30. Holding a
  control shows its tip today, but touching a slider can move it, letting go
  early taps a button, and nothing says that holding does anything. The
  proposal: a "?" button beside the menu button, lit while on, on any touch
  device. A tap then explains a control instead of using it, by handing egui
  the tap as a hover, so every tip there is works. A drag must still scroll,
  and a dropdown's choices have tips of their own: a second tap on the same
  control uses it. Needs a real phone to test.
- **Perceptual palettes from matplotlib** (viridis, magma and kin, CC0): the
  Perceptual pack is our own; adding them is the user's call.
  [easier-start.md](../archive/projects/easier-start.md) §"7".
- **Signals in tracks** (merged 2026-12-17, PR #199; OSC over WebSocket
  tried by the user in Firefox and Chrome): left -- Safari untried (it
  refuses `ws://` from an https page); a web
  soundtrack is not named (the browser's picker hands over bytes only);
  a take records only while the track editor is open; OSC output, OSC
  query and direct MIDI are not in it (the bridge script stands in).
  [signals-in-tracks.md](../archive/projects/signals-in-tracks.md) §"9", §"10".

- **Shader compile times**: a solid's walk is compiled once in its lit
  walk and its path tracer since the compile-times branch (5-18x faster).
  Future work, measured there (`escape::compile_cost`, ignored tests):
  - **A flame's final chain at the same `apply_variations` call** as the
    normal transform and its linked chain. A flame that stacks heavy
    variations compiles them three times with a final transform: ten of
    the heaviest took 1.5 s plain, 6.8 s with a final (11.9 s before the
    linked merge); ten common ones 133 vs 140 ms, so typical flames do
    not need it. The final chain runs after the hide check, recovery
    and the plot's gates, about 300 template lines of `#if` blocks, so
    it means that section as a state machine.
  - **Deep zoom's floatexp tier** for a few formulas: Lattès 9-10 s,
    Novaretti 8 s, Barnsley, Newton and Tetration 1.2-1.6 s (the plain
    perturbed tier 0.1-0.2 s). 31x inlined from the extended-precision
    arithmetic itself (each floatexp operation a dozen double-float
    ones), not repeated call sites; compiled only past floatexp's zoom.
  - A run-time function choice applied to a vector calls its switch
    once a part.
  - Compiles that do not hang the UI
    ([async-pipelines.md](../experimental/async-pipelines.md)).
- **A lost GPU device on the web** stops with a Reload notice
  (`gpu::device::show_lost_notice`); recovering in place (a new device,
  every renderer rebuilt) is not built.
- **Deep-zoom gates read gitignored files** (`output/flame-zoom/*.fae`):
  they cannot run from a fresh clone.
  [doc-review-findings.md](../archive/projects/doc-review-findings.md) §"Still open".
- **Move the flame dispatch governor** (`Batch`, `Knee`,
  `adjust_iter_scale`) out of `app/mod.rs` beside `app/governor.rs`.
- **~60 stale comments** and possibly dead public functions, never
  re-audited. §"Stale comments", §"Dead code".
- **The Catalog's known gaps** ([CATALOG.md](../main/CATALOG.md),
  [one-catalog-view.md](../archive/projects/one-catalog-view.md)):
  Rössler has no preview (its presets run 2,000,000 steps,
  past the 25,000 a preview runs); offline,
  a list with Source All or Online shows the network error under it;
  Refresh does not rescan the palette packs folder; an adopted curated
  script may read Owner Others; whether the Variations catalog shows one
  version of each of your Rhai variations, as the retired panel did,
  is unchecked.
- **Models and colourings that say which go together** (the user's,
  2026-11-20): a simulation colouring's preview now uses the first
  preset that names it.
- **Angles shown raw**: the variation audit's leftovers, a decision each
  (time parameters, curve ranges, rates, angles in units of pi): [angle-audit.md](angle-audit.md). Escape
  and simulation parameters not yet surveyed (effects are degrees).
- **Known gaps**: no PNG input for `export`; flame-only metadata written
  for escape and simulation pictures; es/ja/zh mostly English.
  [escape-sim-followups.md](../archive/projects/escape-sim-followups.md) §"Known gaps".

- **64 blank Catalog previews** ([previews.md](../archive/projects/previews.md), section 5):
  z-only and 3D variations drawn flat, variations that draw their own
  points or colours, and the Rhai orbit examples; the server's previews
  and the desktop Catalog share the recipe, so both show them blank.
- **Left from the rename, elsewhere** ([rename.md](../archive/projects/rename.md)): ffbrowser's
  changes (the browser session's), and the macOS clone's
  `git remote set-url origin https://github.com/calibas/fractal-art-editor.git`.

## Plans not started

Each is a plan, kept in [docs/experimental/](../experimental/); move it
back to `docs/projects/` when work starts.

- [async-pipelines.md](../experimental/async-pipelines.md) -- pipelines
  compiled off the frame, so no compile hangs the UI: a worker thread on
  the desktop, wgpu's async creation on the web. Waits for
  gfx-rs/wgpu#10438 in a release; not for 0.6.
- [terrain-speed.md](../experimental/terrain-speed.md) -- a deep escape
  terrain's section renders (100-360 ms steps) out of the governor's
  reach; measure first.
- [camera-lens-everywhere.md](../experimental/camera-lens-everywhere.md)
  -- the camera lens in every mode (decision 13).
- [slow-frame-slider-hold.md](../experimental/slow-frame-slider-hold.md)
  -- hold any slider's drag once its frames turn slow; audit ~150 raw
  sliders.
- [online-assets.md](../experimental/online-assets.md) -- skies and
  textures from providers (Poly Haven first), web skies, texture
  materials (decision 12).
- [hyperbolic-camera-extras.md](../experimental/hyperbolic-camera-extras.md)
  -- pathing and navigation through the animation system (parabolic
  isometries first), then the deferred extras.
- [wasm-modules.md](../experimental/wasm-modules.md) -- the web app's
  gaps and ways to load parts on demand (decision 14; the size study
  measures it).
- [buddhabrot.md](../experimental/buddhabrot.md) -- the Buddhabrot
  variation's deep zoom by Metropolis-Hastings sampling of `c` (a
  variation's point weight and the 2D view first), more speed, and any
  formula lowered to such a variation (engine-work A1 step 2, later by
  the user's call). Prototype and measure first.

## Later branches (decided)

- **The camera's view for variations** (the exploration session's
  Buddhabrot zoom; the user, 2026-12-11: later, and not keen on camera
  state inside variations). The route to plan: parameters bound to the
  camera -- a variation marks its view parameters, and the editor's pan and
  zoom edit them while the camera stays put -- so the variation stays a
  function of its parameters and a file reproduces. Reading the 2D view
  directly (`zoom`, `pan_x`, `pan_y`, `rotation` are in the uniform) would
  be small but would make the picture hang on the view, against persistent
  orbits (they survive a pan by that assumption) and Focused Rendering's
  plans.

- **Trap distance, open** ([solid-trap-distance.md](../archive/projects/solid-trap-distance.md),
  section 7): an unbounded trap (a plane, a cylinder) is cut off by the
  ball it is drawn in; whether the mode wants its own colouring (the
  iteration of the nearest pass).

- **The flame walks' distance from a trap** (Flame, Flame 3D; the user,
  2026-12-13: eventually, not the `solid-trap-distance` branch). Their
  distance comes from a walk over the inverse maps, not an orbit with a
  running derivative, so the nearest-pass estimate needs its own version
  there ([solid-trap-distance.md](../archive/projects/solid-trap-distance.md), section 3).

## Decided: will not do

- **`floor`, `round`, `ceil` and `trunc` of a real stay ints** in Rhai
  formulas, as UF's (the user, 2026-12-21): the int keeps later
  arithmetic exact past 2^24 and indices, `%` and bit operations
  integral; a float would lose nothing at the call (an f32's floor is
  an f32) but would change existing formulas and twins. Rhai's own
  give a float; ESCAPE.md says so, and assigning a float to such a
  `let` says where its int came from.
- **Java-JIT variations**: custom_wf, custom_wf_full, pre_custom_wf,
  post_custom_wf, dc_code, colordomain, ducks, glsl_code -- refused
  (arbitrary code). [variation-port-blockers.md](../archive/projects/variation-port-blockers.md) §"JIT-compiled custom code (#1)".
- **JWF `material`**. [jwf-features.md](../archive/projects/jwf-features.md).
- **Escape**: Chebyshev, mode C (recorded declines).
- **Edges-only AA** (not recommended).
