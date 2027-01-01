# UI Architecture (egui_dock)

All UI is dockable panels built on egui + egui_dock. A panel can be
rearranged, detached, docked to any edge, or closed and reopened from
the Window menu. On small screens a compact layout replaces the menu
bar with a single menu button (see [Compact (mobile) UI](#compact-mobile-ui)).

**See also:**
- [ARCHITECTURE.md](../ARCHITECTURE.md) - system design and module organization
- [CAMERA.md](CAMERA.md) - the camera model behind the View panel and the input table below
- [CONFIG.md](CONFIG.md) - ConfigManager, undo/redo, `UpdateType`
- [I18N.md](I18N.md) - translations, the language picker, fonts
- [FRACTAL-BROWSER.md](FRACTAL-BROWSER.md) - the Fractal Browser panel
- [CATALOG.md](CATALOG.md) - the Catalog: every resource, to browse and use
- [PALETTE_LIBRARY.md](PALETTE_LIBRARY.md) - palette packs
- [ESCAPE.md](ESCAPE.md), [SIMULATION.md](SIMULATION.md), [TERRAIN.md](TERRAIN.md) - the two non-flame engines and the 3D terrain view
- [ANIMATION.md](ANIMATION.md) - the Animation panel and the Add/Edit Track window (signal sources included)
- [EFFECTS.md](EFFECTS.md), [FOCUSED-RENDERING.md](FOCUSED-RENDERING.md), [ONLINE.md](ONLINE.md), [EXPORT.md](EXPORT.md), [SCRIPTING-GUIDE.md](SCRIPTING-GUIDE.md)
- Design records: [ui-render-modes.md](../archive/projects/ui-render-modes.md)
  (the render-mode survey, decisions, and the bugs it found but did not
  fix), [mobile-ui-redesign.md](../archive/projects/mobile-ui-redesign.md),
  [dynamic-docking-refactor.md](../archive/projects/dynamic-docking-refactor.md),
  [camera-unification.md](../archive/3d-camera/camera-unification.md)

---

## Panels

`PanelType` in [src/ui/workspace.rs](../../src/ui/workspace.rs) defines
**31 panels**. Each renders from its own `src/ui/*.rs` file;
`src/ui/mod.rs` coordinates docking and returns cross-panel results to
the app through `UiResponse` (see [Cross-panel results](#cross-panel-results-uiresponse)).

| Group | Panels |
|---|---|
| The picture | Fractal Viewport (effectively always present) |
| The camera, every mode's | View (see [The View panel](#the-view-panel)) |
| The flame | Transforms, Triangle Editor, Variations, Xaos Editor, Subflames, Paths |
| The other engines | Escape, Hybrid Designer, Simulation, Textures |
| Appearance, shared by every engine | Colors, Palette Editor, Effects |
| Light, every 3D view's | Lighting (see [The Lighting panel](#the-lighting-panel)) |
| Rhai, every kind's | Rhai Editor (see [The Rhai Editor](#the-rhai-editor)) |
| Workflow | Catalog, Fractal Browser, History, Animation, Signals, Random Generator, Export, Config Import/Export, Rendering, Performance, Start, Keyboard Shortcuts, Account, Save Online |

**Every panel is drawn in every render mode**; one the mode does not
use says so at its top — see
[Render modes and the UI](#render-modes-and-the-ui). Do not add a
`matches!(render_mode, ...)` to a panel; add a case to
`src/ui/visibility.rs`.

### Workspace layouts

One workspace serves every mode
([one-workspace.md](../archive/projects/one-workspace.md)). `WorkspaceLayout`
(same file) holds seven presets:

| Layout | Left dock (tabs) | Right dock (tabs) | Other |
|---|---|---|---|
| Standard | Transforms, Escape, Simulation | Colors, View, Triangle Editor, Rendering, History | the default |
| Flames | Transforms | Colors, View, Triangle Editor, Rendering, History | |
| Escape-Time | Escape | Colors, View, Lighting, History | |
| Simulation | Simulation | Colors, View, Lighting, History | |
| Animation | Transforms, Escape, Simulation | Colors, View, Triangle Editor, Rendering, History | Animation docked below the viewport |
| Scripting | Rhai Editor | Catalog, Fractal Browser | |
| Compact | — | — | the viewport alone |

**No layout belongs to a mode.** Flames, Escape-Time and Simulation are
each engine's own arrangement, picked from the menu; a mode change never
applies one.

- **A mode change brings the mode's editor forward and closes nothing.**
  `render_mode::main_panel_for` names it (Transforms for 2D and 3D,
  Escape, Simulation), and `Workspace::show_main_panel` brings its tab
  to the front where it is; closed, it opens as a tab beside another
  mode's editor (in Escape-Time, Transforms joins Escape), or floating
  when none is open (Scripting). In Compact a flame mode opens nothing
  and the other two dock their editor.
- Window ▸ Workspace Layout offers Standard, Flames, Escape-Time,
  Simulation, Animation and Scripting. Window ▸ Reset Workspace rebuilds
  the layout that is up; the compact menu's Desktop View builds
  Standard; Window ▸ Mobile View applies Compact. A layout built
  anew brings the mode's editor forward on its next frame
  (`Workspace::take_needs_main_panel`), so a reset, or a boot, in Escape
  opens on the Escape tab.
- The layouts other than Standard and Compact re-add the Start panel as a
  floating window if it was open.
- A newly built layout raises the right dock to at least 260 points
  (`MIN_SIDE_DOCK_POINTS`) and the left to 325 (`MIN_LEFT_DOCK_POINTS`,
  room for Standard's three tab names) on its first frame, once, so a laptop
  window does not open on a clipped panel.

`Workspace::apply_layout` rebuilds from code; it is what Reset Workspace
and the Workspace Layout menu do. Nothing about the dock tree is
persisted, so a restart opens on the built-in layouts.

---

## Menu bar

[src/ui/menu_bar.rs](../../src/ui/menu_bar.rs) draws the desktop bar;
[src/ui/compact_menu.rs](../../src/ui/compact_menu.rs) draws the compact
equivalent. They share `MenuActions` / `MenuState`
([menu_context.rs](../../src/ui/menu_context.rs)): a menu sets a flag
or an `Option`, and `EguiLayer` ([src/ui/mod.rs](../../src/ui/mod.rs))
acts on it after the menus are drawn — a mode change directly, file
actions by folding them into the frame's `UiResponse`.

| Menu | Holds |
|---|---|
| File | New, Open, Save As (a curated item it uses is named, not carried: [CONFIG.md](CONFIG.md), *Writing*), Save As for Offline Use (keeps their sources), Export Flame XML, Presets (the Fractal Browser), Random Flame, Random Batch (the Random Generator), Save Online (the account's), Export PNG (the Export panel), Config Import/Export, Settings (the Settings panel), Quit |
| Edit | Undo, Redo |
| View | Reset View, Zoom In, Zoom Out — present in every mode (`Control::ViewNavigation`) — then Lighting (the Lighting panel; the compact View submenu has it too) |
| Rendering | First the viewport's **Render Scale** (100/75/50%), its **Upscaler** (Catmull-Rom, the default, bilinear, nearest, or FSR 1: AMD's edge-adaptive upscale and sharpening, `shaders/upscale_fsr.wgsl`) and **Render at Physical Pixels** (`SystemSettings::render_scale`, `upscaler`, `render_physical_pixels`, saved at once; `app/render_scale.rs`, `renderer::upscale`): the picture renders at that share of the viewport each side and is drawn up to the screen's pixels -- in Simulation too, where it changes only how the grid is shown, the grid being the config's (`Control::RenderScale`). With them **2x Antialiasing at Rest** for flames (`SystemSettings::flame_antialiasing`, off by default; [RENDERER.md](RENDERER.md), *2x antialiasing at rest*). Then the **Quality Governor** in every mode, a submenu of four: **Off** / Gentle / Balanced (the default) / Quick, each choice's tooltip saying how it responds (`SystemSettings::governor`; [RENDERER.md](RENDERER.md), *The frame-time governor*; Off, nothing is governed: the flame's batch, escape-time's antialiasing and render scale, a simulation's steps; a flame's render scale is never the governor's), and the **Target Frame Rate** it holds (`SystemSettings::target_rate`: the display's refresh, the video export's frame rate, or 24/30/60/120; `app/governor.rs`). Then Pause/Resume, Reset Accumulation, Iterations per Thread (128 to 4096), **Reset Orbits Each Dispatch** (the flame's `reset_orbits`, also in the Settings panel under Iterations per Thread; disabled and on where a variation needs it, its tooltip naming the variation), the Workgroups a frame dispatches while the governor is off, Reset to Defaults. Those configure the chaos game, so outside the flame modes the menu says so and their rows are disabled; it is always there, so nothing after it moves with the mode |
| Catalog | A row a family -- Fractals, Palettes, Variations, Escape-Time, 3D Solid, Simulation, Effects, Scripts -- opening the Catalog there (online or on this device is the panel's Source filter); the compact menu's Catalog submenu draws the same rows (`inventory::catalog_menu_rows`). The Catalog is not a Window row |
| Window | Reset Workspace, Mobile View, the panel rows, Workspace Layout |
| Help | Start, Keyboard Shortcuts, Report Bug, About |

**The render mode is a button in the bar itself**, after Help, outlined
as the Fly Mode button is and named by the current mode ("2D Flame ⏷").
Its menu lists the four modes built from `RenderMode::ALL`, the active
one selected, each with its hover description (`mode_label_key`,
`mode_tip_key`). There is no Mode menu. The compact menu's first row is
the same, "Mode: 2D Flame", a submenu of the four.

Right-aligned, when the window is at least 500 points wide, from the
right: the progress bar, the language picker (a globe menu; see
[I18N.md](I18N.md)), the connectivity and account status (the online account
only), and the Fly Mode button, which is greyed in a 2D view
(`MenuState::fly_available`, from `visibility::fly_mode`).

**The panel rows in both Window menus come from one table**,
`visibility::WINDOW_MENU`, in groups the desktop menu separates: Reset
Workspace and Mobile View; the picture (Performance, View, Colors &
Tone Mapping, Rendering, Lighting); the flame (Transforms, Triangle
Editor, Xaos, Paths, Subflames); escape-time (Escape, Hybrid Designer);
Simulation; effects and motion (Effects, Animation, Signals, Textures);
tools (Palette Editor, Rhai Editor, Fractal Browser, Random Generator);
Settings and Account; then Workspace Layout. The Undo/Redo History is
the Edit menu's, under Undo and Redo (both layouts). Every row opens its
panel in every mode; a panel the mode does not use shows its reason on
hover. The compact menu (below) keeps its own arrangement but takes its
labels from the shared table, and reaches every row of it in every mode
(a test). Add a panel row there, not in either menu.

### The progress bar

One bar for every rendering task
([src/ui/render_progress.rs](../../src/ui/render_progress.rs)). The app
picks the one task it reports each frame (`App::render_progress` in
[src/app/render_progress.rs](../../src/app/render_progress.rs)), in this
order:

| Task | The bar |
|---|---|
| A PNG or video export | Fills to the export's fraction. Its headline and detail are the hover text. The export takes the bar over, as it pauses the viewport's render |
| Animation playback | Sweeps: it runs without end in every mode |
| A path tracer (an escape solid or terrain; a simulation terrain while the run is at rest) | Fills by samples toward the target; grey once reached |
| Escape | Sweeps while the render refines (unsettled, interaction preview, texture in flight); full and grey once settled |
| Simulation | Fills to `step / Max Steps` while short of the cap; sweeps when running past it (or with no cap); full and grey when paused at the cap |
| Flame (2D / 3D) | Fills to `total_iterations / max_iterations`; grey when finished or paused |

It costs nothing it can avoid:
- It reads counters the frame loop already keeps, with no readback.
- It never requests a frame. Every state in which it sweeps is one in
  which the app is already redrawing.
- Its text is built only while the pointer is on it.

Two event-loop rules exist for it:
- **An export redraws at 10 Hz**, not at the display rate, so the bar
  does not compete with the export thread for the GPU.
- **A stale bar gets one more frame.** The UI is built before the
  frame's render runs, so the bar can show a frame-old state. When the
  state differs from what was drawn (`progress_drawn`), the loop draws
  once more and then sleeps.

The compact menu shows the same bar as a strip under its button, only
while something runs.

### After a lost GPU device

The desktop app survives a lost device (a driver reset) and does not draw
straight back into it ([crash-safe-rendering.md](../archive/projects/crash-safe-rendering.md),
`gpu::recovery`):
- **The viewport stops and asks.** A banner at the top of the viewport
  (`PanelViewer::gpu_hold_banner`): the GPU stopped while drawing this
  picture; **Render Again**, or **Undo** (the last edit, then render).
  Nothing is drawn until one is chosen, and a playing animation pauses.
- **A second loss within two minutes** stops everything automatic -- the
  viewport, previews, the animation -- and the banner's button is
  **Resume**.
- **A preview that was drawing** (the Catalog's, the Fractal Browser's) is
  drawn again by itself, after the others: at the next start if the app or
  the browser tab went down with it, else once two minutes have passed
  (`recovery::Standing`). Closing or reloading the page while one draws is
  not held against it (`forget_previews_on_page_hide`).
- **Two things stop a preview for good**: taking longer than two minutes
  (`renderer::PREVIEW_BUDGET`; a wait counts for ten seconds at most, so a
  computer's sleep is not slowness) and a third lost device
  (`recovery::MAX_LOSSES`). Its tile is a dark square crossed in red, and the
  Catalog's info pane says why under it, with **Try Again**. Another build of
  the app forgets both.
- **The interface's own pictures are made again.** A rebuilt GPU context has
  none of egui's textures, while their handles look as good as ever and draw
  nothing: whoever keeps one drops it when `gpu::device::rebuilds` moves
  (`RebuildWatch`).

---

## Render modes and the UI

There are four render modes — `RenderMode::{TwoD, ThreeD, Escape,
Simulation}` in [src/scene/transforms.rs](../../src/scene/transforms.rs)
— and they are peers, not a flame with two add-ons. `render_mode` lives
on `FractalConfig`, and the `flame`, `escape` and `sim` sub-configs all
exist at once, each preserved while inert, so switching modes and back
round-trips.

`RenderMode::ALL` is the enum in wire order, kept in step by an
exhaustive match and a length assertion. **Iterate it** rather than
listing four modes by hand.

### What there is to make

The interface offers **five things**, in the same words everywhere -- the
mode button, the banners' buttons, the Catalog, the presets' categories:
**2D Flame**, **3D Flame**, **Escape-Time**, **3D Solid** and
**Simulation** (`ui::render_mode::ModeChoice`, which names them by the
`mode.*` locale keys). Escape-Time and 3D Solid are one render mode and
one engine, told apart by the formula (`config::mode::EscapeSide`: a
solid's is `escape::ifs::formula_is_solid`; a terrain is its flat
formula's picture, so Escape-Time). Files, scripts, the API and the code
below the interface know `RenderMode` alone: a menu iterates
`ModeChoice::ALL`, anything about the engine `RenderMode::ALL`.

`ConfigManager::switch_escape(side)` changes between the two in one undo
step. **Each side keeps its own picture**: its escape block and its
engine-owned settings wait in `engine_settings` (`escape_flat`,
`escape_solid`; not saved, like the rest of the stash) and come back as
they were left. The first time, a solid is the bundled Mandelbulb preset
and a flat picture the engine's defaults. Picking a solid over a flat
formula in the Escape panel keeps the palette, as any formula does, and
stashes the flat picture for the menu's way back.

### Changing the mode

[src/config/mode.rs](../../src/config/mode.rs) is the only place that
writes `ConfigPath::RenderMode`, and a test
(`nothing_outside_this_module_writes_the_render_mode`) scans the source
tree to keep it that way. Whole-config load paths are exempt by name:
they carry a mode in from a file rather than switching. `ui::render_mode`
keeps what a mode means for the UI and calls into it.

The switch is not just a field write: **each engine owns its settings**
-- the palette and its settings, the tone map, the background, the
effects, the lighting rig (`config::mode::ENGINE_OWNED`). They work
differently for a flame, an escape-time picture and a simulation, so a
switch copies none of them. Leaving an engine stashes its settings in
the config (`FractalConfig::engine_settings`); entering one restores its
own, or, the first time, its defaults -- for escape-time and a
simulation a Linear tone map at the engine's calibration, since a
flame's Log mapping renders their unit-range image black. 2D and 3D
flames are one engine and share them. The switch is one whole-config
undo step, so undo and redo move the stash with the mode. The stash
lasts the session: a save holds only the engine shown (CONFIG.md, *A save
holds only what the picture uses*).

The mode button in the menu bar (desktop and compact), an unused panel's
Switch button, and the View panel's 2D/3D switch all go through
`ui::render_mode::switch_to` or `switch_render_mode`, and so
`ConfigManager::switch_mode` or `switch_escape`. A script sets the mode in the config it returns, with the tone map an
escape or simulation picture needs (`entry_tone_mapping`) rather than
the swap, which would undo what it set before (a palette); that config
loads as a whole.

Entering a lit 3D view (a solid formula, a terrain) the engine was not
showing sets **the 3D look** (`look_3d`: Linear, exposure 2, gamma 1,
saturation 1, no hue shift, an untouched rig at strength 1 and ambient
0) in the same undo entry. An engine restored as a lit view keeps the
look it was left with.

**Choosing something for an engine enters its mode; tweaking does not.**
`ConfigManager::choose(changes, description, mode)` makes the changes,
the mode, and what entering implies (the engines' settings swapped, the
3D look) one undo step, and what the choice set of an engine's settings
-- a preset's exposure -- wins over the entered engine's own;
`switch_mode` is `choose` with no changes, and `apply_with_look` is
`choose` in the current mode (a terrain switched on). `enter_snapshot`
does the same to a whole-config edit. Where the result draws the flame
and the flame is empty (a simulation's), it is given the first preset's
in the same step (`seed_flame`; [CONFIG.md](CONFIG.md)). The choices:

| Panel | Choices that enter the mode |
|---|---|
| Escape | the formula picker and the preset it lands on, Preset, the colouring pickers, Edit as Formula |
| Simulation | the model picker, its presets, Layered Presets, Rhai (Edit as Rhai, a model's or a colouring's) |
| Rhai Editor | Use as Formula, Use as Coloring, Use as Solid (Escape; a colouring is drawn over the escape formula the config has) |
| Hybrid Designer | Use, Use Preset (a structural edit of the hybrid in use re-applies it without entering) |
| Textures | picking a texture (Clear does not) |
| Random Generator | a generated flame loads with its own mode |

Also in that module:

- `main_panel_for(mode)` — the editor a mode brings forward (above).
- `keeps_escape_engine` / `keeps_sim_engine` — which engine's GPU state
  a mode needs resident (below).
- `space_runs_the_simulation` — the spacebar drives the simulation's
  transport in Simulation mode and the animation everywhere else.
- `ModeChoice`, `switch_to` — what there is to make (above).

The app compares the choice every frame (`last_mode_choice`), so a change
from the menu bar, a panel, a load, a script or an **undo** all bring the
mode's editor forward and release the engine left behind.

### What each mode makes available

[src/ui/visibility.rs](../../src/ui/visibility.rs) is the single
answer, and it is exhaustive on purpose: there is no `_` arm, so a new
panel or a new mode will not compile until someone decides what it
means.

```rust
pub enum PanelUse { Active, Inactive { reason: &'static str, enter: &'static [ModeChoice] } }
pub fn panel(p: PanelType, m: RenderMode, solid: Solid) -> PanelUse;
pub fn inactive_banner(ui, showing: ModeChoice, reason, enter) -> Option<ModeChoice>;
pub enum Vis { Show, Grey(&'static str), Hide }
pub fn control(c: Control, m: RenderMode, tone: ToneMapMode) -> Vis;
pub fn fly_mode(kind: ViewKind) -> Vis;
```

Each `&'static str` is a `visibility.*` locale key naming the
**reason**, so a user who goes looking for something learns why it does
nothing here instead of wondering whether it exists.

**Every panel is drawn in every mode, its controls editable**
([one-workspace.md](../archive/projects/one-workspace.md)). `panel` says whether
it acts on the picture; an `Inactive` one wears a banner at its top
(`PanelViewer::render_panel` draws `inactive_banner`): "Not used in
*mode* mode", the reason, and a Switch to *mode* button for each of
`enter`. What its controls set is kept for that mode, and a choice
in it enters the mode (`render_mode::choose`, above). The Window menus
show the reason on a row's hover. `Vis::Hide` and `Vis::Grey` are for
sections and controls inside a panel.

Panels the modes do not use (every other panel acts in every mode):

| Panel | Unused in | Its buttons lead to |
|---|---|---|
| Xaos Editor, Subflames, Paths | Escape, Simulation | 2D Flame, 3D Flame |
| Escape | 2D, 3D, Simulation | Escape-Time, 3D Solid |
| Simulation | 2D, 3D, Escape | Simulation |
| Textures | 2D, 3D, Simulation | Escape-Time |
| Hybrid Designer (Kalles Fraktaler-style hybrid formulas; [ESCAPE.md](ESCAPE.md#the-formula-language)) | 2D, 3D, Simulation | Escape-Time |
| Lighting (follows `Solid::of`, not the mode) | any view with no surface | 3D Flame and 3D Solid from 2D; 3D Solid from a flat escape-time picture; none from a simulation (the reason says to turn on a terrain) |

- **The transform editors act in every mode.** Escape mode D renders the
  flame's attractor as a distance field, and a simulation uses the
  flame's transforms as its per-layer warps when `sim.use_transforms` is
  on, so in both, editing a transform edits the picture. Elsewhere the
  panels prepare a flame before switching.
- **The Rhai Editor** (every Rhai kind -- escape-time formulas,
  colourings, solids and fields, variations, effects, simulation models
  and colourings, tracks, CPU scripts -- and Ultra Fractal's and
  Fractint's languages; [ESCAPE.md](ESCAPE.md#the-formula-language))
  acts in every mode: Use as Formula, Coloring or Solid enters Escape,
  and Use as Variation adds to the flame (in Escape, Use as Lens).
- **The Random Generator** acts in every mode: what it generates loads
  with its own flame mode.
- **Textures** go into an escape-time fractal and are made in Simulation
  mode (Save as texture), where the panel manages the library.
- **Everything else acts everywhere**, because both non-flame engines
  write an image in the flame accumulator's layout and go through the
  same density-effects → tonemap → colour-effects tail.
- **Fly mode** is a question about the camera, not the mode:
  `fly_mode(ViewKind)` offers it for every 3D view (a 3D flame, a solid,
  an escape terrain, a simulation terrain).

`Control` groups controls that share a fate rather than naming each
widget:

| Control | What it covers | 2D | 3D | Escape | Simulation |
|---|---|---|---|---|---|
| `ChaosGame` | pause, reset accumulation, max iterations, iterations per thread, burn-in, deterministic RNG, blend controls, the Rendering menu | Show | Show | Hide | Hide |
| `TonemapPresets` | the tone-map preset dropdown and Reset Colors | Show | Show | Hide | Hide |
| `SpatialFilter` | the spatial filter and blur edges | Show | Show | Hide | Hide |
| `DensityLevels` | the density levels section | Show | Show | Hide | Hide |
| `DeepZoom` | the Rendering panel's Deep Zoom section, the View panel's Focused Rendering switch | Show | Show | Hide | Hide |
| `ColorMode` | colour mode and what hangs off it | Show | Show | Hide | Hide |
| `FocusedRendering` | Focused Rendering and PathMap | Show | Grey | Hide | Hide |
| `OrbitCache` | escape's deep-zoom reference orbit cache | Hide | Hide | Show | Hide |
| `ViewNavigation` | drag, wheel, pinch, arrow keys, the View menu | Show | Show | Show | Show |
| `RenderScale` | the Rendering menu's render scale, upscaler and physical pixels | Show | Show | Show | Grey |
| `TonemapMode` | the tone-map mode selector | Show | Show | Grey | Grey |
| `LogOnlyTone` | gamma threshold, brightness, vibrancy, highlights | Show | Show | Grey | Grey |
| `AlphaBlendCurve` | alpha blend low/high | Show (Grey under Linear) | Show (Grey under Linear) | Grey | Grey |

`visibility::gated(ui, control, mode, tone, |ui| ...)` draws a widget
under that policy; tests pin each non-flame mode's exact set.

### Engine lifetimes

Both non-flame renderers are created lazily and are released when the
mode changes away from them (`App::release_inactive_engines`). The two
cases differ:

- The **escape** renderer rebuilds itself from the config, so returning
  costs only the re-render. It holds 16 bytes per pixel of
  supersampled area at minimum — about 506 MB for a 1080p viewport at
  4x antialiasing — which is why releasing it is worth doing.
- The **simulation** grid *is* its state, so returning restarts it from
  the seed at step 0.

### The timeline and the simulation grid

`sim.steps` means two things, and **whoever is driving decides which**.
To the transport it is Max Steps, a CAP: the run stops there once, and
`0` means uncapped. To the animation timeline it is a TARGET: the
picture at a given time is the state at that step count. The exporter
reads it the second way.

**The timeline owns the step count** when it is playing an animation
that has a `Sim.Steps` track, or when a target it committed has not
been reached yet (`App::timeline_owns_sim`). While it does:

- the grid is advanced toward the track's value, **budgeted** per
  display frame from the measured cost of a step
  (`SimRenderer::steps_in`), so a two-thousand-step jump is walked
  over a few frames rather than freezing the window — a scrub can ask
  for one on every slider event;
- Run / Pause / Step and the spacebar are inert, and the panel greys
  them. Run is *disengaged* when playback starts rather than merely
  ignored: left engaged it would resume the instant the timeline let
  go;
- playback is **paced by the grid**, as escape playback is by
  settling — the controller is held while the grid is short of the
  frame's target, then advanced by everything that elapsed. A heavy
  model plays slower rather than showing a lagging state, so what
  plays is what exports.

An animation with **no** step track leaves all of this alone: the
transport keeps working and the run keeps going underneath, so
animating a colouring parameter over a free-running simulation works.

**Going backwards.** The rule is not invertible, so reaching a lower
step count means reseeding and re-running. A falling target is
therefore HELD while the motion is continuous and applied only on a
discrete event — a scrubber release, a `Loop` wrap, or a `PingPong`
turnaround at t = 0 (`sim::timeline_target_applies`,
`app::animation_update::playback_motion`). Without the hold, dragging
left would restart the run on nearly every slider event, and ping-pong
would restart once per frame for half of every cycle.

So a track written 2000 → 0 plays in-app as a still of the highest
state reached, with the panel saying why and pointing at the
scrubber; **export renders every frame of it correctly**, because a
video frame is the state at its time whatever the direction. Both
rules are pure functions in [src/sim/mod.rs](../../src/sim/mod.rs)
with tests that need neither a GPU nor an `App`. The timeline itself is
in [ANIMATION.md](ANIMATION.md).

---

## The Start panel, and random pictures

`PanelType::Help` ([start.rs](../../src/ui/start.rs)), Help ▸ Start: the
app's first page, open at start unless **Show at start** is off
(`SystemSettings::show_help_on_startup`) -- a window over the picture's
lower left (`Workspace::open_start_panel`), and a phone's first sheet.

- **Another random flame**, **Random anything** (a random flame; or a preset
  or a built-in's entry, often in another palette, a simulation from another
  seed). Escape-time pictures and solids are looked at as flames are, for
  light and contrast; a simulation is not, being seconds to run.
- **Four rows of four pictures**, presets by name, each row's **More...**
  opening the Catalog on that category. A click loads the preset, one undo
  step, and the panel stays open. The pictures are bundled
  (`assets/start/pictures.jpg`), never rendered here;
  `the_start_pictures_are_current` fails when a preset shown has changed and
  names the test that makes them again.
- **Change it**, whose buttons follow the picture (`visibility::changes`):

| Button | On | Does |
|---|---|---|
| New Colors | everything | another palette that suits the kind of picture (`start::suits`: seamless for escape-time, its ends apart for a simulation, no black in a solid's) |
| Mutate | flames | the shipped Mutate script at a random seed |
| Symmetry | 2D flames | the flame's own symmetry, 2 to 8 times about the middle of the view |
| Julia From Here | an escape plane that has Julia sets | the Julia set of a place on the set's edge in the picture |
| Dive | an escape plane | centres the busiest place, then an animation: a thousand times in and back |
| Turn | 3D views | an animation: the camera once round |
| Relight | lit 3D views | another pair of lights |
| New Seed | simulations | the run from another seed |

  Each moves a control some panel has, which its tooltip names. Dive and
  Turn are ordinary animations in the Animation panel; one left as it was
  made goes when another picture is loaded (`App::end_start_animation`).

**The first picture is a random flame**, another each start: one of about
200 checked beforehand (`scene::start_flames`, `assets/start/flames.json`: a
shipped generator, a seed and a view), so it costs a script's run and
nothing on the GPU. **Begin with a random flame** in the Settings panel
turns it off (the first preset then). An edited generator gives other
flames at the same seeds: `the_checked_flames_are_current` fails and names
the test that makes the list again.

**A random flame after that is looked at first** (`app::start`,
`scene::screening`): rendered at 256 pixels, its view moved to hold it,
rendered again and measured -- how much of the frame is lit, the contrast,
how much of the light is in shapes, whether it ends in a straight line --
and another tried until one is a picture, or eight were and the best is
kept. About 70 ms a render on a GTX 1660; one candidate a frame, spawned on
the web. File ▸ Random Flame is the same.

**The Random Generator** has Generate at the top and its settings in six
closed sections below. **Skip poor ones**, on, looks at each flame the same
way, a batch's too; off, every flame is kept as it comes. A seed applies to
one flame as to a batch.

## The Settings panel

`PanelType::Preferences` ([preferences.rs](../../src/ui/preferences.rs)),
shown as **Settings** (File ▸ Settings, Window ▸ Settings, and the
compact menu's File ▸ Settings): the device's preferences that belong to
no other panel -- the **online account** (`SystemSettings::online_account`;
[ONLINE.md](ONLINE.md)), **Offer downloads in pickers**
(`picker_downloads`; [CATALOG.md](CATALOG.md)) and the **language** (the
desktop's globe menu does the same; on the compact layout this is the
only one; `menu_bar::choose_locale` is their one path). Last, the **GPU
Limits**: the share of its full budget each escape-time generator has on
this machine (Escape-time, Deep zoom, Solid path tracer: `Full` or
`1/8 of full`), always shown, with a **Reset** button its only control --
the app learns them ([ESCAPE.md](ESCAPE.md#chunking-and-the-gpu-watchdog),
*Circuit breakers*; `escape::gpu_limits`). The preferences are saved at once,
outside the undo history; never anything of the loaded config. A
preference with a panel of its own stays there (the chaos game's and the
display's in Rendering, the camera's in View, the export's in Export),
and the menus keep their actions, not their switches. Not the old
Settings panel, which became Rendering (`ui::settings`).

## Panel reference

Every panel renders from its own file. `PanelViewer::render_panel`
([panel_viewer.rs](../../src/ui/panel_viewer.rs)) is the dispatch, and
it is the authoritative list — the table below is a map, not a
contract.

| Panel | File | Notes |
|---|---|---|
| Fractal Viewport | `panel_viewer.rs` (`render_fractal_viewport`) | the picture and all viewport input |
| Transforms | [transforms.rs](../../src/ui/transforms.rs) | transform list, affine, variations; see [TRANSFORMS.md](TRANSFORMS.md) |
| Triangle Editor | [triangle_editor.rs](../../src/ui/triangle_editor.rs) | below |
| Xaos Editor | [xaos_editor.rs](../../src/ui/xaos_editor.rs) | |
| Subflames | [subflames.rs](../../src/ui/subflames.rs) | which flame the editors operate on |
| Paths | [paths_panel.rs](../../src/ui/paths_panel.rs) | Focused Rendering's plan as a tree of paths; see [FOCUSED-RENDERING.md](FOCUSED-RENDERING.md) |
| View | [view.rs](../../src/ui/view.rs), [view_controls.rs](../../src/ui/view_controls.rs) | below |
| Lighting | [lighting_panel.rs](../../src/ui/lighting_panel.rs) | below |
| Escape | [escape_panel.rs](../../src/ui/escape_panel.rs) | below |
| Simulation | [sim_panel.rs](../../src/ui/sim_panel.rs) | below |
| Textures | [textures_panel.rs](../../src/ui/textures_panel.rs) | below |
| Colors / Tone Mapping | [tone_mapping.rs](../../src/ui/tone_mapping.rs) | below; see [TONE-MAPPING.md](TONE-MAPPING.md), [COLOR.md](COLOR.md) |
| Palette Editor | [palette_editor.rs](../../src/ui/palette_editor.rs), [palette_generate.rs](../../src/ui/palette_generate.rs) | see [PALETTE_LIBRARY.md](PALETTE_LIBRARY.md) |
| Catalog | [inventory.rs](../../src/ui/inventory.rs), [inventory_view.rs](../../src/ui/inventory_view.rs), [palette_library.rs](../../src/ui/palette_library.rs) | see [CATALOG.md](CATALOG.md) |
| Effects | [effects_panel.rs](../../src/ui/effects_panel.rs) | see [EFFECTS.md](EFFECTS.md) |
| Rendering | [settings.rs](../../src/ui/settings.rs) | below |
| Settings | [preferences.rs](../../src/ui/preferences.rs) | below |
| Performance | [performance.rs](../../src/ui/performance.rs) | |
| History | [undo_history.rs](../../src/ui/undo_history.rs) | the undo/redo history |
| Animation | [animation_panel.rs](../../src/ui/animation_panel.rs), [track_editor.rs](../../src/ui/track_editor.rs), [signal_sources.rs](../../src/ui/signal_sources.rs) | signal tracks' sources (audio, live capture, waveforms, signal files) in the track editor; see [ANIMATION.md](ANIMATION.md) |
| Rhai Editor | [rhai_editor.rs](../../src/ui/rhai_editor.rs), [script_run.rs](../../src/ui/script_run.rs) | below |
| Fractal Browser | [fractal_browser.rs](../../src/ui/fractal_browser.rs) | see [FRACTAL-BROWSER.md](FRACTAL-BROWSER.md) |
| Random Generator | [random_generator.rs](../../src/ui/random_generator.rs) | below, with the Start panel; batches land in the Fractal Browser |
| Export | [export_panel.rs](../../src/ui/export_panel.rs) | below |
| Config Import/Export | [config_dialog.rs](../../src/ui/config_dialog.rs) | |
| Start | [start.rs](../../src/ui/start.rs) (`PanelType::Help`, the name saved layouts know) | below |
| Keyboard Shortcuts | [help.rs](../../src/ui/help.rs) | |
| Account, Save Online | [login_dialog.rs](../../src/ui/login_dialog.rs), [save_online_dialog.rs](../../src/ui/save_online_dialog.rs) | see [ONLINE.md](ONLINE.md) |

### Triangle Editor

Visual affine editing: each transform is drawn as a triangle whose
vertices are the affine basis (O, X, Y). The mouse mode is Auto (the
default), Move Points, Translate, Rotate or Scale. In **Auto** the part
grabbed decides, as in Apophysis: the origin translates the triangle, X
or Y moves that point, a side from O rotates about O, the side opposite
scales from O, each following the pointer; the part under the pointer
is drawn over in white (`part_at`: a vertex within 10 px, else a side
within 6), and the pointer says what a drag does: a hand over a vertex,
a circular arrow over a side from O (painted on egui's top layer in
place of the hidden cursor, as no OS cursor is one), two-headed arrows
across the far side (the nearest of the four resize cursors,
`resize_cursor_along`). O is drawn lighter than X and Y. The transform selector's **Auto** (also the default) lets
every triangle be grabbed: the one grabbed becomes the selected
transform, which the coordinates and buttons below edit, the active one
first where triangles overlap (`pick_part`), and the canvas fits every
triangle; a transform picked instead is the only one grabbable. A drag
converts screen space → fractal space → affine coefficients and writes
them back through `update_batch`. A drag is one **modify session**
(`ConfigManager::start_modify_transform`): the intermediate edits apply
silently and the release records one history entry, so a drag is one
undo for any pool member (normal, linked or final). A plane selector
offers XY, YZ and ZX (the JWildfire plane affines); the YZ and ZX planes
have no effect in 2D.

### View

See [The View panel](#the-view-panel).

### Lighting

See [The Lighting panel](#the-lighting-panel).

### Escape

The whole editing surface for escape-time mode, drawn in every mode:
outside Escape a choice in it (a formula, a preset, a colouring) enters
the mode. It holds the formula and its parameters (sliders
generated from the formula registry), presets, the Julia switch and
constant, the iteration cap and bailout, the coloring and its
parameters, and the sections Auto Contrast, Palette Mapping, Relief
Shading, Texture Layer, 3D Terrain, Reference orbit (engine) and
Diagnostics. A solid adds Surface Detail and **Distance**: its own
estimate, or its nearest pass to a trap, the trap's settings shown for
the trap chosen (`escape::trap::layout`, drawn by `ui::params`); a solid
with no orbit (a flame's, a Rhai solid without `dr`) says so instead. The view itself (centre, zoom, rotation) is the View
panel's. Every control writes an `Escape*` `ConfigPath`, so undo,
coalescing and animation tracks work unmodified. See
[ESCAPE.md](ESCAPE.md) and [TERRAIN.md](TERRAIN.md).

### Simulation

The same shape as the escape panel, plus a **transport**: Run, Pause,
Step and Reset, and the step counter, because a simulation is stateful
(in Simulation mode only: no run exists outside it, where a model or a
preset picked enters the mode).
Then the Model section (one list whose first entry is the model and the
rest its layers), Settings (the grid, Warp and more), Colouring, **3D
view** (Flat, Terrain or Stacked steps; for a 3D model, **Solid** in its
place: how its cells are packed and drawn, what of them is solid, and the
cut), Matte and Couplings, with parameter sliders generated from the
model and colouring registries, and Save as texture. See
[SIMULATION.md](SIMULATION.md).

### Textures

The simulation textures an escape-time config can use: the shipped
presets (`assets/textures/*.fae`) and the user's own, saved from
Simulation mode with Save as texture, each with a generated preview
(one at a time, off the window's thread: `gpu::background`). Picking one
writes it into the config as one undo step and, from another mode,
enters Escape with it; in Simulation the panel also manages the saved
list. The Overlay section sets how the texture is drawn over the
picture.

### Paths

Focused Rendering's plan drawn as a tree of *paths* (the words the plan
draws through), with trim, remove, solo and restore, plus the Focused
Rendering switch, its planner and completeness, which the Rendering
panel's Deep Zoom section shows too.
See [FOCUSED-RENDERING.md](FOCUSED-RENDERING.md).

### The Rhai Editor

The one editor of every Rhai kind and of Ultra Fractal and Fractint
formula files ([catalog.md](../archive/projects/catalog.md), phase 4). It edits
one open file, of either store (the formulas' `formulas/`, the scripts'
`scripts/`): its name, kind and an unsaved mark, the source with its
checks as it is typed, **Save**, **Revert**, **Show in Catalog** and
**Load...**; **Use** per kind and **Live** for what renders; **Run** for a
CPU script. **Load...** (also offered when nothing is open) opens a Rhai,
UF or Fractint file from disk, unsaved, and says what it is in the status
line -- a formula, colouring, variation, solid, field, effect, simulation
model or colouring, track, or a generator, modifier or library script, read
from its text as the header's kind is (`RhaiEditorPanel::open_kind`).
Save writes the open file; an unsaved buffer (a built-in's twin, a
converted entry, a shipped example, a file loaded from disk) becomes a new
file of the user's, never over one that is there. Choosing, creating,
renaming, deleting, loading into the store, exporting, the plug-in flag and
publishing are the Catalog's
([CATALOG.md](CATALOG.md)), whose **Edit** opens a file here; every
panel's Edit as Rhai (Escape, Transforms, Effects, Simulation, the
track editor) opens its copy here too. Edit as Rhai is a pencil (✏)
button, its name and what it does on hover (`ui::edit_as_rhai_button`);
in a menu, the pencil and the words. Saved layouts that name the old
Formula Editor or Scripts panel open it (serde aliases).

**Scripts run** in the Catalog's info pane, for the script selected, and
under the editor's Run, for the text being written -- one piece,
`script_run.rs`: declared parameters as sliders, the seed (which makes a
result reproducible), Generate or Apply, Batch or Mutate. A run only
produces a config (or a batch, which lands in the Fractal Browser's
Random tab); the app applies it as one undo step. Somebody else's script
runs restricted. See [SCRIPTING-GUIDE.md](SCRIPTING-GUIDE.md) and
[SCRIPTING.md](SCRIPTING.md).

### Export

PNG export: custom resolution, supersampling, transparency (with or
without background, premultiplied alpha) and stripping metadata. Video
export is the Animation panel's. See [EXPORT.md](EXPORT.md).

### Rendering

Almost everything here configures the chaos game — max iterations,
iterations per thread, burn-in, deterministic RNG, the blend controls,
pause and reset accumulation — so it is hidden outside the flame modes
(`Control::ChaosGame`). What remains everywhere is VSync and the frame
cap, which are `SystemSettings` device preferences rather than fractal
parameters. In Escape mode on desktop it also shows the deep-zoom
reference orbit cache (its disk budget and a Clear button,
`Control::OrbitCache`).

**Deep Zoom**, a collapsible section at the bottom, in the flame modes
(`Control::DeepZoom`): every deep-zoom setting in one place (it was the
View panel's section and the Rendering menu's Focused Rendering submenu
until 2026-12-16). The flame's, undoable: auto exposure (and the coverage
it measures), the Focused Rendering switch, the planner, how complete a
plan must be, and the status line (`paths_panel::focused_rendering`).
Then this computer's, saved at once (`SystemSettings::focused`): a wide
plan kept ahead of the view, how far beyond it, when it tightens, whether
the render gives way to planning, learned draw rates, the heaviest
sample, keeping the picture when a plan is replaced, and a video's frames
sharing plans with even grain through them.

### Colors

Four sections: tone mapping, tone curve, density levels, and colour &
appearance (colour mode, the palette dropdown, palette transforms).
Both non-flame engines go through this same tail, so most of it applies
to them — but the logarithmic branch never runs there, density levels
are suppressed in the frame loop, the spatial filter lives inside a
compute pass that is never dispatched, and the preset dropdown would set
a Log-calibrated look that renders a unit-range image black. `Control::*`
in `visibility.rs` encodes which is which.

---

## The View panel

One panel, in every mode ([camera-unification.md](../archive/3d-camera/camera-unification.md),
C5): [view.rs](../../src/ui/view.rs) lays it out by the shown camera's
`ViewKind`, from the shared widgets in
[view_controls.rs](../../src/ui/view_controls.rs). The camera model is
in [CAMERA.md](CAMERA.md).

| Section | Shown for | Holds |
|---|---|---|
| 💡 Lighting... | every 3D view | first, a button that opens the Lighting panel |
| Output Size | every view | the picture's size (`FractalConfig::image_size`, `ConfigPath::ImageWidth`/`ImageHeight`, undoable): what Export PNG and Export Animation render at. Presets (720p, 1080p, 1440p, 4K, 1:1, and **Current screen**: the screen's size in physical pixels, a browser's screen times its device pixel ratio, from `ui::ScreenSizes`) and a swap for portrait, each one history step. **Letterbox the viewport** (`SystemSettings::viewport_letterbox`, off by default, saved at once): the viewport shows the picture's shape, black bars beside or above it (`view_controls::letterbox_rect`), and renders, pans and zooms at that rect's size; the tab-bar cover goes black and stops steering, and fullscreen letterboxes alike. An active simulation letterboxes the same way to its grid's shape once the viewport is no longer the size its run began at (`view_controls::letterbox_shape`, `app/sim_lock.rs`; [SIMULATION.md](SIMULATION.md)) |
| Camera | 2D views, and a 3D flame's projected picture | zoom, centre (the escape centre as exact decimals), rotation, an arrow pad and Reset, through `camera::gesture` as the keys and the mouse are |
| 3D Camera | every 3D view | position, target, zoom or distance, pitch, yaw, bank, roll, field of view or perspective, Reset, and fly mode with its settings. A terrain shows its eye as a readout; a solid's eye is editable, and moving it moves the camera, target and all; a terrain's target has a lift |
| Camera Lens | an escape plane or solid | a variation used as a lens on the pixels or rays |
| Image | every escape view; a 2D simulation | escape: antialiasing (supersampling) and how the samples combine; simulation: the resolve filters (upscale, fit, downscale) and tiling a periodic field |
| Atmosphere, Depth of Field | every 3D view | fog, a flame's depth weighting, a terrain's far and haze; a flame's focus and blur or the path tracer's lens |
| Focused Rendering | flames (`Control::DeepZoom`) | the Off / Auto / Always switch alone (`paths_panel::focus_switch`): the same control as the Rendering panel's Deep Zoom section, where the rest is |
| Render Mode, Preserve Z, post symmetry | flames | the 2D/3D switch (through `switch_render_mode`), JWildfire's `preserve_z` (3D), post symmetry |

Angles show in degrees on a −180..180 slider that takes typed values
beyond (`view_controls::angle_slider`); the config stores radians.

---

## The Lighting panel

Every lit 3D view's light in one place (`PanelType::SolidLighting`, the
name saved layouts know; [lighting_panel.rs](../../src/ui/lighting_panel.rs);
[3d-look-and-tools.md](../archive/projects/3d-look-and-tools.md), P3). It was
the View panel's Lighting & Material section from camera-unification C5
until 2026-10-19, with a solid's shadows among the Escape panel's
formula parameters and a terrain's texture and lake in the Escape
panel. Available where `Solid::of` says the view draws a surface;
sections by the view:

| Section | Solid | Escape terrain | Simulation terrain | 3D flame |
|---|---|---|---|---|
| Rendering | render tier; samples, noise threshold, bounces, denoise (not Lit) | the same | the same | -- |
| Sky | HDRI sky (None, the bundled skies, Starfield) with Rotation, Horizon, Stars, Show as backdrop and its credit; else sky colour (the background, as in Colors), gradient and zenith, Studio light; Sky light (not Lit, unless the studio or a sky is on) | the same | the same | -- |
| Lights | Light 1 to 4: kind, colour, its settings, intensity | the same | the same | directional only |
| Shading | strength, ambient, occlusion strength and reach (not Path traced) | the same, the terrain's reach | the same, the terrain's reach | strength, ambient, SSAO strength and radius, normal smoothing, gap fill, even brightness |
| Shadows | Shadows, Shadow sharpness (formula parameters), Ray tolerance | the terrain's | the terrain's | shadow maps' strength |
| Material | diffuse, highlight and its size, gloss, roughness, glow | the same | the same | the same |
| Surface | -- | the surface texture; the lake's tint and roughness | -- | solid strength, surface thickness |

A 3D flame's panel opens on **Shading** (its strength turns the shade
pass on), then Lights, Shadows, Material, Surface. At Shading strength 0
every row still shows; Lights and Shadows say at their top that nothing
is lit until the strength is raised.

A solid's **Shadows, Shadow sharpness and Occlusion reach** stay formula
parameters in the file (`escape::ifs::LIGHTING_PARAMS`); the Escape panel
leaves them out of its list and says where they are. A plane's relief
keeps its texture in the Escape panel.

**An untouched rig** (`SolidShadingSettings::rig_untouched`) lights a
solid or a terrain with a default key light, not with its stored
values. The panel shows its rows from the start, with the values the
first change makes current, and says so: that change takes the rig over
(`render_mode::rig_taken_over`, the 3D look's own -- strength 1, ambient
0, a terrain's light 0 at the default sun) with it, in one undo step.
The coat and the glow are not the rig and leave it untouched. Until
2026-10-19 a change made the stored rig current at its strength of 0,
and the lit tier fell to the bare colours.

## Input Handling

One set of controls drives every camera. The gestures are pure
functions on the config in
[src/camera/gesture.rs](../../src/camera/gesture.rs) and
[src/camera/fly.rs](../../src/camera/fly.rs), each returning a
`CameraEdit` (the writes and their history entry) that the caller
applies; `gesture::view_kind` decides which camera they move. The model
behind them is in [CAMERA.md](CAMERA.md).

| | 2D view | 3D view | 3D, fly mode |
|---|---|---|---|
| Drag | pan | pan (a terrain: along the ground) | look (about the eye) |
| Ctrl+drag, right drag | rotate (grab and twist) | orbit the target (a turntable) | look |
| Wheel | zoom toward the cursor | dolly toward the cursor (a flame: its 2D zoom) | flying speed |
| Shift | finer steps | finer steps | sprint |
| W A S D Q E | -- | -- | fly (Q/E: screen up in FreeLook, world up in FPS) |
| Arrows, + / − | pan, zoom | pan, dolly | -- |
| One finger | pan | pan | look |
| Long press, then drag | rotate | orbit | look |
| Two fingers | pinch zoom, twist rotate, drag pan | pinch dolly, twist orbit, drag pan | -- |

- **The viewport** ([panel_viewer.rs](../../src/ui/panel_viewer.rs)):
  `view_drag` and `view_scroll` are the one input path, used by the
  viewport body and the tab-bar strip above it alike.
- **Touch**: `TouchTracker`, because egui's own multi-touch does not
  work on the web. A finger held still within 10 points for half a
  second is a **long press -- the touch's right button**: held, it reads
  the path in PathMap (as holding the right button does); dragged, it
  turns. Two fingers pinch to zoom, move to pan and twist to turn. The
  gestures are the controls: nothing is drawn on the viewport to tap (a
  Pan/Turn toggle at its bottom left was removed for 0.6).
- **Keys** ([src/app/input.rs](../../src/app/input.rs),
  `handle_keyboard`): arrows pan 5% of the view a press and + / −
  zoom by 1.5, through the same gestures; Ctrl/Cmd+Z and +Y undo and
  redo; Space plays the animation, or runs the grid in Simulation mode
  (`render_mode::space_runs_the_simulation`; inert while the timeline
  owns the step count); F toggles full screen; **F2 toggles fly mode**
  in any 3D view. Keys go to the app only when egui has not consumed
  them -- except a fly key's release, which always lets go, as does
  losing the window's focus.
- **History**: one entry name per gesture, all coalescing -- pan, zoom,
  rotate, orbit, and the fly camera's -- and Reset View as its own entry.
  During animation playback a gesture writes silently.
- **Path readback**: in PathMap mode only, holding the right button (or
  a long press) queries the path under the pointer.

---

## Compact (mobile) UI

The Compact layout is the viewport alone, with a menu button anchored
top right ([compact_menu.rs](../../src/ui/compact_menu.rs)). Design
record: [mobile-ui-redesign.md](../archive/projects/mobile-ui-redesign.md).

- **Entering it.** On first launch the app picks it when the window is
  under 600 logical points wide and saves that as
  `SystemSettings::compact_mode`; afterwards the saved value decides.
  Window ▸ Mobile View and the compact menu's Desktop View switch, and
  the switch is saved too.
- **The menu** holds the Mode, then File, View, Catalog and Window in
  the desktop bar's order, the transport, Undo, Redo, the account button
  (the online account), Start, and Desktop View. Kept short for a phone's
  screen (`visibility::COMPACT_VIEW_PANELS`, `compact_window_menu`,
  `compact_more`):
  - **View:** Reset View, then the desktop's picture group: View,
    Lighting, Colors & Tone Mapping, Rendering, Performance.
  - **Window:** the mode's panels -- a flame's Transforms, Triangle
    Editor, Xaos, Paths and Subflames; Escape's Escape, Hybrid Designer
    and Transforms; Simulation's Simulation, Textures and Transforms --
    then Effects, Animation and Signals, then the Undo/Redo History,
    then **More**: every other desktop Window row, in the desktop's
    groups (Settings is File's alone). Reset Accumulation is the
  Rendering panel's. File ▸ Settings opens the Settings panel, the
  compact layout's language picker.
- **The transport** follows Space (`render_mode::space_runs_the_simulation`):
  in Simulation, Run/Pause and Stop (pause and restart from the seed)
  drive the run -- unless the timeline owns the step count, when the
  animation's transport shows; elsewhere Play/Pause and Stop drive the
  animation, and show only when it has tracks. Stop rewinds a paused
  animation too.
- **Typing on a phone** (the web app on a touch device): a focused text
  field publishes its text and kind (`vkb_sync`), and `js/vkb.js` shows
  an HTML input above the canvas with the matching keyboard, then hands
  the text back (`web_text_agent.rs`). A number field that may be
  negative (no range, or one below zero) gets a **±** key: the phones'
  numeric keypads have no minus. A picker's search takes the focus on opening
  on the desktop; there it waits for a tap, or the keyboard would come up
  over the list (`picker::touch_keyboard`).
- **Panels open docked**, not floating (`Workspace::open_panel` →
  `open_compact_panel`): the first splits off the viewport (below it at
  0.55 in portrait, beside it at 0.60 in landscape) and later ones join
  it as tabs.
- **Touch sizing**: while compact, the style uses larger hit targets
  (interact size 40×28, wider button padding and item spacing) and
  always-visible scrollbars.

---

## Cross-panel results: UiResponse

Most controls write the config directly through `ConfigManager`, and
the GPU follows from that (next section). `UiResponse`
([src/ui/response.rs](../../src/ui/response.rs), about 70 fields) carries
what is not a config write: file and dialog requests, palette library
management, transform-pool structure edits and attachments, a generated
flame, script result or batch, a preset or online selection, undo and
redo requests, requests to open a panel, the simulation transport
(`sim_running`, `sim_step_once`, `sim_reseed`), animation seeks, and the
online actions.

`EguiLayer` builds it once a frame ([src/ui/mod.rs](../../src/ui/mod.rs)),
and `App::handle_ui_responses`
([src/app/ui_handlers.rs](../../src/app/ui_handlers.rs)) dispatches it
to a fixed sequence of handlers — config, transforms, attachments,
generated flames, palettes, files, subflames, undo/redo, panel
requests, preset selection, animation, word solo, online saves and
loads, and the variation, effect and script catalogs. Export requests
are handled in [src/app/mod.rs](../../src/app/mod.rs). The menus write
`MenuActions`, which `EguiLayer` turns into `UiResponse` fields or acts
on itself.

---

## State Management Integration

All parameter changes flow through `ConfigManager`
([src/config/manager.rs](../../src/config/manager.rs)); the full account
is [CONFIG.md](CONFIG.md).

```rust
// A single parameter
let update_type = config_manager.update_param(ConfigPath::Exposure, value.into())?;

// Several as one undo entry (triangle editor, colour pickers, mode switch)
config_manager.update_batch(changes, "history.action.some_edit".to_string())?;
```

- **Slider helpers** ([src/config/slider.rs](../../src/config/slider.rs)):
  the `ConfigSlider` builder (`ConfigSlider::new(manager, path, range,
  label).lazy(true).tooltip(..).show(ui)`) and the `ConfigSliderUi` /
  `LazyUndoUi` extension traits on `egui::Ui` (`ui.config_slider(..)`,
  `ui.config_drag_value(..)`, `ui.lazy_slider(..)`, `ui.lazy_drag(..)`).
  Each returns a `ConfigSliderResult` (`changed`, `should_capture`,
  `update_type`). Many panels call `update_param` directly instead.
- **What a change requires** is its `UpdateType`
  ([src/config/delta.rs](../../src/config/delta.rs)): `None`, `ViewOnly`,
  `ToneMappingOnly`, `ShadingOnly`, `ColorOnly`, `IterationReset`,
  `EscapeRerender`, `SimRerender`, `SimReseed`, ordered so
  `merge` keeps the stronger. The frame loop reads the accumulated
  `ConfigManager::get_pending_actions()` in
  [src/app/gpu_updates.rs](../../src/app/gpu_updates.rs).
- **Undo/redo**: delta-based, up to 500 entries; rapid changes to the
  same control coalesce into one entry (a 500 ms pause or a 3 s span
  starts a new one). Ctrl/Cmd+Z and Ctrl/Cmd+Y, Edit ▸ Undo/Redo, or the
  History panel.
- **Device preferences** (`SystemSettings`) go through
  `update_system_setting` and are not undoable.
- **Parameters** ([src/ui/params.rs](../../src/ui/params.rs)): every
  kind's -- a variation's (the Transforms panel, escape transformations,
  the lens), an effect's, an escape formula's, colouring's or layer's, a
  simulation model's or colouring's, a CPU script's -- are drawn by one
  renderer from their `params::ParamDef`s
  ([one-parameter-system.md](../archive/projects/one-parameter-system.md)):
  `control` per kind (every slider a `VkbSlider`; a choice a dropdown
  labelled on its left), and `list` for a parameter set with its
  layout's conditions and grids, through a `ParamStore` -- the config
  (`ConfigStore`, by a read and a path) or a script's run inputs
  (`LocalStore`). Drawing never edits a value (`Edits` clamping, `Never`
  for a free number), a drag's release commits its preview, and an edit
  that turns a grid on fills it in the same undo step.
- **Slow settings** ([src/ui/slow_controls.rs](../../src/ui/slow_controls.rs)).
  A slider takes its value from the pointer every frame, so a setting
  that slows the next frame overshoots when dragged: the frame after each
  change comes late, the pointer has moved on, and the value jumps. Such
  settings get one of two controls:
  - `whole_numbers`, a dropdown, for a range of at most sixteen whole
    numbers: Beam Width, the path tracer's bounces, the cyclic
    automaton's range, and a few variations' step counts;
  - `on_release`, which shows the value while dragged and commits it when
    the drag ends (a click, an arrow key or a typed number commits at
    once), for the rest: an IFS walk's depth, March Steps, the iteration
    cap, Lenia's and SmoothLife's radii, physarum's population, steps per
    frame, the grid's size, and the variations' iteration counts.

  What is slow is a parameter's own flag (`ParamDef::slow`;
  [one-parameter-system.md](../archive/projects/one-parameter-system.md)): a
  built-in's `.slow()`, a variation's `param!(slow ...)` (measured,
  `renderer::param_cost`), a simulation script's `INFO.slow`.

### Variation ordering

Panels list variations by category, then in registration order:
`registry.by_category(cat)` returns a category's variations in
registration order, and `registry.names()` is the whole registry in that
order ([src/variations/mod.rs](../../src/variations/mod.rs)). Never
iterate the registry's `HashMap`.

---

## Angles: the user sees degrees

**Every angle a user sees or types is in degrees**, whatever the config,
the shader or a foreign format stores. Storage keeps its own units (no
config or wire change to make a control read in degrees); the control
converts.

- **A parameter** (`params::ParamDef`, drawn by `ui::params`): stored in
  degrees, `Spec::angle` / `param!(... angle ...)` (the shader converts);
  stored in radians or turns, as Apophysis or JWildfire holds it,
  `Spec::radians` / `Spec::turns` (`param!(... radians ...)`,
  `unlimited_radians`, `turns`, ...; default and range as stored too).
  The control shows degrees, and the wire carries degrees as an `angle`
  (`params::AngleUnit`). A Rhai `PARAMS` entry says `type: "angle"`,
  `"radians"` or `"turns"`. Never a plain float for an angle.
- **A config setting**: the rotations and cameras stored in radians
  (`view_controls::angle_slider`), the escape lighting's angles, hue
  shift and post symmetry in degrees. **Animation targets**: the track
  editor shows every angle's keyframes in degrees whatever it is stored
  in (`track_editor::angle_unit_of_path`; a variation's parameter answers
  by its kind).
- **Scripts** read what the file stores (radians for config targets;
  SCRIPTING.md). A script's own `param_angle` is degrees.

What the variation audit left, a decision each, is in
[angle-audit.md](../projects/angle-audit.md).

## Tooltips

A tooltip says **what the control does, then when to use it, in 25 words or
fewer**, in plain words: no history, no measurements, nothing of how it works
inside. Those belong in the docs. `i18n::tests::tooltips_are_short_and_plain`
checks every tip in `locales/en.yml`; its list of exceptions is empty.

- **A list of choices gives each choice its own tip**, shown on that choice:
  `ui::choice(ui, selected, label, "group.name_tip")`, which shows none where
  the text is missing. The dropdown's own tip says only what is being chosen.
- A button whose label says it all (Cancel, Delete) needs none.
- A greyed control says why: `on_disabled_hover_text`.
- Write a tip from the code it describes, not from the old tip.

**A parameter's tip is its `ParamDef`'s hint**, under the same rule, for every
kind: variations, formulas, colorings, simulations, effects, tracks, and the
Rhai files in `assets/`. A choice parameter's hint may give each choice a line
of its own after the parameter's, starting with the label as the dropdown
shows it; that line is shown on that choice (`ParamDef::choice_hint`), and the
limit is a line's:

```
"What sets the color.\nAngle: The direction the orbit ends in.\nSize: How far it ends."
```

`hints_are_short_and_plain` and `the_rhai_files_hints_are_short_and_plain`
(`params::snapshot`) check them. A built-in's Rhai twin has the same text, word
for word, so change both.

## Common UI Modification Tasks

### Add a panel
1. Add a variant to `PanelType` ([workspace.rs](../../src/ui/workspace.rs)), a title arm in its `Display` impl, and a `default_size_for_panel` arm.
2. Add a case to `visibility::panel` — the match is exhaustive, so this is not optional — and add it to the test list `ALL_PANELS` (the count is asserted in `the_test_list_covers_every_panel`).
3. Add a row to `visibility::WINDOW_MENU` (the phone's More submenu picks it up; to `compact_window_menu` or `COMPACT_VIEW_PANELS` if it belongs on the phone's first level).
4. Add a dispatch arm in `PanelViewer::render_panel` ([panel_viewer.rs](../../src/ui/panel_viewer.rs)).
5. Add the `menu.window_*` and `panels.*` keys to `locales/en.yml`.

### Add a control that only some modes can use
1. Add a variant to `visibility::Control`, or reuse one that shares its fate.
2. Answer it in `visibility::control`, and add it to `ALL_CONTROLS` in the tests.
3. Wrap the widget in `visibility::gated(ui, Control::X, mode, tone, |ui| { ... })`, or check `control(...) != Vis::Hide` for a whole section.
4. Add the reason's key under `visibility.*` in `locales/en.yml`.

Do **not** write `matches!(config.render_mode, ...)` inside a panel.
That is what the policy module replaced, and scattered copies are how
the menus and the dispatcher came to disagree.

### Add a result another part of the app must act on
Most controls write straight through `config_manager.update_param` and
need nothing more. For anything else:

1. Add a field to `UiResponse` ([response.rs](../../src/ui/response.rs)) and its default.
2. Set it from the panel, through the `PanelContext` the panel renders with ([panel_viewer.rs](../../src/ui/panel_viewer.rs)) and `EguiLayer`'s collection of it in [src/ui/mod.rs](../../src/ui/mod.rs).
3. Handle it in one of the `handle_*` methods in [ui_handlers.rs](../../src/app/ui_handlers.rs).

### Add a keyboard shortcut
1. Add a case to `handle_keyboard()` in [src/app/input.rs](../../src/app/input.rs).
2. A key that moves the view goes through `camera::gesture` (as the
   arrows and + / − do), so it moves whichever camera is shown.
3. List it in the Keyboard Shortcuts panel ([help.rs](../../src/ui/help.rs)).

---

## Internationalization

Every label is a `t!("group.key")` lookup in `locales/*.yml`; English is
the reference and the fallback. The language picker is the globe menu
in the menu bar's right strip, and the Settings panel's Language. Translations, fonts and the locale tests
are in [I18N.md](I18N.md).
