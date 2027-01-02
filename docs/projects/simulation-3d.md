# 3D simulations

**Status 2027-01-01:** built, on branch `simulation-3d`; for 0.8.0. All
but Dendrite 3D of section 2.7, left for later with the other leftovers in
[BACKLOG.md](BACKLOG.md). How it works now is
[SIMULATION.md](../main/SIMULATION.md), *3D simulations*. What the user asked for: simulations that are three-dimensional,
not terrains over a flat one -- crystal growth first -- with the cameras,
the lights and the path tracing the other 3D views have, and able to hold
what `output/deposit-1` does by hand (a 3D electrodeposition packed into a
flat grid by its model and ray marched by its coloring). Imports of some
fractals need it too.

## 1. What is there already

- The path tracer (`escape/path_core`), the lit rig, materials, lights,
  skies, the denoiser and the render tiers (Lit / Path Traced / Auto) are
  shared by every 3D view: a new one supplies the WGSL that finds what a
  ray hits.
- `SimTerrain` is already wired into the viewport, exports, video,
  thumbnails, the live sessions, the camera (`ViewKind::SimTerrain`), fly
  mode, the Lighting panel and animation.
- The engine's seeding, agents, deposits, claims, field range, memory,
  layers, couplings, batching and watchdog pacing work on "a grid of
  cells" and ask little about its shape.

Missing: a grid with a depth, rules that read along it, and a renderer of
a volume. No blocker was found.

## 2. Design

### 2.1 The grid: slices side by side

A 3D grid of w x h x d cells lives in the same `Rgba32Float` texture array
as a flat one. Its d slices are laid side by side, as tiles, in one array
slice. A 3D texture could not be written in a browser pass at this format
with the same bindings, and would need a second copy of every pass; this
way everything in section 1's last item is unchanged, and the array's
slices stay what they are (layers, memory, scratch).

- `SimGrid` gets `depth` (1 is a flat grid, and is not written to files).
- The tile layout is a fixed function of (w, h, d), so a run is the same
  on any machine; random draws are keyed by the cell, not by its tile.
- Size: 128^3 takes 64 MB, 256^3 half a gigabyte, and 384^3 1.8 GB. The
  limits are the texture's side (8,192) and the 4 GiB budget there is.
- A 3D rule reads `sim_read3(c)`, which applies the boundary on all three
  axes; a flat rule's `sim_read(p)` reads in the cell's own slice.

### 2.2 The dimension belongs to the model

A model is flat or 3D (`ModelDef::volume`, `INFO.dimensions: 3`). There is
no switch: a rule written for eight neighbours has no meaning with
twenty-six. Choosing a 3D model gives the grid a depth and the camera a
home that sees the whole block; choosing a flat one takes them away. Every
layer of a simulation has the same dimension.

### 2.3 Lattices

Crystals need more than cubes. A 3D model names the lattices it can run
on, and the config picks one:

| Lattice | Neighbours | Cell |
|---|---|---|
| Cubic | 6 | cube |
| Hexagonal | 6 in the layer, 2 above and below | hexagonal prism |
| FCC (close packed, 3 layers) | 12 | rhombic dodecahedron |
| HCP (close packed, 2 layers) | 12 | trapezo-rhombic dodecahedron |

Cells keep integer coordinates; odd rows and layers are shifted when they
are placed. The neighbour tables are derived from the positions, not
typed, and a cell's faces when drawn are the same table.

### 2.4 Drawing

`sim/volume.rs`, a renderer beside the terrain's, under the same tiers:

- **Cells**: every solid cell its true shape, flat faces, sharp edges.
- **Smooth**: a surface through the field at a level, softened by a
  chosen amount.
- **Solid** is a channel at or above a level; the model says which, and
  both can be changed.
- **Cut away**: a half or a corner removed at a chosen depth, the cut
  face showing the cells inside: a crystal's growth rings.
- Colour: the model's coloring, or the layer stack, evaluated once a cell
  from its own state, as a terrain's is.
- Empty space is skipped by blocks of 8 cells.
- Lit: the light rig, shadow rays, occlusion. Path traced: the shared
  tracer with its materials, lights, sky and denoiser.

### 2.5 Config

`sim.grid.depth`, `sim.lattice`, and a `sim.volume` block (style, channel,
level, softness, the cut). The camera, tier, shadows, occlusion, haze and
path settings are the terrain's own fields (`sim.terrain`), so the camera
code, the panels and the animation paths serve both.

### 2.6 Rhai

A 3D model is `INFO.dimensions: 3` with the functions it knows taking a
third coordinate: `read(dx, dy, dz)`, `read_at`, `outside`, `deposit`,
`claim`, `claim_check`; `ctx.depth`, `ctx.middle`, and `ctx.cell` as a
`vec3`; and for lattices `near_count()`, `near(k)` (the state of neighbour
k), `near_cell(cell, k)`, `place(cell)` and `settle(place)`. A cell may be
given as a `vec3` or as three numbers. An agent's record holds a 3D place
and one number. `agent_count(p, w, h, d)`. Flat only, and refused in 3D
with a message: `init_at`, the pyramid, discs, the kernel table, scratch
and the measure pass.

### 2.7 Models

| Model | What it is |
|---|---|
| Crystal Deposition | Atoms wander in, stick, hop along the surface and settle: `output/deposit-1`'s model, from arXiv 2610.20361. No hops is DLA. |
| Snow Crystal 3D | The three-dimensional snow crystal of Gravner and Griffeath (2009): plates, columns, needles, stars. |
| Dendrite 3D (not built) | Solidification, the phase field: branches along the axes. |
| Gray-Scott 3D | Reaction-diffusion in a volume. |
| Cellular Automaton 3D | Born and survive counts over 6 or 26 neighbours, with states that fade. |

Each has a Rhai twin, as every built-in does.

### 2.8 A flat simulation stacked in time

Asked for 2027-01-01: each step of a flat simulation a layer, so the run
itself is the solid and Z is time. A spiral becomes a helix, an
elementary automaton's growth a cone, a Gray-Scott spot's division a
branching stem.

- It is a second source for the same renderer, which takes a block of
  cells and a lattice and does not ask where they came from. The flat rule
  is untouched: after every `every` steps (1 by default) its field is
  copied into the next layer of a **history**.
- The history holds the state, at half precision, not the colors, so the
  coloring, the level and the channel can be changed without running again.
- The run decides the picture, as everywhere: at step N the block holds
  the last `layers` captures, or, when the run is shorter, as many as there
  are. A longer run either **scrolls** (the newest layer on top, the oldest
  dropped) or **stops** when the block is full.
- It is a setting of a flat simulation's 3D view, beside Terrain: a choice
  of Flat, Terrain or Stack. Everything of section 2.4 applies: cells or
  smooth, cuts, lit and path traced.
- Memory: 8 bytes a cell, so 256 x 256 x 256 is 128 MB and
  512 x 512 x 256 half a gigabyte.

## 3. What a 3D simulation does not have

The flat picture's view; the field warp; the layer map; relief and terrain;
the distance matte; the structure tensor; upscaling filters; use as a
texture (a slice could serve, later). The panel does not offer them.

## 4. Stages

1. **Engine**: depth, tiles, the 3D prelude, lattices, agents in 3D.
   Everything flat unchanged, to the byte of its shader.
2. **Renderer**: Cells and Smooth, cuts, lit and path traced; exports.
3. **Config and interface**: paths, clamps, undo, panel, visibility,
   camera home, animation, thumbnails, the live sessions.
4. **Models**, with presets run and looked at.
5. **Rhai**: the language, the twins, `deposit-3d.rhai` as an ordinary 3D
   model.
6. **The stack**: a flat simulation's steps as layers (2.8).
7. **Docs and generated files**; browser limits; the governor.

## 5. Limits known at the start

- A dense grid: 384^3 or so is the most an 8,192 texture side and the
  memory budget take. Packing a growth model's cells into fewer bits
  would reach further, and is for later.
- Glass: the tracer has no refraction, so ice is drawn opaque.

## 6. Tests

- A 3D rule against the same rule on the CPU, at every boundary and on
  every lattice; the same run in batches of any size.
- Lattice tables: every neighbour mutual, at one distance, the right
  number.
- The renderer against a slow exact walk of the same cells.
- The flat simulations' shaders and pictures unchanged.
