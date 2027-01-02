# Projects

Work in progress: plans being built, paused projects, open backlogs and
the trackers they feed. How a finished system works is in
[docs/main/](../main/); ideas not yet started are in
[docs/experimental/](../experimental/); finished plans go to
[docs/archive/projects/](../archive/projects/) under the same name, with
a banner saying what happened (move them with `scripts/move_docs.py`,
which rewrites the references in code comments too).

## The list

[BACKLOG.md](BACKLOG.md) -- everything still open, in one place
(consolidated 2026-11-11): decisions waiting on the user, then open items
by area, each linking the doc with the detail (finished and paused docs in
[docs/archive/](../archive/), plans not started in
[docs/experimental/](../experimental/)).

## Active

| Doc | Status |
|---|---|
| [v0.8.0-release.md](v0.8.0-release.md) | The 0.8.0 release's one list (2026-12-28): what is on `main` since 0.7.0, what is going in, and what to do before shipping. |
| [simulation-3d.md](simulation-3d.md) | Started 2027-01-01, branch `simulation-3d`, for 0.8.0: simulations on a 3D grid (crystal growth, snow crystals, 3D automata), on cubic, hexagonal and close-packed lattices, drawn as cells or a smooth surface, lit or path traced, and written in Rhai. |
| [fractal-research-review.md](fractal-research-review.md) | Started 2027-01-01: the `fractal-research` repository's 230 or so projects reviewed a category at a time, the good ones made into official plugins for the online catalog (alongside 0.8.0, not part of it), a few of the best for the app itself. What each is checked for, the verdicts, the features they ask for, and where each category stands. |
| [small-modules.md](small-modules.md) | Direction decided 2026-12-29 (a module an engine, and one with everything), nothing built: a WASM module of 1 MB or less that draws a flame or a Mandelbrot on another site or in Python, with only the content a picture uses. |
| [general-deep-zoom.md](general-deep-zoom.md) | Research since 2026-12-14; its branches merged 2026-12-16 (PR #197, with plan reuse, plan controls and video plans, now archived). Built: the ladder as a planner, colour and xaos planned, post-symmetry planned, plans carried past f32 by derived references, the ladder climbing in offsets to about 1e12. Left: colour beside offsets (step 4, item 5), arms and draws in carried plans, deep planning time, the walk under post-symmetry. |
| [resumable-orbits.md](resumable-orbits.md) | Built and merged 2026-12-10; the viewport left to try: expensive escape-time formulas (the other session's point vortices, four bodies) resumed across dispatches with per-pixel state, so no dispatch outruns the driver's watchdog; routed by a per-step cost estimate, so built-ins and cheap formulas keep the direct path untouched. |
| [size-study.md](size-study.md) | Measured 2026-11-11: build time, binary size, repository. The profile (fat LTO, one codegen unit) is the build-time lever, not the content; 547 variations as downloads would save ~10% of the web download; the repository's weight is binary history. Seven decisions. |
| [script-metadata.md](script-metadata.md) | Inventory 2026-12-05, all three repositories: every script metadata field, where it is declared, read and checked, where the two places disagree. Decided the same day: a `.rhai` file is the whole script (handle, title, description, authors in its `INFO`), parsed on upload by one purpose-built reader (no script language on the server) both this app and ffapi build; the Catalog overrides title, description and authors. Plan per repository, every question answered; this app's step built on branch `script-meta` (the reader crate, `meta` in the compile, `set_info`), ffapi's and ffbrowser's not started; bugs found listed per repository. |
| [fractal-file-converter.md](fractal-file-converter.md) | The Fractal File Converter, its own repository (github.com/calibas/fractal-file-converter) since 2026-12-20, which drives it: what this repository owes it -- the variation table, the conformance corpus test, the conventions both sides share -- and the language bridge that will start here. |
| [angle-audit.md](angle-audit.md) | The angle audit's rest (2026-11-22): every variation parameter used as an angle classified by the units its shader reads, the clear-cut ones converted to degrees; what is left, a decision each. |

## Standing references

| Doc | What it is |
|---|---|
| [VARIATIONS_WIRE_FORMAT.md](VARIATIONS_WIRE_FORMAT.md) | The variation wire format shared with the API repository. |
| [api-catalog-spec.md](api-catalog-spec.md) | The engine catalog as built: what the API needs to summarise a saved config as the client does (`docs/generated/engine-catalog.json`, `src/catalog.rs`). |
| [macos-release-checklist.md](macos-release-checklist.md) | The macOS release procedure, called from [docs/RELEASE.md](../RELEASE.md). |
