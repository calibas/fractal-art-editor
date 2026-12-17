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
| [colour-deposit.md](colour-deposit.md) | Planned 2026-12-15 for 0.7.0, not started: the histogram truncates every flame sample's colour to whole hundredths, which on a dark palette loses up to a quarter of a channel and shifts the hue. The fix rounds each deposit by chance; the first deliverable is before/after pictures for the user to judge. |
| [signals-in-tracks.md](signals-in-tracks.md) | Planned 2026-12-17, branch `signals-in-tracks`: the Signals panel folded into Add/Edit Track (a signal track's source: waveform, audio file, live capture, signal file, OSC, recorded), the soundtrack saved with the animation, OSC over UDP and WebSocket (desktop) and WebSocket (web), and recording a live source for export. The user's four decisions made. All six stages built 2026-12-17 and tried in the desktop app by the user; OSC on the web not yet tried in a browser. |
| [general-deep-zoom.md](general-deep-zoom.md) | Research since 2026-12-14; its branches merged 2026-12-16 (PR #197, with plan reuse, plan controls and video plans, now archived). Built: the ladder as a planner, colour and xaos planned, post-symmetry planned, plans carried past f32 by derived references, the ladder climbing in offsets to about 1e12. Left: colour beside offsets (step 4, item 5), arms and draws in carried plans, deep planning time, the walk under post-symmetry. |
| [resumable-orbits.md](resumable-orbits.md) | Built and merged 2026-12-10; the viewport left to try: expensive escape-time formulas (the other session's point vortices, four bodies) resumed across dispatches with per-pixel state, so no dispatch outruns the driver's watchdog; routed by a per-step cost estimate, so built-ins and cheap formulas keep the direct path untouched. |
| [size-study.md](size-study.md) | Measured 2026-11-11: build time, binary size, repository. The profile (fat LTO, one codegen unit) is the build-time lever, not the content; 547 variations as downloads would save ~10% of the web download; the repository's weight is binary history. Seven decisions. |
| [script-metadata.md](script-metadata.md) | Inventory 2026-12-05, all three repositories: every script metadata field, where it is declared, read and checked, where the two places disagree. Decided the same day: a `.rhai` file is the whole script (handle, title, description, authors in its `INFO`), parsed on upload by one purpose-built reader (no script language on the server) both this app and ffapi build; the Catalog overrides title, description and authors. Plan per repository, every question answered; this app's step built on branch `script-meta` (the reader crate, `meta` in the compile, `set_info`), ffapi's and ffbrowser's not started; bugs found listed per repository. |
| [angle-audit.md](angle-audit.md) | The angle audit's rest (2026-11-22): every variation parameter used as an angle classified by the units its shader reads, the clear-cut ones converted to degrees; what is left, a decision each. |

## Standing references

| Doc | What it is |
|---|---|
| [VARIATIONS_WIRE_FORMAT.md](VARIATIONS_WIRE_FORMAT.md) | The variation wire format shared with the API repository. |
| [api-catalog-spec.md](api-catalog-spec.md) | The engine catalog as built: what the API needs to summarise a saved config as the client does (`docs/generated/engine-catalog.json`, `src/catalog.rs`). |
| [macos-release-checklist.md](macos-release-checklist.md) | The macOS release procedure, called from [docs/RELEASE.md](../RELEASE.md). |
