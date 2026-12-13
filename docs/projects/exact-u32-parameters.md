# Exact 32-bit parameters (and the exact integer plane)

**Status 2026-12-12:** built on branch `exact-u32-parameters`, for 0.7.0
([v0.7.0-release.md](v0.7.0-release.md)); how it was built and what is
left: section 6.
From the engine-work handoff's B1 and B3
([engine-work-plan.md](../archive/projects/engine-work-plan.md) §3.4;
[ENGINE_WORK.md](../archive/projects/ENGINE_WORK.md)). Size: small to medium,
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

**The route as planned**, one parameter two exact halves, with these
choices made in the building:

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
- **The config**: the bare name stands for the word where the formula
  or colouring declares `name.hi` (`escape::is_word`): `update_param` /
  `update_batch` with a whole number (a `ConfigValue::UInt`, an int, a
  whole float or hex text: `config::delta::word_value`) writes both
  halves; `get_value` reads a `UInt`. `EscapeConfig::word` / `set_word`.
  Undo as any edit. The file holds the halves, small whole numbers.
- **Scripts**: `escape.param("key", 0x9abcdef0)` (and `"0x9abcdef0"`)
  and `escape.coloring_param` set the word whole.
- **The control**: `ui::params` draws the pair as one hex field at the
  high half (the decimal beside it), committed on Enter or leaving it,
  both halves one undo step ("Edit a 32-bit Parameter"); a half drawn
  alone (its partner hidden) is a 0..65535 slider.
- **Animation**: the halves are not offered as targets (section 3's
  question: they do not animate).
- **Scope**: escape formulas and colourings. A Rhai variation refuses one
  with a message (the transform's parameter map and controls are not
  there yet); effects, simulations and tracks refuse it as they refuse a
  complex parameter.
- **The API**: two new parameter types, `u32_hi` and `u32_lo`
  (`variations::ParamType`, `api::types::ApiParamType`), in the
  contract's `param_types` (regenerated; the shape fingerprint does not
  move, so the API is told directly -- RELEASE.md §3). The API stores a
  type as free JSON and names the contract as the list; nothing there
  validates it. A client that draws parameter controls from the catalog
  or the script corpus (the site) sees the two types: draw them as one
  value, `(hi << 16) | lo`, or as two integers 0..65535.
- **i32** (section 2's last line) is not built: no script has asked for
  a signed word past 2^24.

Tests: `a_u32_parameter_is_exact` (the definitions, the interpreter
from the slots against XTEA's published vector and a key word past 2^31,
the shader's composition, the refusals), `a_u32_parameter_is_whole_in_the_config`
(the manager, hex text, the file at 0xffffffff and 0x00010000, undo,
refusals), `a_script_sets_a_u32_parameter_whole`, and on the GPU
`a_u32_parameter_is_exact_on_the_gpu` (XTEA keyed by four `u32`
parameters on a plaintext holding the pixel's column, every pixel bit
for bit against Rust; the integer plane `floor(pixel * 16 + 128) +
Origin` from 2^32 - 256 to 2^32 - 1 exactly).
