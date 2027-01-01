# Reviewing the fractal research

Started 2027-01-01. The `fractal-research` repository holds about 230
projects from separate agent sessions -- escape-time formulas, colorings,
solids, flame variations, simulations and the scripts that draw them --
sorted into 39 categories on 2026-12-31. This project reviews them one
category at a time and turns the good ones into official plugins: curated
entries in the online catalog, a few of the best also inside the app.

## Decisions (the user, 2027-01-01)

- **Where they go:** everything approved goes into the online catalog. A
  few of the best are then chosen to ship inside the app.
- **When:** not part of 0.8.0 itself; added to the online catalog alongside
  its release. The release does not wait for the review.
- **Renaming and rewriting** is free in the copies. The research
  repository is the record and is left alone.
- **Where the copies live:** a separate public repository for formula
  candidates, not made yet. Until then `output/formula-candidates/` here
  (gitignored, temporary): a folder a category, with its `REVIEW.md`.

## What each project is checked for

Cheapest first, so a project that fails early costs little.

1. **Do we have it already?** Exactly; or as settings of something we
   have, which makes it a preset; or within reach of a small
   generalisation of ours. Settled by rendering both, not by names.
2. **The source.** Each is labelled *faithful*, *inspired by* or
   *original*. A cited source has to exist and say what the script claims.
   Code taken from a source needs a licence that fits the GPL-3.
3. **The math.** Checked against a reference written from the source, not
   from the script: the sessions mostly checked their own work. Known
   values (periods, symmetries, dimensions) are tested.
4. **The picture.** Does it settle as the iterations rise, does it hold
   when zoomed in, is it worth having. The last is the user's call, from
   fresh renders.
5. **The controls.** Clear names, tooltips, sensible ranges, angles in
   degrees, no setting that easily gives a black picture. Saved files hold
   a script's id and its parameters' names, so both are settled before
   release.
6. **Old workarounds.** Many were written for earlier engine versions and
   work around things since fixed.
7. **Mixing.** The formula with our colorings, the coloring with other
   formulas, in animation and zooms.
8. **Performance**, for the ones being kept: timed on a real card, and
   what would make it faster.
9. **Safety.** The browser (WebGPU) and Metal; no loops long enough to
   hang a weak card.
10. **Duplicates in the category.** Later versions replace earlier ones;
    the same math with other settings becomes one script; different math
    stays separate.
11. **Features worth having in the app.** Kept in the list below; one is
    built when two or three projects want it.

## Verdicts

**Ship**; **merge** into another; **preset** of something we have;
**waits on a feature** of the engine; **research only**; **drop**.

## How a category goes

1. Review, changing nothing: a `REVIEW.md` with a verdict a project, and
   fresh renders to judge them by.
2. The user decides.
3. The approved ones are built as cleaned-up copies. Changes to the app
   itself go on a branch here as usual.

## Features the projects ask for

| Feature | Wanted by | Status |
|---|---|---|
| McMullen's parameter plane started at a critical point (a Start choice; the built-in starts at the pixel, so its plane shows nothing of the family), the root's branch cut turned away from `ctx.center` so it deep-zooms | mcmullen-1, reuleaux-triangle-1, gasket-julia-1 | proposed |
| Smooth Iteration stops at zero: where an orbit escapes by way of a pole it goes negative and wraps, a white dot at every pole (the built-in McMullen too) | reuleaux-triangle-1, gasket-julia-1 | proposed |
| Say when a formula cannot deep-zoom: `export` and `generate` draw a wrong picture in silence, and FORMULA-LANGUAGE.md does not list an `if` on the pixel in `start` or a loop inside `step`; perhaps lift the first limit | mcmullen-1, reuleaux-triangle-1 | proposed |

## Categories

| Category | Projects | Status |
|---|---|---|
| basilica | 3 | |
| basins-of-attraction | 3 | |
| billiards | 3 | |
| black-holes | 2 | |
| buddhabrot | 6 | |
| chaos-indicators | 6 | |
| circle-maps | 4 | |
| collinear-fractals | 5 | |
| continued-fractions | 6 | |
| cryptography | 5 | |
| dag-flames | 3 | |
| folds | 16 | |
| fractal-explorer | 2 | |
| fractal-functions | 2 | |
| growth-and-automata | 7 | |
| henon-and-standard-maps | 7 | |
| hyperbolic-geometry | 8 | |
| hypercomplex | 19 | |
| integer-arithmetic | 4 | |
| julia-pullbacks | 2 | |
| julia-towers | 7 | |
| kifs | 7 | |
| lyapunov-fractals | 7 | |
| mcmullen-maps | 6 | reviewed 2027-01-01: 2 to ship (Gasket Conjugacy, Inverse McMullen), a generator, presets of the built-in; waiting on the user |
| monodromy | 4 | |
| multivalued-maps | 6 | |
| n-body | 8 | |
| neural-networks | 7 | |
| orbit-surgery | 4 | |
| oscillators | 8 | |
| parameter-planes | 7 | |
| piecewise-isometries | 5 | |
| quantum-dynamics | 3 | |
| quasicrystals | 12 | |
| quasiperiodic-spectra | 15 | |
| reference-tests | 2 | |
| rep-tiles | 4 | |
| snowflakes | 4 | |
| trig-maps | 3 | |
