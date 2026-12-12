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
| [crash-safe-rendering.md](crash-safe-rendering.md) | For 0.7.0, built 2026-12-11 on branch `crash-safe-rendering`: an unwinding desktop build so a lost device met by a poll is survived; what was rendering (a Catalog preview, the viewport) quarantined so it is not drawn into the same loss again; a loss budget. |
| [exact-u32-parameters.md](exact-u32-parameters.md) | Planned for 0.7.0: exact 32-bit (and i32) escape parameters as two exact 16-bit halves, one hex control, no config format change; the exact integer plane with them. |
| [resumable-orbits.md](resumable-orbits.md) | Built and merged 2026-12-10; the viewport left to try: expensive escape-time formulas (the other session's point vortices, four bodies) resumed across dispatches with per-pixel state, so no dispatch outruns the driver's watchdog; routed by a per-step cost estimate, so built-ins and cheap formulas keep the direct path untouched. |
| [governor-response.md](governor-response.md) | Planned 2026-12-10, for 0.7.0: simulations in a browser steered by whether a frame's steps were done in time (the milliseconds-a-step estimate loops down to one step), flames shed only for a sustained overload and hold while the app is busy elsewhere, and a Gentle / Balanced / Quick response setting. One decision. |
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
