# Fractal Config Converter

A converter between the files fractal programs save, flames and
escape-time alike, plus a later bridge between the languages their
formulas and variations are written in. It will live in its own public
repository, mostly plain JavaScript, hosted on fractalsforall.org and
GitHub. Planned here (2026-12-20) because the `.flame` logic it starts
from is this repository's. Code begins in this session; the new
repository's sessions take over once it exists.

**Status:** plan; phase 0 is in progress. Decisions waiting on the user
are at the end.

## Name

"Fractal Config Converter" is the working name. Alternatives:

- **Fractal File Converter**: "config" is this app's word; the other
  programs say parameter file, flame or preset, and users say file.
- **Fractal Rosetta**: names the translation rather than the files, so
  it also fits the language bridge (phase 5).

The repository, the npm package and the page's title take the chosen
name. Until then this doc says "the converter".

## What it is for

- A file from any supported program converted to any other program of
  the same family: flames to flames, escape-time to escape-time,
  gradients to gradients.
- Every conversion comes with a **report of what was lost**: unmapped
  variations, dropped layers, settings the target has no place for,
  parameters approximated. A conversion that loses nothing says so.
- Runs in a browser page (drop a file, pick a target, download) and from
  Node (a CLI and a library), from one codebase.
- Later: formulas and variations converted between Rhai, UF, Fractint,
  WGSL, GLSL, HLSL, MSL, C and Java (phase 5).

Not goals:

- **Rendering.** It converts files; it never draws them. Checking that a
  conversion looks right is done in the programs themselves (and in this
  app's visual suite for `.fae`).
- **Converting between families.** There is no meaningful conversion
  from a flame to a Mandelbrot or back.
- **Running code.** The language bridge translates text; it executes
  nothing.

## Architecture

### A hub model per family

Each family has one neutral model. Each format has an importer to it
and an exporter from it. With N formats that is 2N pieces, not N².

- **Flame model:**
  - transforms: affine and post affine, weight, colour, colour speed,
    opacity, xaos row;
  - variations by canonical name, with their parameters;
  - the final transform;
  - the palette;
  - the camera: centre, scale, rotation, pitch, yaw, perspective, DoF;
  - tone settings: brightness, gamma, vibrancy, highlight power,
    background;
  - per-format extras carried through untouched (below).
- **Escape model:**
  - the view: centre as exact decimal strings (deep zooms need more
    than doubles), magnification, rotation;
  - iterations and bailout;
  - a formula reference: a name, plus the library or code it came
    from, plus parameter values;
  - a colouring reference, the same way;
  - the gradient.
- **Gradient model:** colour stops or 256 indexed colours. This is a
  small third family, because gradients are their own files: UF `.ugr`,
  Fractint `.map`, this app's `.palette` and pack JSON, and the palettes
  inside flames.

The models are plain JSON-able objects, documented with JSDoc. A
model's version is written in every model object, so a saved model
stays readable.

### Extras, so round trips keep what the hub cannot hold

A format's attributes the hub has no field for are kept in
`extras[format]`, as the importer read them. The exporter for the same
format writes them back. JWildfire to the hub and back to JWildfire
therefore keeps JWildfire-only attributes. JWildfire to Apophysis drops
them and lists them in the report.

### The data tables come from this repository

Most of the `.flame` work is data, not code (`src/flame_xml.rs`, 3,300
lines):

- the variation registry's 647 names and their foreign aliases
  (`VariationDef::aliases`);
- parameter names and JWildfire's renamed ones
  (`variations::RENAMED_PARAMS`, `jwf_param_name`);
- per-parameter unit conversions (`variation_param_from_xml` /
  `_to_xml`: radial_blur's angle ×180; the `*plot_wf` `preset_id` clamp);
- which variations are 2D, 3D, pre or post, and their defaults and
  ranges.

The converter reads these from a **generated table** this repository
writes. It does not keep its own hand-made copy. The API already gets
the full corpus this way (`export_variations_json`, several megabytes
because it carries the WGSL). The converter needs a lean cut of it.

A new binary here, `export_converter_tables`, writes:

- `variations.json`: name, aliases, display name, phase (normal, pre,
  post), 2D/3D, and parameters. Each parameter carries its name, its
  foreign names, type, default, range and unit conversion.
- The unit conversions move from code into the table, so the
  converter and this app read the same numbers. `flame_xml.rs` then
  reads them from the registry too, with no behaviour change; its
  tests hold that.

A stale table is the converter's problem to notice. The table carries
this repository's version and the contract's shape fingerprint
(`contract::generate()["shape"]`), and the converter's tests fail when
its copy is older than the one in its `vendor/` folder says it should
be. Regenerating is a deliberate step, as with the contract here.

### One corpus both projects test against

Porting `flame_xml.rs` to JS gives two implementations that can drift
apart. The converter's repository holds a **conformance corpus**:

- real files from each program;
- for each, the expected hub model (JSON);
- for each pair it should convert, the expected output.

The converter's tests run the whole corpus. This app gains a test that
reads the same corpus's `.flame` files from a sibling checkout when one
is present, skipping otherwise. It checks that this app's import agrees
with the expected hub model on the fields both hold. A divergence then
fails a test on one side or the other.

The corpus starts from this repository's 69 `flame_xml.rs` tests and
its two `.flame` fixtures (`tests/test_configs/`). It grows with every
format's sample files, which have to come from users of those programs;
several are proprietary and have no public format documentation.

### Plain JavaScript

- ES modules, JSDoc types checked by `tsc --checkJs` in the tests: type
  checking without a build step. The published files are the source
  files.
- No runtime dependencies if it can be helped. XML: a small reader of
  our own (the formats use a narrow, attribute-heavy subset), because
  the browser's `DOMParser` is missing in Node and a dependency is a
  supply-chain cost. If our reader runs into real-world mess (entities,
  CDATA, broken files that Apophysis wrote anyway), that decision is
  revisited.
- Tests: Node's built-in `node:test`, no framework.
- Distribution: an npm package (library and CLI), and a static page
  (one HTML file plus the modules) on fractalsforall.org and GitHub
  Pages.
- Numbers: JS doubles. Apophysis and JWildfire write doubles; this app
  reads f32 into its model, which the corpus's expected models must
  allow for when compared against this app (tolerances, not equality).

The language bridge (phase 5) is the one part that is WASM, loaded only
by the pages and calls that use it. The core stays plain JS and works
without it.

## Formats

What is known, and what needs samples. Nothing in the "needs" column
should be designed until real files are in hand.

| Program | Files | Family | Known | Needs |
|---|---|---|---|---|
| Apophysis 7X / flam3 | `.flame` (XML) | flame | All of it, from `flame_xml.rs` | — |
| JWildfire | `.flame` (`<flame>`, layered `<jwf-flame>`) | flame | The first layer and the extras `flame_xml.rs` reads | More layers; `<bgxform>`; JWF's custom formula variations |
| Fractal Art Editor | `.fae` (JSON, v8) | flame and escape | All of it (`src/config/fractal_config.rs`) | A schema the converter can track across versions (decision 5) |
| Chaotica | `.chaos`; it also opens `.flame` | flame | Its `.flame` extras, partly | The `.chaos` schema; samples |
| Fractorium | `.flame` with extras | flame | It writes `.flame` | Samples, to list its extras |
| IFSRenderer | its own save files | flame | Open source (GLSL transforms) | Its file format; samples |
| IFStile | ? | flame | — | What it saves; samples |
| Jux | ? | ? | — | Which program this is (decision 6) |
| Ultra Fractal | `.upr` (parameters), `.ufm` / `.ucl` / `.uxf` (code), `.ugr` (gradients) | escape, gradient | The code languages (`src/lang`, UF to Rhai); `.upr` is not read here yet (BACKLOG, UF paused) | `.upr` and `.ugr` layout; samples |
| Fractint | `.par`, `.frm`, `.map` | escape, gradient | `.frm` (`src/lang`, Fractint dialect) | `.par` layout; samples |
| Mandelbulber | `.fract` (text settings) | escape (3D) | — | The settings' layout and its formula names (hundreds of built-ins) |
| Others worth considering | Kalles Fraktaler `.kfr`, Mandelbulb3D `.m3p`, gradient files (`.gradient`, `.map`) | | | |

### What escape-time conversion can and cannot do

A flame file holds everything: the transforms are the picture. An
escape-time parameter file mostly **names** a formula that lives in a
library. Converting it is two jobs:

1. The view, iterations, gradient and colouring settings, which map
   like a flame's camera does.
2. The formula. Either
   - an **equivalence table**: Mandelbrot is Mandelbrot everywhere, and
     a Mandelbulber built-in may be a UF standard formula and an FAE
     built-in under three names, with parameters to map; or
   - the **formula's code converted**, where the target can carry code
     (UF, Fractint, this app's Rhai). That needs the language bridge
     (phase 5). UF to Rhai exists today in `src/lang/to_rhai.rs`.

Where neither applies (a UF formula into Mandelbulber, which loads no
user code), the conversion keeps the view and reports the formula as
unconvertible. It never substitutes a lookalike silently.

## The language bridge (phase 5)

`src/lang` is already one compiler:

```
Rhai (rhai crate's parser) --+
UF / Fractint (our parser) --+--> checker (types) --> IR --> WGSL
                                                       --> Rhai (to_rhai, from UF/Fractint)
```

It runs to about 36k lines, the checker 3,100 of them. A pure-JS copy
would mean rewriting the parser, the checker's typing (complex numbers,
UF's implicit conversions) and the back ends, then keeping two
compilers in agreement. So the bridge is this code compiled to WASM:

1. **Extract `src/lang` into a crate** (`crates/fae-lang`), as
   `crates/script-meta` was. It reaches into `params`, `escape`,
   `variations`, `scripted`, `script`, `config` and a few others (about
   100 references). Each is either moved into the crate, put behind a
   trait the app implements, or cut. The app keeps using the crate
   unchanged; the shader dumps and the Rhai twins' tests hold that.
2. **A WASM module** (wasm-bindgen, like the gallery modules) exposing
   `to_wgsl(source, kind)`, `to_rhai(source, dialect)` and diagnostics.
   Its size is measured before deciding anything; the 7 MB script
   module carries the whole engine, and this carries only the language.
3. **Exports to GLSL, HLSL and MSL through naga**, which already
   translates WGSL to all three (wgpu does it internally), is pure Rust
   and builds to WASM. Its output is correct but mechanical: whole
   modules, generated names. Hand-written back ends from our IR come
   later, only for a target people actually use.
4. **Exports to C and Java**: back ends from our IR, which is close to C
   already.
5. **Imports, for a recognised subset**: pure functions over floats,
   vectors and complex numbers, which is what variations and formulas
   are. The sources that matter match the programs above:
   - Java: JWildfire variations;
   - C: flam3 and Apophysis plugins;
   - GLSL: IFSRenderer transforms, Shadertoy;
   - OpenCL C: Mandelbulber.

   Arbitrary code (pointers, classes, library calls) is refused with a
   diagnostic, not approximated. naga reads GLSL, but its IR to readable
   Rhai would be new work; each import is its own step, chosen when we
   get there.

## Order of work

**Phase 0, here** (this session):
1. This plan, and the decisions below.
2. `export_converter_tables` (this repository), with the unit
   conversions moved from `flame_xml.rs` into the registry's data and
   `flame_xml.rs` reading them from there. Its tests and the visual
   suite's `.flame` imports hold the behaviour.
3. The new repository's skeleton (local until the user creates it on
   GitHub): `package.json`, `src/`, `vendor/` (the generated tables),
   `corpus/`, `test/`, the page, the README, this plan copied as its
   design doc.

**Phase 1, flames** (started here, carried on in the new repository):
1. The flame model, with extras.
2. `.flame` import (Apophysis, flam3, JWildfire's `<flame>` and the
   first layer of `<jwf-flame>`), ported from `flame_xml.rs` with its
   tests as the first corpus.
3. `.flame` export (Apophysis dialect, with JWildfire's extras from
   `extras`).
4. `.fae` import and export, for flames.
5. The loss report.
6. The CLI and the page.
7. This app's corpus test (sibling checkout, skips without one).

**Phase 2, gradients:** `.ugr`, `.map`, `.gradient`, this app's
`.palette` and pack JSON, and the palettes inside flames.

**Phase 3, more flame formats** as samples arrive: Chaotica, Fractorium,
IFSRenderer, IFStile, more of JWildfire's layers.

**Phase 4, escape-time:** the escape model; `.fae` escape configs; UF
`.upr`; Fractint `.par`; Mandelbulber `.fract`; the formula equivalence
table.

**Phase 5, the language bridge**, as above. Its first two steps (the
crate, the module) are this repository's work, done in a session here;
the module is then vendored into the converter.

## Decisions waiting on the user

1. **The name** (above). The repository and package wait on it.
2. **Licence.** This app is GPL-3.0. The converter could match it, or
   take a permissive licence (MIT, Apache-2.0) for wider adoption by
   other programs. The code ported from here is the user's own, so
   either is open; the tables of variation and parameter names are
   facts about other programs' files.
3. **Plain JS with JSDoc, or TypeScript.** The plan assumes JSDoc (no
   build step, the published files are the source). TypeScript would
   mean a build step, which "pure JavaScript" suggests avoiding.
4. **Our own XML reader, or a dependency.** The plan assumes our own.
5. **How the converter tracks `.fae` versions.** Either it writes one
   version and this app migrates on load (simple, but reading a newer
   `.fae` needs a converter update), or this repository publishes a
   generated schema the converter vendors with the variation tables.
6. **Which program "Jux" is**, and sample files for Chaotica,
   IFSRenderer, IFStile, Mandelbulber, UF `.upr` and Fractint `.par`.
7. **Which site.** The editor and API live on fractalsforall.com; the
   converter is planned for fractalsforall.org. A separate domain, or
   a path on the existing site?
