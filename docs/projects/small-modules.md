# Small modules

**Status 2026-12-28: proposed, nothing built.** The user's aim: another
website, or a Python program, renders a flame or a Mandelbrot with **1 MB
or less, compressed**, and only the palettes, variations and configs it
uses; heavier things (a path-traced 3D terrain) download more. No formula,
palette or variation has to be packaged: the API can serve them.

Earlier research: [wasm-modules.md](../experimental/wasm-modules.md)
(2026-10-23) and [size-study.md](size-study.md) (2026-11-11). This plan
reopens one decision: on 2026-11-04 the single-engine modules were retired
("0.4 MB is a small price to avoid separate modules"), because each drew
configs that named another engine's variations wrong, without saying so.
Section 3 removes that reason.

## 1. Where it stands

Measured 2026-12-28, the 0.7.0 builds:

| Module | Raw | gzip | Brotli |
|---|---|---|---|
| Web app | 25.5 MB | 8.1 MB | 5.8 MB |
| `fae-render` (every engine, no editor) | 11.9 MB | 3.4 MB | 2.5 MB |
| `fae-script` | 7.0 MB | 2.0 MB | 1.6 MB |
| The retired flame module (2026-09-29), **all its variations inside** | 3.9 MB | **0.92 MB** | 0.70 MB |
| The retired escape module (no custom formulas) | 2.4 MB | 0.77 MB | 0.62 MB |
| The retired simulation module | 2.0 MB | 0.62 MB | 0.51 MB |
| Python's wheel | | 5.3 MB | |

So 1 MB is not a guess: a flame renderer has been under it. That was before
the formula language, scripts in a config, sessions and most of deep zoom.

**What fills `fae-render`** (today's code built with its function names;
each row compressed alone, so the rows do not add up to the module):

| Part | gzip | Needed by a plain flame |
|---|---|---|
| Rust's own generic code | 0.41 MB | some |
| The formula language and the Rhai engine | 0.42 MB | **no** |
| Variation twins (Rhai source) | 0.38 MB | **no** |
| Variation WGSL, 647 | 0.21 MB | only those used |
| Escape-time shaders and Rust | 0.31 MB | **no** |
| Core shaders | 0.16 MB | about a third |
| Reading JSON and configs | 0.21 MB | yes, could be leaner |
| `scene` (flames, and mostly the deep-zoom planners) | 0.14 MB | a small part |
| `renderer` + `gpu` | 0.09 MB | yes |
| Simulation shaders and Rust | 0.09 MB | **no** |
| Interface text, four languages | 0.07 MB | **no** |
| Presets | 0.03 MB | **no** |

Two of these are plain waste:
- **Shaders ship with their comments.** Without comments and indentation the
  core shaders go from 160 to 60 KB gzip, the escape ones from 166 to 67,
  the simulations' from 51 to 21, the variations' from 214 to 153: about
  **290 KB**, from the web app and Python too.
- **The render module carries the editor's text**, 72 KB.

And one thing it shows: **content is small, code is not.** All 647
variations are 153 KB stripped, a quarter of a kilobyte each; a preset is
0.6 KB. Leaving content out is right (a page needs four variations, not
647), but the megabyte is won in the code.

## 2. The targets

gzip, without content; a budget in `release.py check` fails a build past it:

| Module | Draws | Budget | Basis |
|---|---|---|---|
| `flame` | 2D and 3D flames, effects | 0.7 MB | 0.35 MB of code in the old module, plus shaders without comments; config code has grown |
| `escape` | Mandelbrot and kin, fields; shallow zoom | 0.7 MB | 0.47 MB of code in the old one |
| `simulation` | the grid models | 0.6 MB | 0.37 MB of code |
| `full` | everything, as `fae-render` today | 2.5 MB | 3.4 less the waste and the content |

These are estimates until step 2 measures one.

## 3. The design

**1. Every definition is data.** A variation is that already: the API serves
its WGSL, parameters and features, and the app registers what it downloads.
The same for escape formulas, colourings, simulation models, effects: one
`Definition` (kind, name, content hash, WGSL, parameters, features, what
libraries it calls). Today those are served as Rhai, which needs the compiler
(0.42 MB) to use. **Compiled definitions are what keeps the language out of
the small modules.**

**2. A pack: one file with a picture and everything it needs.** The config,
the definitions it names, its textures, and `needs`: the module and the
features it takes. Made by:
- the app: File, Export for the Web;
- the command line: `pack picture.fae`;
- the API: a pack for any public fractal's id.

A Rhai formula is compiled when the pack is made; the pack keeps the source
beside it, so a later version can compile it again. A palette is in the
config already. A flame's pack should come to a few KB.

**3. `needs(config)`, one function, and refusal.** It says which module and
which definitions a config takes, covering every use: a flame's variations,
the camera lens, an escape transformation, a solid's `vary`, a simulation's
warp, a texture made by a simulation. A module asked for what it lacks
**names it and draws nothing**. That was the 2026-11-04 trouble, and most of
those cases need another engine's *variations*, not its code; as data, they
work in any module.

**4. A small loader** (JavaScript, a few KB): give it a canvas and a pack; it
reads `needs`, downloads the one module, and draws.

```html
<script type="module">
  import { show } from "https://fractalsforall.com/embed/v1/fae.js";
  show(document.querySelector("canvas"), "my-flame.faepack");
</script>
```

Everything can be hosted on the site itself: the loader, one module, the
packs. The API is a convenience, not a dependency. (It already allows
anonymous reads from any site.)

**5. "Extra modules" are larger builds, not add-ons.** Two WASM modules
cannot share one GPU device through `wgpu`, so a terrain cannot be a second
module that draws into the first one's picture. The choices:
- **a. Builds by need**: the loader picks the smallest that can draw the
  pack: `flame`, `escape`, `simulation`, else `full`. Known technology.
- **b. One module cut into chunks** that share memory (`wasm-split`, which
  Dioxus uses). Exactly what was asked for, but the tool is young, all chunks
  must come from one build, and each engine has to be reached through one
  door. The current state of the tool is not yet tried with our build.
- **c. More of it as data**: the path tracer and the terrain are mostly
  shader text (the terrain's Rust is 14 KB). A module can hold the Rust and
  fetch the shaders when a picture asks.

Recommended: **a with c**, and b looked at again for the web app only.

**6. Python** runs the same modules: `pyfae` would hold the loader and fetch
modules and definitions into a cache, or take them from a folder when
offline. The engine's part goes from 5.3 MB to about 1. But the package
depends on `wasmtime` (22.6 MB installed) and `wgpu` (10.6 MB), so the whole
install stays above 30 MB; only a different design for Python changes that,
and none is proposed.

**7. The apps.** The desktop app keeps everything inside: it has to work
offline. The web app uses the same definitions, fetched on demand, with an
index of names, categories and descriptions so that the pickers list
everything; it saves about 0.6 MB of content and 0.2 of comments from 8.1.
Its other large parts are the editor, the fonts and the language, a later
project.

## 4. Steps

Each is useful by itself, and the plan can stop after any.

1. **The waste** (small): comments and indentation stripped from shaders when
   a release is built (kept in debug builds and in the tests, which read
   them); the interface text and the presets out of builds without the
   editor. About 0.4 MB off `fae-render`, 0.3 off the web app and Python.
2. **The spike** (decides the rest): a flame-only build, with no language, no
   twins, no planners and no other engine. Render ten configs from the visual
   suite through it; measure. **Go on if it is under 0.7 MB.** Also measured:
   every engine without the language, which might come near enough to 1 MB
   that separate engines are not worth having.
3. **Definitions as data**, for every kind, and `needs(config)` with the
   refusal. Tested against every config of the visual suite.
4. **Packs**: the format with its version, the command line, the app's
   export.
5. **The modules and the loader**, the budgets in the release check, a page
   of examples. **The gate: every config of the visual suite (about 375),
   packed, gives the picture the full engine gives, or a refusal that names
   what is missing.** Never a wrong picture.
6. **The API**: packs for public fractals; compiled definitions under their
   content hash, so they can be cached for good.
7. **Python** on the same modules.
8. **The web app** on fetched definitions.

What is hard: the code. The modules name each other freely (`config` reaches
into `scene`, `escape`, `sim` and `effects`; `scene` into `renderer`), and
the engine features that used to separate them were removed in November. Step
2 brings switches back for one build only; if it holds, step 5 makes them
real boundaries (separate crates), so that a new link between engines fails
the build instead of growing a module in silence.

What needs care:
- some definitions run on the CPU too: a simulation's kernel table, a
  custom formula's deep zoom. The pack bakes the result where the parameters
  are fixed; otherwise it needs `full`;
- a pack's WGSL is written against the shader around it, so a pack carries
  that interface's number, and the loader's address a version;
- live parameter changes on a page (a slider) work for a definition's own
  parameters, and not for its source.

## 5. Decisions

1. **1 MB of what**: gzip, or Brotli (about a quarter smaller, and what most
   CDNs send)? Recommended: gzip, so that any server meets it.
2. **Separate engine modules again**, given that a module now refuses what it
   cannot draw? Recommended: yes, if step 2 measures as expected.
3. **What the small flame module must do**: 3D, effects and animation are in
   the plan; deep zoom, surfaces with path tracing and scripts are not. Right
   line?
4. **Where a page gets its files**: from the site itself, the API, or both?
   Recommended: both, with self-hosting the documented way.
5. **The licence.** The engine is GPL-3, and many built-in variations are
   ported from Apophysis and JWildfire, which have licences of their own.
   What that asks of a site that embeds a module, and whether you want
   other terms for the small ones where they are yours to give, is worth
   settling (with somebody who knows licences) before anyone embeds them.
