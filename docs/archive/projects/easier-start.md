# Easier to start

**Status 2026-12-30: done and merged** (PRs #207 to #212: the presets, the
names, the palettes, the start panel, previews off the window's thread, the
tooltips). Left, in [BACKLOG.md](../../projects/BACKLOG.md): tooltips on a
touch screen, and matplotlib's palettes. The user's aim: less
intimidating for somebody new, without taking any control away; show, do
not tell. Five parts, each its own branch: the names, the presets and
palettes, the start panel, the Catalog, the tooltips. Decisions are in
section 7.

## 1. What a new user meets today

- The picture is the first preset, Grand Julian, between two docks holding
  eight tabs of controls.
- A floating Help panel over it, four sentences and three links: the preset
  library, the Random Generator, tutorials on GitHub. No picture in it. On a
  phone it does not open at all.
- The Random Generator's Generate buttons sit under six sections of
  settings, and one of its roughly 35 controls has a tooltip.
- The word "library" leads to the Catalog ("From Preset Library...").

## 2. Names

**Built 2026-12-29** (merged, PR #208; the rules are in
[UI.md](../../main/UI.md), *What there is to make*). Two things settled while
building: an escape-time terrain is Escape-Time, not 3D Solid, being its
flat formula's picture raised; and Escape-Time and 3D Solid each keep
their own picture and look, so a switch there and back loses nothing.

What confuses, checked in the app's text:

| Seen | The trouble |
|---|---|
| **Escape Time** (the mode) | It holds three different things: escape-time formulas, fields, and 3D solids. A Menger sponge is under "Escape Time". |
| **Formula** (the Escape panel's picker) | Lists formulas, fields and solids. |
| **Solid** | Means a 3D shape, but the kind also holds Flame Attractor (Distance), which is flat, and "solid" is also a way to draw a 3D flame. |
| **Flame Attractor (Distance) / (Solid)** | Neither says that it draws *your* flame. Both are in the Catalog, under Escape-Time, Category Solid, where nobody would look. |
| **Fractal** | The Catalog's Fractals are saved pictures of every engine; the Fractal Browser holds batches and files. |
| **Preset, library, catalog** | "Preset Library" and "Palette Library" name what is the Catalog now. |
| colour / color | Both spellings in the interface (114 and 85 strings). |

Proposed: four things to make, in the same words everywhere (the mode
button, the start panel, the Catalog, the presets' categories):

| Name | Is | Today |
|---|---|---|
| **Flame** (2D, 3D) | the flame engine | unchanged |
| **Escape-Time** | Mandelbrot, Julia, fields: flat pictures from a formula | Escape Time, less its solids |
| **3D Solid** | Mandelbulb, Mandelbox, Menger, a flame as a solid | Escape Time, kind Solid |
| **Simulation** | reaction-diffusion, growth, automata | unchanged |

- **3D Solid is a choice in the interface, not a new engine.** The mode
  menu gains the entry; it sets the Escape mode with a solid chosen
  (`config::mode::choose`), and `RenderMode` and saved files do not change.
- The flame attractors become **Flame Shape (2D)**, under Escape-Time, and
  **Flame Shape (3D)**, under 3D Solid. Display names only.
- "Solid" for a 3D flame becomes **Surface**. "Library" goes from the menus.
  One spelling, American (the menus and panel names already use it).
- Registry names, file fields and script calls stay as they are. The
  display names are in the engine catalog, so `sync-api` follows.

## 3. Presets

All 84 rendered and looked at (contact sheets in `output/preset-review/`):

| Group | Now | Missing |
|---|---|---|
| 2D flames | 16, of which **6 are Moran sets** and 4 Chladni/cymatics | soft, wispy classic flames; symmetry; spirals; anything made with xaos or a final transform |
| 3D flames | 6, of which 2 are Halayka paths | **surfaces: nothing shows the 0.8.0 work**, no path-traced flame |
| Escape-time, flat | 12, of which 8 are flame attractors | **Mandelbrot, any Julia set, Burning Ship, Newton, Phoenix, Lyapunov: 1 of the 26 built-in formulas is used (Ducks)**; no deep zoom at all; no relief |
| 3D solids | 33: 8 KIFS, 5 Mandelbox, 4 Mandelbulb, 8 Bristorbrot and Quaternionbrot, 6 Halayka, 2 quaternion Julia | variety, not number; light and sky (one is path traced, Gold Mandelbulb) |
| Simulations | 17 | Lenia, Ising, Wolfram automata, the layered runs |
| Terrain | 2, both simulations | an escape-time terrain (Mandelbrot mountains) |

And across them: **40 of 84 use the Fire palette, 32 of them escape-time**,
which is why that part looks alike; most sit small on black; no preset uses
an effect.

**The material exists.** The formulas carry 53 recipes of their own and the
simulation models 82, checked when they were made: Seahorse Valley, Orbit
Trap, Normal Map Relief, Newton's Octic Star, Origami Relief. They are only
in a dropdown inside the panel, one formula at a time.

### The set chosen, 2026-12-29

The user's picks, with their own versions of Cup (3D), Chladni, Chladni Disc
and Flower and two new flames (Elliptic Splits, Gnarly): every 2D flame but
Chladni Blur and five of the six Morans; every 3D flame but Halayka's
Z^2 + C path; Ducks, Frothy Basin, Unity and Volterra-Lotka; the flame
attractors down to a couple, redone; the solids to about two of a family,
and the mostly red ones ("slabs of meat") recoloured.

**82 presets**: 17 flames (12 flat, 5 in 3D), 31 flat escape-time (25 of
them new, 2 flame attractors redone), 17 in 3D (15 solids, 12 with new
colours and lights, and 2 Mandelbrot terrains, new), 17 simulations as they
were. Twelve palettes were made for them; none of the escape-time ones use
Fire now. Left for later: more classic flames, surface flames, Lenia and Ising,
presets with effects, the starred flag.

The proposal it came from:

- **About 90 presets, chosen by a rule**: each is the best picture of one
  idea, no idea twice. At most two of a family (Moran 6 to 2, Bristorbrot and
  Quaternionbrot 8 to 3, Halayka 8 to 3, KIFS 8 to 4, flame attractors 8 to
  3). What leaves stays available: as the script's or solid's own recipes
  (the Catalog, section 5), never deleted.
- **To add, first list** (about 45): Mandelbrot whole; Seahorse Valley;
  two deep zooms (1e6 and past 1e30); a minibrot; Julia dragon, dendrite,
  San Marco, Siegel disc; Burning Ship and its antenna; Tricorn; Phoenix;
  Newton; Magnet; Lambda; Collatz; Markus-Lyapunov; Origami; a relief and an
  orbit trap; a Mandelbrot terrain, lit and path traced; ten classic flames
  chosen from screened random ones; four surface flames, two path traced;
  Lenia; Ising; a layered simulation; three with effects.
- **Starred presets** (about 16, a flag on the entry): the start panel's grid.
- Each checked at 1920x1080 and as a thumbnail, framed, on a palette chosen
  for it.
- Work split: I make candidates in batches as contact sheets, several for
  each idea; the user picks.

## 4. Palettes

**Built 2026-12-29** (PR #209;
[PALETTE_LIBRARY.md](../../main/PALETTE_LIBRARY.md)): 122 palettes in the
eight packs below, 149 on in all. What was settled while building:

- **Every one is our own**, the perceptual ones included
  (`scripts/make_palettes.py`), so decision 5 is not needed; matplotlib's
  can still be added beside them.
- **Seamless** is what a cyclic palette is called: a mark in the lists, a
  Category in the Catalog, first in the escape-time and simulation pickers.
- **Escape-time starts with Cobalt and Amber.** 3D Solid already starts as
  the Mandelbulb preset, with its palette; a solid picked elsewhere starts
  with Teal and Orange, a simulation with Harbor Night. Not a seamless one
  there: a model that colors by a value from 0 to 1 would have one color at
  both ends.
- **The Catalog's pictures are in the same palettes**, not Fire (the user,
  2026-12-29), so using one gives what it showed. A palette you chose stays.
- **A simulation starts at gamma 1**, in the app and from a script (the
  user, 2026-12-29): it was the flames' 4, which washed every palette out.
- The Apophysis packs are eight by colour. A name used again there is
  numbered (`gogh-2`), as it is online.

What was found and planned:

27 are on by default: 16 in the Starter Pack, 11 procedural. Another 701 are
in four Apophysis packs, off, nearly half of them (304) named
by number, like `040208-115`.

- **Six to eight new packs of 12 to 20, on by default, by look**: Classic
  Fractal, Perceptual (viridis and kin), Nature, Metals, Pastel, Neon,
  Duotone, Dark. About 120 palettes.
- **Cyclic is a property.** Escape-time and simulations repeat the palette, so
  one whose ends differ shows a seam. Marked where the ends meet; those
  engines' pickers list them first.
- **Escape-time and solids get a default of their own**, not Fire.
- The Apophysis packs stay, off, regrouped by dominant hue, their names kept.
- Sources: our own, or licensed for it (CC0 or similar), the licence recorded
  in the pack; nothing copied from another program's files.

## 5. The Catalog

It lists every built-in already: 647 variations, the formulas, fields,
solids, colourings, models and effects. Two things make it look otherwise:
the names (section 2), and what it leaves out.

**Built 2026-12-29** (PR #209): the presets of formulas, fields
and models, and the layered simulations, are entries
([CATALOG.md](../../main/CATALOG.md)). A formula's first preset is left out:
choosing the formula applies it. **The skies are left**: one lights a 3D
view only, so a click on one has nothing to do in most pictures.

- **The 135 recipes** become entries: under their formula or model, with a
  picture, and searchable ("seahorse" finds nothing today). A click loads
  the recipe, as the panel's dropdown does.
- **Solids** get their own family beside Escape-Time.
- Also listed as they are built in: the layered simulations, the skies.
- The "Preset Library" menu rows go; the Catalog opens on Fractals.

## 6. The start panel, and tooltips

### The start panel

**Built 2026-12-29** (branch `start-panel`;
[UI.md](../../main/UI.md), *The Start panel, and random pictures*). What was
settled while building:

- **The random flame has its own switch** in Settings (the user), apart from
  the panel's.
- **It floats over the picture** (the user), rather than docked beside Colors:
  covering some of the picture is fine.
- **The pictures are bundled**, one sheet of sixteen: a preset has no picture
  on the server.
- **Dive and Turn are animations**, not controls moved once: they show the
  Animation panel.
- **The checked list holds about 200** flames: of 300 screened, those
  measured as pictures, less nine refused by eye.

What was planned:

Help's first page becomes **Start**, and it is pictures:

```
+--------------------------------------------------+
|  [ Another random flame ]   [ Random anything ]  |
|                                                  |
|  Flames        [img] [img] [img] [img]   More... |
|  Escape-Time   [img] [img] [img] [img]   More... |
|  3D Solids     [img] [img] [img] [img]   More... |
|  Simulations   [img] [img] [img] [img]   More... |
|                                                  |
|  Change it:  [New colors] [Mutate] [Symmetry]    |
|  [ ] Show at start            Shortcuts  Guides  |
+--------------------------------------------------+
```

- **The first picture is a random flame**, a new one each start while the
  panel is on. A click on a picture loads it, one undo step; the panel stays
  open, so trying ten things is ten clicks.
- **"Change it" follows the picture**: a flame gets Mutate and Symmetry, a
  Mandelbrot gets Julia From Here and Dive, a solid gets Turn and Relight, a
  simulation gets New Seed. Each runs something that exists already, and the
  panels show what it changed: that is the lesson.
- **Random must not disappoint.** Of 24 flames from the shipped Basic Random
  script (seeds 1 to 24), 5 were specks or formless blur and several more
  were off-centre. So:
  - the first picture comes from a list of about 200 checked seeds (a script
    and a seed always give the same flame), so it costs nothing at start;
  - the button draws a small render first, scores it (share of the picture
    lit, spread, contrast), tries again up to a limit, and frames what it
    keeps. The Random Generator and batches can use the same check, as an
    option that is on.
- Pictures come from the server's previews or the bundled ones, never
  rendered at start.
- On a phone it is the first screen's sheet, two pictures wide.
- **The Random Generator**: Generate at the top, the six sections below it
  closed.
- **Nothing is hidden behind a "simple mode".** Panels keep every control;
  what changes is order, and what starts closed.

### Tooltips

**Status 2026-12-29: built** on the branch `tooltips`. Every tip in
`locales/en.yml` is 25 words or fewer and was read against its control; the
panels in the table below have theirs; a test holds the rule
([UI.md](../../main/UI.md), *Tooltips*). What differs from the plan:

- **No More link.** `docs/main` is written for developers, so a link there
  would tell a new user more, not less. A place for users to read is a
  question for later.
- **Each choice of a dropdown has its own tip** instead of one long tip for
  all of them. Most of the longest tips were lists of choices.
- **Two options of the Random Generator had never done anything**: Include
  Final Transform and Include 3D Variations. Both work now.
- The tips of the affine `b` and `c` had each other's meaning.
- **Every parameter's description too**, which the plan left out: 7,591 of
  them, over the variations, formulas, colorings, simulations, effects and
  the shipped Rhai files. 849 of the texts were too long or told history, up
  to 138 words; many of the rest only repeated their label. A choice parameter gives each
  choice its own line. They keep the same rule, with a test, and the online
  catalog shows them once it is synced.

What it was before, counted from the text: about 580 tips, half under 20 words, **90 over 40
words, 35 over 60, the longest 272** (relief's Field). The long ones are
Escape (34), Simulation (18), View (14) and the menus (10). Too few:

| Panel | Controls, about | Tooltips |
|---|---|---|
| Random Generator | 35 | 1 |
| Track Editor | 89 | 22 |
| Animation | 62 | 23 |
| Signal sources | 16 | 3 |
| Login, Save Online, Import/Export | 24 | 0 |

Some carry history ("Solids saved before 2026-10-19 load with this on",
"measured, a 0.4% zoom per step turned coral into a dot"). At least one is
wrong: the mode button says of Escape Time "Transforms do not apply", which
stopped being true with transformations and the flame attractors.

- **The rule**: what it does, then when to use it, in 25 words. No dates, no
  measurements, no inner workings. What is worth keeping past that goes in
  the docs.
- **A check** in the tests: the length, and words that mark history, over
  `locales/en.yml`, with a list of exceptions that only shrinks.
- **Each tip read against the code it describes**, a panel at a time, the
  worst first: Escape, Simulation, View, Random Generator, menus, then the
  rest. The other locales keep their old text for a changed key unless it is
  wrong, and then fall back to English.

## 7. Order, and decisions

Order: presets first (2026-12-29), then names, palettes with the Catalog's
recipes, then the start panel (it needs good pictures), and the
tooltips a panel at a time alongside.

1. **3D Solid as its own entry** in the mode menu and the Catalog: **yes**
   (2026-12-29).
2. **The names**: Flame Shape (2D / 3D), and Surface for a 3D flame's
   solid look: **yes** (2026-12-29).
3. **A random flame at every start: yes, with an option in the Settings
   panel** (2026-12-29).
4. **The preset rule** (one idea each, two of a family): **yes**, with the
   user's list of what stays (section 3).
5. **Perceptual palettes from matplotlib** (viridis, magma and kin, CC0): not
   needed, the pack is our own (2026-12-29); adding them stays the user's
   call.
