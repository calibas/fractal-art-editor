# Exact 32-bit parameters (and the exact integer plane)

> **Archived 2026-12-16** -- finished: merged (branch `exact-u32-parameters`), for 0.7.0. Reference: [VARIATIONS.md](../../main/VARIATIONS.md) and [UI.md](../../main/UI.md) (*Parameters*).

**Status 2026-12-12:** built on branch `exact-u32-parameters`, for 0.7.0
([v0.7.0-release.md](../../projects/v0.7.0-release.md)): `u32` and `i32`, for every
script kind (the user, 2026-12-12: "If we're fully supporting Rhai
scripts, wouldn't it make sense to support i32 and u32 for all script
types?"); how it was built: section 6.
From the engine-work handoff's B1 and B3
([engine-work-plan.md](engine-work-plan.md) §3.4;
[ENGINE_WORK.md](ENGINE_WORK.md)). Size: small to medium,
mostly the parameter system and one control.

## 1. The need

An escape formula's parameter is rounded past 2^24, so a 32-bit constant
that must be a control (an XTEA key word, a ChaCha constant, a plane's
origin) cannot be one. The cipher formulas split each into `hi` / `lo`
16-bit parameters and rebuild it in the script (`w32(hi, lo)`).

What is already exact, and needs nothing:
- a literal in the source (`0x846ca68b` is its 32-bit pattern);
- the interpreter and deep zoom's reference orbit, which hold a
  parameter as f64;
- `u32` state, and `float_bits` / `bits_float` (engine-work B2).

Where the 24 bits are lost: the config stores parameters as f32
(`EscapeConfig::formula_params`, a `BTreeMap<String, f32>`, 394
references), and the GPU uploads each as an f32 slot.

## 2. The route: one parameter, two exact halves

As a complex parameter is one control held as two entries (`name.re`,
`name.im`) in two GPU slots, a `u32` parameter is one control held as
two 16-bit halves:

- **Stored** as `name.hi` and `name.lo`, each an integer 0-65535, which
  f32 holds exactly: the config's format, its migration, the JSON and
  the wire format stay as they are.
- **Read on the GPU** as `(u32(hi) << 16u) | u32(lo)`: two small whole
  floats, exact on every platform (Metal's fast-math included). Two of
  the 64 parameter slots, as a complex parameter takes.
- **Read in the interpreter** from the f64 pair, exactly.
- **Declared** in Rhai as `key: #{ value: u32(0x9abcdef0) }` (a `u32`
  value makes it one), read in the script as a `u32`. The checker's rule
  "a parameter is never a `u32`" goes.
- **Drawn** as one hex field (`0x9abcdef0`, decimal accepted), by the
  one parameter renderer (`ui::params`), a new `ParamKind`.
- **Set from scripts** with `escape.param("key", 0x9abcdef0)`: Rhai's
  ints are 64-bit, so the value arrives exact; a string `"0x9abcdef0"`
  too.
- **i32** the same storage, read through a sign bit-cast.

Rejected:
- **The bit pattern in one f32 slot.** About 1 in 256 patterns is a NaN
  or an infinity, which serde_json writes as `null` (the value is lost on
  save), and any float handling on the way risks the bits.
- **The map as f64.** The 394 references, and every saved parameter's
  JSON changes.

## 3. What it costs besides

- **Animation.** A track interpolates each half on its own: the values
  between keys are garbage. A `u32` parameter steps (holds until the next
  key) or does not animate; to decide when built.
- **The API.** The published catalog lists parameter types; `u32` (and
  `i32`) is a new one. A new `ParamType` does not move the contract's
  fingerprint, so the API repository is told directly (RELEASE.md §3).
- **Scope.** Escape formulas and colourings first. Flame variations'
  parameters (`Transform::variation_params`, also a map to f32) and the
  simulations' can take the same treatment later.

## 4. The exact integer plane (B3) comes with it

The integer-plane formulas (Speck, ARX, AES) map the plane as
`floor(pixel * Scale) + Origin`. With Origin a `u32` parameter that sum is
exact at any size, so the handoff's test -- inputs 2^32 - 256 to
2^32 - 1 at one pixel an input -- needs nothing from the view. The view's
centre stays limited by deep zoom's fixed point (8 integer bits: about
128), which only changing every view path would lift; nothing here needs
it.

## 5. Tests

- An XTEA key word `0x9abcdef0` set as a single parameter, the output
  bit-exact against reference vectors (the handoff's `arx/arxref.py` is
  not in this repository; XTEA is standard, so vectors can be written
  from its definition, or taken from the other session's reference
  tests if they arrive in `tests/formulas/`).
- A saved config with a `u32` parameter at `0xffffffff` and at
  `0x00010000` reloads exactly; the halves' JSON is two small integers.
- The GPU and the interpreter agree on the parameter's bits (an `aux`
  word holding it, read from the records).
- The plane test above.

## 6. As built (2026-12-12)

**The route as planned**, one parameter two exact halves, built first for
escape formulas and colourings and then, at the user's word, for `i32`
and every kind (the second half of this section). The choices made in
the building:

- **One definition a half.** The parameter system holds one definition
  per f32 slot, in slot order (slot packing, snapshots, the wire format,
  the catalog all lean on it), so a `u32` parameter is two definitions of
  a new kind, `params::ParamKind::Word { default, half }`, named
  `name.hi` / `name.lo` -- as a complex parameter is two floats. Its
  value is the half, an integer 0..65535 (`params::word_of`,
  `word_halves`, `parse_word`).
- **The language**: a Rhai parameter whose value is `u32(...)` is
  `ir::ParamKind::U32` (the checker's old refusal is gone; `choices` and a
  value that is not a whole 0..0xffffffff are refused). Its slots are
  `Param::slots` (two), no longer its type's width. The WGSL reads
  `((u32(hi) << 16u) | u32(lo))`; the interpreter composes the word from
  the same slots (`ParamValues::from_slots`, the solids' `values`), so the
  two agree to the bit. Rhai to Rhai writes it back as `u32(0x...)`.
- **The config**: the bare name stands for the word (generalised below to
  every path, `config::word`): `update_param` / `update_batch` with a
  whole number (a `ConfigValue::UInt`, an int, a whole float or text:
  `config::word::value_of`) writes both halves; `get_value` reads a
  `UInt`. `EscapeConfig::word` / `set_word`. Undo as any edit. The file
  holds the halves, small whole numbers.
- **Scripts**: `escape.param("key", 0x9abcdef0)` (and `"0x9abcdef0"`)
  and `escape.coloring_param` set the word whole.
- **The control**: `ui::params` draws the pair as one hex field at the
  high half (the decimal beside it), committed on Enter or leaving it,
  both halves one undo step ("Edit a 32-bit Parameter"); a half drawn
  alone (its partner hidden) is a 0..65535 slider.
- **Animation**: the halves are not offered as targets (section 3's
  question: they do not animate).
- **The API**: new parameter types, `u32_hi` and `u32_lo` (and
  `i32_hi` / `i32_lo`, below) (`variations::ParamType`,
  `api::types::ApiParamType`), in the contract's `param_types`
  (regenerated; the shape fingerprint does not move, so the API is told
  directly -- RELEASE.md §3). The API stores a
  type as free JSON and names the contract as the list; nothing there
  validates it. A client that draws parameter controls from the catalog
  or the script corpus (the site) sees the two types: draw them as one
  value, `(hi << 16) | lo`, or as two integers 0..65535.

**Then `i32`, and every kind** (the same day):

- **`i32(...)`**: the same halves, `ParamKind::Word { signed: true }`
  (`ir::ParamKind::I32`, read as an int); the WGSL reads
  `bitcast<i32>((u32(hi) << 16u) | u32(lo))`, the interpreter the same
  bits through the sign. Its control is a signed decimal (hex accepted,
  as its bits), its hex beside it. Two more parameter types, `i32_hi`
  and `i32_lo`.
- **One rule for every parameter path** (`config::word`): before
  `config::apply` and `get_value` match a path, a parameter path whose
  bare name is a word of its owner's -- the formula's, a colouring's, the
  texture layer's, the lens's or an escape transformation's variation, a
  flame transform's variation (normal, linked, final), an effect's, a
  simulation's model or colouring, flat or layered -- is turned into its
  two halves' edits (`ConfigPath::with_param`), and a read composes them
  (`params::WordParam`). An `i32` reads back as a `ConfigValue::Int`.
- **Every script call** (`escape.param`, `coloring_param`, `layer_param`,
  `sim.param`, `sim.coloring_param`, `t.set_variation_param` in both
  forms, `flame.set_effect_param`) sets a word whole by its name, through
  one helper over the owner's definitions.
- **The kinds**: the language splits a word for every kind (a kind that
  refuses a complex parameter holds the halves as `name.hi` / `name.lo`;
  a variation as `name_hi` / `name_lo`), so effects, simulations and
  variations take one; the refusal in variations is gone. The effect and
  simulation code generator's int-as-float shortcut skips a word (it read
  one slot).
- **Tracks**: a track's values are f64 on the CPU, exact already, so its
  `u32(...)` / `i32(...)` (registered in the track's Rhai engine, printed
  back as itself for the definitions) is one integer parameter over the
  type's range, not two halves.
- **Animation**: no target list offers a half (every loop in the target
  selector skips them).

Tests: `a_u32_parameter_is_exact` (the definitions, the interpreter
from the slots against XTEA's published vector and a key word past 2^31,
an `i32` colouring parameter at -123456789, -2^31, -1 and 2^24 + 1, the
shaders' composition, the refusals), `a_u32_parameter_is_whole_in_the_config`
(the manager, hex text, the file at 0xffffffff and 0x00010000, undo,
refusals), `a_script_sets_a_u32_parameter_whole`,
`every_kind_takes_a_32_bit_parameter` (a simulation's colouring and
model, an effect and a variation each with a `u32` and an `i32`; the
variation's wire types; the effect's and the variation's shaders compose
both and validate), `a_simulations_words_set_whole_through_the_config`
(an `i32` model parameter to -2^31 and back by text, a `u32` colouring
parameter, undo), `a_tracks_words_are_exact_integers`, and on the GPU
`a_u32_parameter_is_exact_on_the_gpu` (XTEA keyed by four `u32`
parameters on a plaintext holding the pixel's column and an `i32`, every
pixel bit for bit against Rust; the integer plane `floor(pixel * 16 +
128) + Origin` from 2^32 - 256 to 2^32 - 1 exactly). Seen in the app:
the Escape panel's `u32` fields in hex and its `i32` field as a signed
decimal, the values as set by a script.
