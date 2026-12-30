# Fractal Browser

The Fractal Browser panel browses whole configs this session made or
opened -- a generated batch, the configs in a file -- as thumbnails or
as a list. **The online fractals are the Catalog's** too (its Online
place, [CATALOG.md](CATALOG.md); the tab bar's **Online...** shows them). Clicking one loads it as a
single undo entry ("Load Preset" in the History panel). **The presets
are the Catalog's** since 2026-11-16 ([CATALOG.md](CATALOG.md)): its
Fractals family draws them with this panel's gallery widget, a gallery a
category.

- Panel: `PanelType::FractalBrowser`, drawn by `FractalBrowserPanel`
  ([src/ui/fractal_browser.rs](../../src/ui/fractal_browser.rs)).
- Gallery widget: `FractalConfigGallery`
  ([src/ui/fractal_gallery.rs](../../src/ui/fractal_gallery.rs)), one per
  local tab (and in the Catalog one per preset category).
- Thumbnail cache: `ThumbnailCache`
  ([src/storage/thumbnail_cache.rs](../../src/storage/thumbnail_cache.rs)).
- Thumbnail render: [src/renderer/thumbnail.rs](../../src/renderer/thumbnail.rs).
- Presets: `PresetLibrary` ([src/scene/presets.rs](../../src/scene/presets.rs))
  loading [assets/presets.fae](../../assets/presets.fae) through
  [src/resources/presets.rs](../../src/resources/presets.rs).

**See also:** [UI.md](UI.md) (panels and layouts), [ONLINE.md](ONLINE.md)
(the online API), [CONFIG.md](CONFIG.md) (the `.fae` format).
Design record: [fractal-browser.md](../archive/projects/fractal-browser.md).

---

## Opening it

- **File ▸ Presets** opens the Catalog on Fractals, not this
  panel.
- **Window ▸ Fractal Browser**.
- The **Scripting** workspace docks it on the right.
- It opens by itself, on the right tab, when the Random Generator or a
  script's Batch or Mutate (the Catalog's info pane or the Rhai Editor's
  Run) produces a batch, or when File ▸ Open reads a file that
  holds more than one config (the first is loaded, the rest wait in the
  browser).

It is available in every render mode.

## Tabs

| Tab label | `BrowserTab` | What it holds |
|---|---|---|
| Random | `Batch` | The last batch from the Random Generator or a script's batch, until the next one replaces it. The label shows the count |
| Files | `Files` | The configs from one file: **Open File...** on the tab, a multi-config `.fae` or multi-flame `.flame` opened with File ▸ Open, or a multi-flame `.flame` from Import Apophysis. The label shows the count |

The code calls the second tab `Batch`; its label (`browser.tab_batch`)
is "Random".

### Files

**Open File...** opens a `.fae` picker (desktop: a native dialog;
web: the browser's file picker, which hands back the text). A file may
hold one config or a JSON array of them; `FractalConfig::from_json_multi`
reads either. A failed read or parse is shown in red above the gallery.

---

## The gallery

`FractalConfigGallery` holds a list of `GalleryItem`s (a config plus
its thumbnail hash) and draws:

- **A toolbar**: Grid / List, a **Search** field that filters by name
  (a case-insensitive substring of `config.flame.name`; the escape-time
  presets keep their names there too), and in Grid view a **Size** slider for
  the thumbnails, 64 to 256 points (default 128). Below 480 points of
  panel width the three are stacked rather than wrapped.
- **Grid view**: cards wrap to the panel width; a card shrinks to fit a
  panel narrower than the chosen size. A card shows the thumbnail (a
  grey placeholder until it exists) and the name, truncated to fit.
  Clicking a card loads it.
- **List view**: one collapsible row per config, with a **>** button
  that loads it, the name, and a summary line that depends on the
  engine (`list_summary`, `list_details`):

  | Mode | Summary | Expanded |
  |---|---|---|
  | 2D / 3D flame | `N transforms, mode, variations` (up to three variation names, or the first two and a count) | Zoom, Max Iterations, Color Mode |
  | Escape-time | `mode, formula, coloring` | Zoom as `2^zoom_log2`, Max Iterations |
  | Simulation | `mode, model, colouring` | Steps |

  Expanded, every row also shows a 64-point thumbnail.

## Thumbnails

### Rendering

A gallery's thumbnails are **previews**, real renders through the
unified render API (`renderer::render_preview_async`, a `RenderJob` into
`renderer::render`) at the gallery's size, cheaper than an export:

- 256 x 256 pixels (`PREVIEW_SIZE`, the largest the gallery shows and
  what the disk cache keeps);
- for a flame, 12.5 million iterations (`PREVIEW_ITERATIONS`: the
  512-pixel thumbnail's 50 million, scaled to the area, so the same
  density a pixel), 256 iterations per thread;
- every lit 3D view in the Lit tier -- a solid, an escape terrain, a
  simulation's terrain -- rather than path traced, which their default
  `Auto` tier gives an export (256 samples). So a preview of a
  path-traced picture shows its lit look;
- a simulation runs its whole step count: its picture is the run at that
  count.

Measured 2026-11-04 (GTX 1660 SUPER, a render with its shader compile),
the 512 thumbnail against the preview: 145 and 35 ms for Grand Julian,
189 and 46 ms for Quaternion Julia, 394 and 46 ms for KIFS Menger, and
108 and 106 ms for Gray-Scott Coral.

**The cards show at once.** A card without a preview is a placeholder,
and the line under the toolbar counts those still to make. Previews are
made one at a time, and only for the gallery drawn this frame
(`FractalConfigGallery::take_shown`): a card on screen first, in the
order drawn, then the rest of the gallery in its order (`next_missing`),
so a scroll finds them made. Closing the panel or switching its tab
stops them.

**Off the window's thread** ([src/gpu/background.rs](../../src/gpu/background.rs)).
`start_next_preview` hands the preview to `background::run` and keeps its
`Landing`; the picture is taken when the gallery is next drawn, which its
landing asks for.

- **Desktop**: a thread draws them, in turn, on a GPU device of its own, so
  the window waits neither for a render nor for a shader's compile. The
  device is made when first needed and dropped after 30 s without work.
  Their GPU work is submitted in short pieces
  (`RenderJob::shares_gpu`, `BESIDE_WINDOW_MS`), as the card is one and the
  window's frame waits behind each.
- **Web**: a future on the page's own device and thread, which gives the
  page its turn at every wait.

What somebody waits for goes first (`Order::First`): the Start panel's looks
at random pictures and Save Online's thumbnail. A gallery's preview in hand
is put off for them, and drawn again after. Textures have a thread of their
own (`Order::Texture`), as one can take minutes.

A lost device or a panic there costs the preview, not the app: it is counted
against the preview and drawn again later (`gpu::recovery`). What the engines
keep process-wide about a render in hand -- the escape engine's progress and
diagnostics, the calls in flight a lost device is blamed on -- exists twice,
the window's and the thread's (`background::Sided`).

Save Online uploads a thumbnail of its own, rendered at 512 pixels
(`render_thumbnail_async`, `THUMBNAIL_SIZE`, the size the API wants) by
the export's path, as a JPEG; on the desktop it is drawn there too, waited
for by the upload's thread.

### The disk cache (desktop)

| | |
|---|---|
| Key | FNV-1a 64-bit hash of the config's JSON, as 16 hex digits (`ThumbnailCache::config_hash`). FNV-1a rather than `DefaultHasher`, which is seeded randomly per run. Any change to a config is a new key, so a stale thumbnail is never shown |
| Format | `{hash}.jpg`: downscaled to 256 × 256 (Lanczos3, the largest size the gallery shows), RGB JPEG at quality 88 |
| Location | the platform cache directory for "Fractals for All / Fractal Art Editor", in `thumbnails/` (on Windows `%LOCALAPPDATA%\Fractals for All\Fractal Art Editor\cache\thumbnails\`) |
| Index | one for every gallery (`shared_thumbnail_cache`), built on first use by scanning the folder; a file with a 16-hex-digit name and any other extension (the old PNG cache) is deleted. A load that finds its file gone forgets it, so the gallery renders that thumbnail again |
| Size limit | 1000 files (`MAX_CACHE_SIZE`, about 25 MB), least recently used evicted first: a load sets the file's modified time |

The web build has no disk cache: thumbnails are rendered again every
session.

---

## Presets

[assets/presets.fae](../../assets/presets.fae) is a JSON array of
complete configs. `global_preset_library()` loads it once per run:

- **Desktop** reads the file at run time (so it can be edited without a
  rebuild) and falls back to the copy embedded at compile time
  (`resources::presets::PRESETS_JSON`) when the file cannot be read.
- **Web** uses the embedded copy.
- If the configs fail to parse, or the array is empty, the library holds
  a single "Default" preset (one transform, `linear`). On desktop a file
  that is present but malformed lands here too; it does not fall back to
  the embedded copy.

**The Catalog's Fractals have a tab per category** (`PresetCategory`,
`scene::presets`), each with its count and its own gallery, so opening it
makes one category's thumbnails, not all 82. A category with no presets
has no tab, and it opens on the first that has any. `PresetCategory::of` sorts by the camera a config's picture
is seen through (`camera::gesture::view_kind`): a flame by its render
mode; an escape config a 3D Solid when its formula is one -- a
built-in, or its own Rhai solid, told from the source because nothing
has compiled it when the browser sorts the presets -- and Escape-Time
otherwise, a terrain included; every simulation one category, terrains
too. They are the mode button's names ([UI.md](UI.md), *What there is to
make*).

The file holds 82 presets (0.8.0's set; how it was chosen is in
[easier-start.md](../archive/projects/easier-start.md)):

| Category | Count | Presets |
|---|---|---|
| 2D Flame | 12 | Grand Julian, Julian Disc, Plastic, Spherical3, Square Tile, Flower, Elliptic Splits, Gnarly; Chladni, Cymatics3D Slice, Chladni Disc; Moran: Triangle of Ferns (the level-dependent example variation) |
| 3D Flame | 5 | Cup (3D), JuliaN Bubble (3D), Bubbles (3D), Cymatics Water; Halayka Escape Paths: sin Z + C sin Z |
| Escape-Time | 33 | Mandelbrot, Mandelbrot Rays (a stripe layer), Mandelbrot Bubbles (Gaussian integers), Seahorse Valley, Seahorse Relief; Deep Zoom Seahorses (2^30), Spirals (2^46), Mini Mandelbrot (2^54.5); Julia Spirals, Galaxy, Dendrite, Douady Rabbit; Burning Ship, Tricorn, Phoenix, Spider, Magnet, Newton, McMullen Carpet, Sine Bouquet, Novaretti Lace, Lyapunov, Origami, Weierstrass Cloth, Lattes Whirlpool; Ducks; Frothy Basin, Unity, Volterra-Lotka (Fractint's, written in Rhai: each carries its formula; ESCAPE.md, *The formulas*); Heighway Dragon, Sierpinski Gasket (the Flame Shape, formula `ifs_flame`); Seahorse Ridge, Mandelbrot Island (terrains) |
| 3D Solid | 15 | Mandelbulb, Gold Mandelbulb; Mandelbox, Mandelbox Inverted; KIFS Menger, Tetrahedron, Icosahedral Flake; Quaternion Julia, Lacquered Julia; Halayka: exp(Z^2) + C, inv(sinh Z) + C inv(sinh Z); Bristorbrot, Bristorbrot Julia, (zz)z; Quaternionbrot, Quaternionbrot Cubed Julia (the last six Rhai solids) |
| Simulation | 17 | Gray-Scott Coral, Gray-Scott Mitosis, Brusselator Beans, Cahn-Hilliard Labyrinth, Cyclic Cellular Automaton, Hodgepodge Machine, FitzHugh-Nagumo Vortex, Oregonator Wave Trains, Lichtenberg Figure, Diffusion-Limited Aggregation, Snow Crystal, GG Snowflake, GG Snowflake (3D), Physarum Network, Abelian Sandpile, McCabe Multiscale Turing, Coral Terrain (most began as the visual suite's simulation configs, `tests/visual/configs/sim/`) |

Tests that measure a scene take it from
`resources::presets::presets_and_test_scenes`, whose own copies
(`tests/test_configs/ifs-solid-scenes.fae`) come first, so a preset can be
repainted without moving a measurement.

To add a preset, save the config (File ▸ Save As) and append its JSON
object to the array. The desktop app picks it up on the next launch;
the web build needs a rebuild to embed the new file.
