# Fractal File Converter

A converter between the files fractal programs save -- flames,
escape-time, gradients -- through one hub model per family, with a
report of what each conversion loses. TypeScript, MIT, its own public
repository: **github.com/calibas/fractal-file-converter**, hosted on
fractalsforall.com. Planned here on 2026-12-20; since then the
converter's repository drives the project, and its `docs/DESIGN.md` is
the plan, the decisions and the open questions. This page lists only
what this repository owes it.

## What lives here

- **The variation table** the converter vendors as
  `vendor/variations.json`: every shipped variation's names, aliases,
  phase, features and parameters, with the `.flame` names JWildfire
  renamed (`variations::RENAMED_PARAMS`) and the `.flame` unit factors
  (`variations::XML_PARAM_SCALES`, which `flame_xml.rs` reads too).
  Written by `cargo run --release --bin export_converter_tables --
  ../fractal-file-converter/vendor` (`curated::converter_table`).
  Regenerate it with each release, and with any change to a variation's
  names, parameters or units.
- **The conformance corpus test**
  (`src/flame_xml/converter_corpus.rs`): this app's `.flame` and `.fae`
  readers checked against the hub models the converter expects for the
  files in its `corpus/`. It reads a checkout beside this one, or the
  corpus `FFC_CORPUS` names, and skips with neither. A change here that
  moves a picture fails it; so does one there.
- **Conventions the converter ports**, which must change on both sides
  together: `.flame` import and export (`flame_xml.rs`), the gamma
  threshold's curve (`flame_xml::gamma_threshold_from_apo`), and the
  `.fae` format (`config/fractal_config.rs`; the converter writes one
  version and is updated with each release of this app).

## Later, here

The language bridge (the converter's plan, phase 5) starts in this
repository: `src/lang` extracted into a crate of its own, then built as
a WASM module the converter loads for formula and variation code
(Rhai, UF, Fractint to and from WGSL, GLSL, HLSL, MSL, C, Java). Not
started.
