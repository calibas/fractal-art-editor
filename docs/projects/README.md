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
| [v0.7.0-release.md](v0.7.0-release.md) | The 0.7.0 release's one list (2026-12-11): what is on `main` since 0.6.0, what goes in, the exploration session's requests answered, the decisions and the checks. |
| [exact-u32-parameters.md](exact-u32-parameters.md) | Planned for 0.7.0: exact 32-bit (and i32) escape parameters as two exact 16-bit halves, one hex control, no config format change; the exact integer plane with them. |
| [solid-trap-distance.md](solid-trap-distance.md) | Planned 2026-12-13: a switch on every solid with an orbit to draw its surface from the nearest pass of the orbit to a trap (point, sphere shell, plane, cylinder, box, torus), after Hvidtfeldt's "Geometric Orbit Trapping" and a shared script; box and torus traps too; decisions made, not started. |
| [general-deep-zoom.md](general-deep-zoom.md) | Research 2026-12-14, branch `general-deep-zoom`: a general approach to flame deep zoom. Literature searched ([the report](general-deep-zoom-literature.md)); the earlier attempts read again; **the ladder** -- a view's words found by conditioning samples on nested discs, with forward maps only -- measured in eight experiments: unbiased, and as a planner one run finds 97.5% to 100% of a view's light on flames no planner takes. The order agreed; **steps 1 and 2 built** (the ladder as a planner: desktop, f32; colour carried by the replay; xaos planned). Step 3 (draws inside variations) built, measured and switched off: right, and mostly not worth drawing; its remaining part is parked. Next: post-symmetry, the climb past 1e5. |
| [plan-reuse.md](plan-reuse.md) | Branch `plan-reuse`, in progress (2026-12-14). Plans that follow the view: **built** -- a whole plan replacing a whole plan no longer restarts the picture (part A), and a move a wide plan covers starts no tight plan until the view is left alone, with the next wide plan made ahead (part B, first step); measured on Julian Disc at 80,000, where a slight pan was ten seconds and is half a second. A replayed plan also **learns from the render which of its words land** and draws them by it (part D; the desktop app): the same picture with three to six times the samples landing. **Open**: the cut, the ladder's kept levels, pacing. |
| [resumable-orbits.md](resumable-orbits.md) | Built and merged 2026-12-10; the viewport left to try: expensive escape-time formulas (the other session's point vortices, four bodies) resumed across dispatches with per-pixel state, so no dispatch outruns the driver's watchdog; routed by a per-step cost estimate, so built-ins and cheap formulas keep the direct path untouched. |
| [size-study.md](size-study.md) | Measured 2026-11-11: build time, binary size, repository. The profile (fat LTO, one codegen unit) is the build-time lever, not the content; 547 variations as downloads would save ~10% of the web download; the repository's weight is binary history. Seven decisions. |
| [curated-content.md](curated-content.md) | Built 2026-11-18 on both repositories and merged (PR #172 here): curated items as frozen, canonically named copies for every kind; browsing is Curated or the account's own, anything else by id; curated code trusted by hash; configs name curated items by canonical name; every kind synced by hash through one API import. Left: the production dry run, with the API's deploy in the 0.6 release. |
| [previews.md](previews.md) | Built 2026-11-27 on branch `previews` here and in ffapi: every built-in's picture rendered by `export_previews` and uploaded to a server store, carried as `preview_url` / `thumbnail_url`. 64 blank Catalog previews listed to fix. |
| [escape-formula-rename.md](escape-formula-rename.md) | Planned 2026-11-27, before 0.6: "Formula" becomes "Escape formula" (decided); the wire kind `escape_formula` and the second sense of "formula" (any Rhai source) still to confirm. |
| [rename.md](rename.md) | Planned 2026-11-25, all before 0.6: the API's `/flames` becomes `/fractals`, the repository `fractal-art-editor`, the crate, gallery modules and Python package `fae` / `fae-render` / `fae-script` / `pyfae`, and configs `.fae` (`.fae` still read). Six steps across the three repositories. |
| [script-metadata.md](script-metadata.md) | Inventory 2026-12-05, all three repositories: every script metadata field, where it is declared, read and checked, where the two places disagree. Decided the same day: a `.rhai` file is the whole script (handle, title, description, authors in its `INFO`), parsed on upload by one purpose-built reader (no script language on the server) both this app and ffapi build; the Catalog overrides title, description and authors. Plan per repository, every question answered; this app's step built on branch `script-meta` (the reader crate, `meta` in the compile, `set_info`), ffapi's and ffbrowser's not started; bugs found listed per repository. |

## Standing references

| Doc | What it is |
|---|---|
| [VARIATIONS_WIRE_FORMAT.md](VARIATIONS_WIRE_FORMAT.md) | The variation wire format shared with the API repository. |
| [api-catalog-spec.md](api-catalog-spec.md) | The engine catalog as built: what the API needs to summarise a saved config as the client does (`docs/generated/engine-catalog.json`, `src/catalog.rs`). |
| [macos-release-checklist.md](macos-release-checklist.md) | The macOS release procedure, called from [docs/RELEASE.md](../RELEASE.md). |
