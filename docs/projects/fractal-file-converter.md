# Fractal File Converter

A converter between the files fractal programs save, flames and
escape-time alike, plus a later bridge between the languages their
formulas and variations are written in. It will live in its own public
repository under the MIT licence, written in TypeScript compiled to
plain JavaScript, and hosted on fractalsforall.com and GitHub. It was
planned here (2026-12-20) because the `.flame` logic it starts from is
this repository's. Code begins in a session here; the new repository's
sessions take over once the user has created it.

**Status:** decisions made 2026-12-20 (below). Phase 0 done the same
day; phase 1 begun in the converter's repository
(github.com/calibas/fractal-file-converter): the flame model, a tolerant
XML reader, `.flame` read and write, the loss report, the CLI and a first
page, 22 tests passing. Carried on there in its own sessions.

## Decided (2026-12-20)

1. **Name:** Fractal File Converter.
2. **Licence:** MIT.
3. **Language:** TypeScript.
4. **XML:** our own reader or a lightweight dependency, whichever copes
   with broken files. JWildfire's files often have errors, so the reader
   must be tolerant (*XML*, below).
5. **`.fae` versions:** the converter writes one version and is updated
   on a new release of this app.
6. **Jux:** an escape-time renderer, not supported at first.
7. **Site:** fractalsforall.com.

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
  conversion looks right is done in the programs themselves, and in this
  app's visual suite for `.fae`.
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
  - variations by canonical name, with their parameters, in three
    lists per transform (pre, normal, post), since Chaotica keeps
    chains of each (*Formats*, below);
  - the final transform;
  - the palette;
  - the camera: centre, scale, rotation, pitch, yaw, perspective, DoF;
  - tone settings: brightness, gamma, gamma threshold, vibrancy,
    highlight power, background;
  - per-format extras carried through untouched (below).
- **Escape model:**
  - the view: centre as exact decimal strings (deep zooms need more
    than doubles), magnification, rotation;
  - iterations and bailout;
  - a formula reference: a name, plus the library or code it came
    from, plus parameter values;
  - a colouring reference, the same way;
  - the gradient.
- **Gradient model:** colour stops or 256 indexed colours, and the curve
  forms some programs store (Chaotica's HSV curves). Gradients are a
  small third family because they are files of their own: UF `.ugr`,
  Fractint `.map`, this app's `.palette` and pack JSON, and the palettes
  inside flames.

The models are TypeScript interfaces over plain JSON-able objects. A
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
- Later, as the formats need them: each other program's variation
  names where they differ from the `.flame` names (Chaotica's
  `variation_name` is the flam3 name; IFSRenderer's transforms are its
  own, *Formats* below).

The table carries this repository's version and the contract's shape
fingerprint (`contract::generate()["shape"]`). The converter vendors it
in `vendor/`, and regenerating it is a deliberate step, as with the
contract here. It is regenerated with each release of this app, along
with the `.fae` version the converter writes (decision 5).

### One corpus both projects test against

Porting `flame_xml.rs` gives two implementations that can drift apart.
The converter's repository holds a **conformance corpus**:

- real files from each program;
- for each, the expected hub model (JSON);
- for each pair it should convert, the expected output.

The converter's tests run the whole corpus. This app gains a test that
reads the same corpus's `.flame` files from a sibling checkout when one
is present, skipping otherwise. It checks that this app's import agrees
with the expected hub model on the fields both hold. A divergence then
fails a test on one side or the other.

The corpus starts from:
- this repository's 37 `flame_xml.rs` tests and its two `.flame`
  fixtures (`tests/test_configs/`);
- the user's samples of Chaotica, IFSRenderer and IFStile files
  (`output/other_formats/`, 2026-12-20).

It grows with each format's samples, which have to come from users of
those programs. Several of the programs are proprietary and have no
public format documentation.

### TypeScript, compiled to plain JavaScript

- TypeScript, compiled by `tsc` to ES modules. The npm package and the
  page ship the compiled JavaScript with type declarations.
- No runtime dependencies if it can be helped. The one likely exception
  is XML (below).
- Tests: Node's built-in `node:test` over the compiled output, or a
  TypeScript-native runner if `node:test` proves awkward; no larger
  framework.
- Distribution: an npm package (library and CLI), and a static page on
  fractalsforall.com and GitHub Pages.
- Numbers: JS doubles. Apophysis and JWildfire write doubles; this app
  reads f32 into its model, so the corpus's expected models are compared
  against this app with tolerances, not equality.

The language bridge (phase 5) is the one part that is WASM, loaded only
by the pages and calls that use it. The core stays plain JavaScript and
works without it.

### XML

Three of the formats are XML: `.flame` (Apophysis, flam3, JWildfire,
Fractorium) and Chaotica's `.chaos`. JWildfire's files often have
errors, and a strict parser would refuse files their own programs open.
This app's import (quick-xml) has no recovery of its own today. So the
reader must, at least:

- accept unescaped `&` and `<` in attribute values;
- keep the first or last of duplicate attributes (whichever the
  programs do, to be checked against samples);
- read what it can of a truncated file and report the rest as lost;
- not depend on the browser's `DOMParser`, which Node lacks.

Whether this is our own reader (the formats use a narrow,
attribute-heavy subset of XML) or a small lenient dependency is decided
in phase 1 by running both against broken JWildfire files.

## Formats

What is known, and what needs samples. Nothing in the "needs" column
should be designed until real files are in hand.

| Program | Files | Family | Known | Needs |
|---|---|---|---|---|
| Apophysis 7X / flam3 | `.flame` (XML) | flame | All of it, from `flame_xml.rs` | — |
| JWildfire | `.flame` (`<flame>`, layered `<jwf-flame>`) | flame | The first layer and the extras `flame_xml.rs` reads | More layers; `<bgxform>`; JWF's custom formula variations; broken files |
| Fractal Art Editor | `.fae` (JSON, v8) | flame and escape | All of it (`src/config/fractal_config.rs`) | — (one version written, decision 5) |
| Chaotica | `.chaos` (XML); it also opens `.flame` | flame | One sample (below) | Post affine, final transform, colour modes, animation; the curve spline |
| IFSRenderer | `.ifsjson` (JSON) | flame (3D) | One sample (below); open source | The transforms' definitions; the palette's fourth channel |
| IFStile | `.aifs` (text, a language) | flame (affine) | One sample (below) | The language's documentation |
| Fractorium | `.flame` with extras | flame | It writes `.flame` | Samples, to list its extras |
| Ultra Fractal | `.upr` (parameters), `.ufm` / `.ucl` / `.uxf` (code), `.ugr` (gradients) | escape, gradient | The code languages (`src/lang`, UF to Rhai); `.upr` is not read here yet (BACKLOG, UF paused) | `.upr` and `.ugr` layout; samples |
| Fractint | `.par`, `.frm`, `.map` | escape, gradient | `.frm` (`src/lang`, Fractint dialect) | `.par` layout; samples |
| Mandelbulber | `.fract` (text settings) | escape (3D) | — | The settings' layout and its formula names (hundreds of built-ins) |
| Jux | ? | escape | — | Not at first (decision 6) |
| Others worth considering | Kalles Fraktaler `.kfr`, Mandelbulb3D `.m3p`, gradient files (`.gradient`, `.map`) | | | |

### Chaotica `.chaos` (from the sample)

- XML in which every value is a typed element with a `name`:
  `<real name="brightness">4</real>`, and likewise `int`, `bool`,
  `string`, `vec2`, `vec4`, `table` (with `<values>`). The root is
  `<world>` with `format_version` 2, then one `<IFS>`.
- **Imaging:** image size, AA level, brightness, background as a
  `vec4`, `flam3_gamma`, `flam3_vibrancy`, highlight power (with an
  on/off `bool`), `flam3_gamma_linear_threshold`, per-layer weights.
- **Camera:** `pos` (`vec2`), `rotate`, and `sensor_width`, the view's
  width in world units (so scale = image width / sensor width).
- **Iterators:** each has a `flam3_transform`, a `flam3_shader` and a
  `weights_selector`.
  - The transform's affine is given in **polar form**: x and y axis
    angles and lengths, plus an offset. It converts exactly to the
    six coefficients and back.
  - Variations come in **three lists**, `pre_transforms`, `transforms`
    and `post_transforms`, each holding any number of
    `flam3_variation`s. A variation's `variation_name` is the flam3
    name (`mobius`, `curl`), its weight and parameters the flam3
    attribute names (`curl_c1`); its own `name` is a display label
    ("Moebius inverse").
  - The shader holds `palette_index` (colour), `blend_speed` and
    `opacity`.
  - The weights selector holds `base_weight` and
    `per_iterator_weights`: the xaos row, by the other iterators' names.
- **Palette:** `colouring` holds three curves, hue, saturation and
  value, each as knots, values and back/forward tensions. Converting
  to 256 colours means evaluating the spline. Which spline that is (the
  tension parameters suggest Kochanek–Bartels) must be checked against
  Chaotica's output before it is trusted; until then the importer
  reports the palette as approximated.
- Not in the sample: a post affine, a final transform, animation
  curves, colour modes other than the palette.

### IFSRenderer `.ifsjson` (from the sample)

- JSON with a UTF-8 BOM, written by .NET (tuples as `Item1`/`Item2`).
- **Iterators:** each holds **one** transform, named and versioned
  (`"Transform": {"Item1": "Spherical", "Item2": "1.1"}`), with
  `RealParams` and `Vec3Params` by name. There is no weighted sum of
  variations within an iterator. Each also has `BaseWeight`,
  `ColorSpeed`, `ColorIndex`, `StartWeight`, `Opacity`, `Mix`, `Add`
  and `ShadingMode`.
- **Xaos:** a full matrix, `xaos` (a list of rows).
- **3D throughout:** the "Affine" transform has a 3D translate, scale
  and Euler rotation, and "Rotate Euler" and "Translate" are transforms
  of their own. This app's affines are 2D (3D structure comes from the
  variations; a true 3D affine is only proposed, in
  `docs/experimental/PROPOSAL-true-3d-affine.md`). So converting to a
  `.flame` or `.fae` maps what is planar and reports the rest as lost.
- **Camera:** a perspective camera: position, orientation quaternion,
  field of view, aperture, focus distance, depth of field, projection.
- **Palette:** 512 colours as `X, Y, Z, W`. The fourth channel's meaning
  must be read from IFSRenderer's source before the importer uses it.
- Tone settings `Brightness`, `Gamma`, `GammaThreshold`, `Vibrancy` and
  `FogEffect`, the background colour by name, the image resolution as
  a string, and an animation `Dopesheet`.
- The transforms are IFSRenderer's own plugin files (GLSL), so mapping
  them to this app's variations is a per-transform table. A transform
  with no equivalent could later come through the language bridge as a
  Rhai variation (phase 5).

### IFStile `.aifs` (from the sample)

- Not a settings file: a **small language** defining graph-directed IFS
  algebraically. One file is a library of many fractals:
  - `@G` begins a template, `@G2:G` one that inherits from `G`, and
    `@:G2` an instance of `G2` with its own values;
  - `$`-prefixed settings (`$dim`, `$subspace`, `$n`, `$a`);
  - matrix algebra: `g=$companion([2,-1])`, `g^-1`, `g^-2`, vectors as
    `[1,-1]`;
  - set equations such as `A=g^-1*(h0|h1)*A` and, for two sets,
    `A=g^-1*(h0*A|h1*B)`, `B=g^-1*(h2*A|h3*B)`.
- The equations are affine maps between sets. A flame with xaos can
  hold a graph-directed IFS: each map a transform, the set graph its
  xaos. So **import** of an instance is possible: evaluate its algebra to
  concrete maps, then write a flame of affine transforms with xaos.
- **Export** to `.aifs` would only make sense for purely affine flames,
  and could not recover the algebraic structure the language is for.
  Import-only, at least at first.
- Evaluating the language correctly needs its documentation. Nothing
  here is designed until that is in hand.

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

It runs to about 36k lines, the checker 3,100 of them. A pure-JS or
TypeScript copy would mean rewriting the parser, the checker's typing
(complex numbers, UF's implicit conversions) and the back ends, then
keeping two compilers in agreement. So the bridge is this code compiled
to WASM:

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

**Phase 0, here.** Done 2026-12-20:
1. This plan and its decisions.
2. `export_converter_tables` (this repository): `curated::converter_table`,
   the unit factors as data (`variations::XML_PARAM_SCALES`, read by
   `flame_xml.rs` too; its tests unchanged and passing), parameter
   values written as their shortest f32 form. 647 variations, 875 KB.
3. The new repository's skeleton: `package.json`, `tsconfig.json`
   (TypeScript 7, `node:test` over the compiled output), `src/`,
   `vendor/variations.json`, `corpus/` (the two fixtures and the three
   samples), `test/`, `page/`, the README, and this plan as
   `docs/DESIGN.md`.

**Phase 1, flames** (started here, carried on in the new repository):
1. The flame model, with extras. Done.
2. The XML reader: our own, tolerant (`src/xml.ts`), tested on made-up
   breakage (unescaped `&` and `<`, unquoted values, duplicates, stray
   end tags, a tag with no `>`, truncation). Still to do: try it on real
   broken JWildfire files, and fall back to a dependency only if it fails
   them.
3. `.flame` import (Apophysis, flam3, JWildfire's `<flame>` and the
   first layer of `<jwf-flame>`, both palette forms). Done; the relevant
   `flame_xml.rs` tests ported.
4. `.flame` export (Apophysis dialect, with the extras written back).
   Done.
5. `.fae` import and export, for flames: next. This is where
   `flame_xml.rs`'s mapping to Fractal Art Editor's own conventions
   (zoom = scale / 200, the gamma threshold's scale, the camera,
   `subflame_wf`'s hex payload) is ported.
6. The loss report. Done (lost, approximated, repaired, note).
7. The CLI and the page. First versions done.
8. This app's corpus test (sibling checkout, skips without one).

**Phase 2, gradients:** `.ugr`, `.map`, `.gradient`, this app's
`.palette` and pack JSON, the palettes inside flames, Chaotica's HSV
curves.

**Phase 3, more flame formats:** Chaotica `.chaos` (its sample is in
hand, the closest to `.flame`), then IFSRenderer `.ifsjson` (3D, its
transform table), Fractorium's extras, more of JWildfire's layers, and
IFStile import once its language is documented.

**Phase 4, escape-time:** the escape model; `.fae` escape configs; UF
`.upr`; Fractint `.par`; Mandelbulber `.fract`; the formula equivalence
table. Jux later (decision 6).

**Phase 5, the language bridge**, as above. Its first two steps (the
crate, the module) are this repository's work, done in a session here;
the module is then vendored into the converter.

## Open questions

- IFStile's language documentation, and IFSRenderer's transform
  definitions and palette channel (its source is public).
- Samples still to find: broken JWildfire files, Fractorium, Mandelbulber
  `.fract`, UF `.upr` and `.ugr`, Fractint `.par` and `.map`.
- The npm package's name (`fractal-file-converter` if free).
