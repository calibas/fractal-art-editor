# Engine work from the exploration sessions: the plan

> **Archived 2026-12-10:** merged (PR #192). What was left went to
> [buddhabrot.md](../../experimental/buddhabrot.md) and
> [exact-u32-parameters.md](../../experimental/exact-u32-parameters.md);
> E1 is not to be built (the end of section 4).

**Status 2026-12-09:** **phase 1 built** on branch `engine-work`
(unmerged; §4 lists the commits and where the build departs from this
plan). All eight decisions made (the user, 2026-12-09: every
recommendation, §5). Phase 2 is next. It answers
[ENGINE_WORK.md](ENGINE_WORK.md), a handoff written by a session outside
this repository. Every claim in it was checked against the code here
first; where a claim could not be checked, this says so.

**The short version.** Of the handoff's 14 items:

- seven are small and worth building as written or nearly (D1, C1, C2,
  C3, C5, A2, A3);
- three are real needs with a cheaper route than the one proposed (A1,
  C4, E2);
- one is the item with the most leverage and needs a design choice (B2);
- three should wait (B1, B3, E1).

The handoff's order puts the two largest items last, and this plan
agrees with that.

---

## 1. What the handoff did not know

Four things change its list:

1. **The flame engine already draws orbit densities.** A Rhai variation
   has `rand()`, per-thread state (`init`, `this.name`), `while` loops,
   up to 16 extra plotted points a call (`emit`) and its own colour.
   `assets/formulas/variation-escape-paths.rhai` draws the orbits that
   stay, and `variation-hopalong.rhai` and its siblings draw the orbits
   of the maps that `orbits-*.rhai` show as escape pictures. The
   histogram and log-density tone map that A1 asks for are the flame
   pipeline itself.
2. **The language already differentiates programs.** `lang/derive.rs`
   is forward-mode differentiation of a formula, including the real 2x2
   Jacobian of a map that is not holomorphic (`with_jacobian`). E2 asks
   for this to be built.
3. **Mode A already keeps a record per pixel** (`z`, `dz`, the count,
   the classification, the colouring's accumulator) for the recolour
   cache, and every engine hands the tail an `Rgba32Float` image. D1's
   raw export is mostly a readback of what exists.
4. **Its "planned third render mode" shipped.** Simulations (31 models,
   DLA and McCabe among them) are in 0.6.

And "release task #41, already planned" (section A) is the other
session's own list. Nothing in [BACKLOG.md](../../projects/BACKLOG.md) plans A1, A2
or A3.

---

## 2. Every item

**Checked** says what the code shows. Sizes: S is a day or less, M a
few days, L a branch of its own.

| item | checked | recommendation | size |
|---|---|---|---|
| A1 orbit density | no such mode; the flame engine does it | by a Rhai variation first, then decide (§3.1) | S, then M |
| A2 direct colour for fields | true | build, on `fn shade` | S |
| A3 custom variations in generator scripts | true | build | S |
| B1 exact integer parameters | true, and deeper | wait; one cheap route if wanted (§3.4) | M |
| B2 state a colouring can read | true | build, as a fixed side channel (§3.2) | M |
| B3 view centre | partly wrong | a better message now; the rest waits on B1 (§3.4) | S |
| C1 helpers read the state | true | build | S |
| C2 `atan2` in generator scripts | half true | an alias and the docs | S |
| C3 operator lint | true, and wider | build, WGSL's rule on the Rhai source | S to M |
| C4 shared code | true | built-ins, not imports (§3.5) | S |
| C5 document what works | mostly documented | fill the gaps with each item | S |
| D1 raw export | true | build first, in two layers (§3.3) | S, then M |
| E1 Taylor integration | not checkable here | wait (§3.7) | L |
| E2 tangents and chaos indicators | the hard half exists | extend `derive.rs` (§3.6) | M to L |

### The small items

- **A2.** A field's colouring is `fn shade(sum, grad, n[, p])`, which
  gives a palette position or `#{ t, lum }` and no colour. The
  handoff's signature (`fn color(s, z, p, ctx)`) is a colouring's, not
  a field's. Let `shade` end with a `vec3` in linear light (or an
  `rgba`), as a colouring's `color` does. Test: the handoff's ramp.
- **A3.** `add_variation` refuses a name the registry lacks, and no
  script function registers a source. The escape side has the pattern
  (`escape.custom_formula(source)`), and `variations::custom` has the
  pieces (`register`, `key_of`, `carried`). Build
  `flame.custom_variation(source)`: it registers the source, puts it in
  `Flame::custom_variations`, and returns its key. The key is a
  string, so `add_variation(key, w)` and `set_variation_param` work as
  they are and no handle type is needed. The gallery's script module
  and pyfae inherit it through `script::headless`. Test: a script-built
  flame is the editor-built one, config for config.
- **C1.** `passed_whole` (`lang/rhai.rs`) lets a helper take `p`, `ctx`
  and a simulation's cell whole, and refuses the state ("the state is
  read by its fields"). Add the state, read-only: a helper that writes
  `s.x` gets a message, not a silent copy. Test: the handoff's
  `measure(s, p, ctx)`.
- **C2.** There is no `atan2`, but Rhai's own two-argument `atan(y, x)`
  is that function (rhai 1.25, `math_basic.rs`), and the script engine
  is built with Rhai's standard packages, so it should work in a
  generator script today (to be held by a test when the alias goes
  in). SCRIPTING.md does not say so. Register
  `atan2(y, x)` as an alias so both sides spell it alike, then list
  where the generator's math names differ from the formula language's
  (`ln` and `log`, `PI()`, `mix`, `fold`).
- **C3.** Rhai's table (`tokenizer.rs`) is worse than the handoff
  found. `^` and `|` bind below `==` and the comparisons, `&` too, as
  in C. Shifts bind ABOVE `* / + -`, the opposite of C and Rust:
  `a + b << 2` is `a + (b << 2)`. WGSL forbids every one of these
  mixes, and this repository already lints its WGSL for them
  (`mixed_operators`). Apply the same rule to a Rhai source when it is
  compiled, as a `Severity::Warning` (the level exists): arithmetic
  beside a bitwise operator or a shift, or a bitwise operator beside a
  comparison, without parentheses. Rhai's tree keeps no parentheses,
  so the check reads the tokens. Run it over the shipped sources
  before choosing warning or error (decision 4).
- **C5.** ESCAPE.md already has `prepare`'s arrays, `u32`'s exactness,
  "`escaped` is one test" and the helpers' rules. Not found there: that
  `escape.param` takes no bool, that a function's parameters cannot be
  assigned, and the backtick rule for a formula inside a script's
  template string. Check each as it is written down, and add the
  precedence table (C3), the centre's range (B3) and the f32 parameter
  store (B1).

---

## 3. The items that need a design

### 3.1 A1: orbit density

The handoff wants a new escape-engine mode: launch an orbit a pixel,
splat every step into a histogram, tone-map it "by the existing flame
pipeline". That means a second histogram, a second accumulate pass and
their export, tile and governor paths inside the escape engine.

The flame engine is that pipeline, and a Rhai variation reaches it now.
A Buddhabrot as a variation, a call at a time:

1. with no orbit in hand, draw `c` in the launch box and run the orbit
   in a `while` to classify it;
2. if it passes the filter (escaped, stayed, or any), keep `c` and
   start again from zero in the thread's state;
3. each later call takes one step and returns the point, until the
   orbit ends.

That is the handoff's "run it twice". The density view is the flame's
camera, and the launch box is the variation's parameters.

**Step 1 (S): write it by hand**, as
`assets/formulas/variation-buddhabrot.rhai`, with the handoff's own
test (the classic picture, escaped only). It costs a day and shows what
is actually awkward.

**Step 2 (M), only if step 1 shows the need: lower a formula to such a
variation.** The pain the handoff describes is writing each map twice,
once as a formula and once as a variation. The language can generate
the variation from a formula's `start`, `step` and `escaped`, with an
optional `fn plot(s, p)` for the point, offered as "Use as orbit
density" in the Rhai Editor and as a script call. Known limits to
check: a variation's state is f32 slots, so a formula state with `u32`
fields or arrays would be refused; and a 3D `plot` needs `variation3`.

What this route gives up: launching "from the view rectangle". A flame
has one camera, so the launch box is a parameter.

### 3.2 B2: what a colouring can read

True as stated. A colouring is its own program beside the formula: it
is handed the formula's `z` and nothing else of its state. This is the
item everything else leans on. With it, a cipher's word reaches the
colouring whole, a statistic reaches a direct-colour colouring (which
is most of what A2 wants), and D1 can export named values.

Two constraints shape it. Any colouring pairs with any formula today.
And the recolour cache replays `finish` from a fixed record, so whatever
the colouring reads must be in that record.

- **(a) Named fields.** The colouring reads `s.a` by name. It then
  compiles only against a formula that has `a`, so the pairing rule
  goes, and the record's size follows the formula.
- **(b) A fixed side channel (recommended).** A formula's state may
  have a field `aux`: up to four values, each a `u32` or a float. The
  record grows by 16 bytes for a formula that has one. A colouring
  reads `ctx.aux`, which is zero under a formula without it, so every
  pair still compiles. Stored as bits, so a `u32` survives exactly.
- **(c) A formula's own colour.** A formula file may carry `fn color`
  and read its own state. Simplest for a pair made for each other, but
  it makes one resource of two that the Catalog, the API and the
  curated content keep apart.

### 3.3 D1: raw export

Agreed that it comes first: it makes every later item testable in one
render. Two layers:

1. **The float image (S).** `export --raw out.npy` writes the
   `Rgba32Float` image before the tone map, H x W x 4 `f32`. It works
   for every engine, the flame's accumulator included. With a
   direct-colour colouring that is three exact values a pixel, so a
   32-bit word comes out of ONE render as two 16-bit halves, with
   nothing else built. A `.npy` file is a short header and the bytes;
   no dependency.
2. **The records (M).** `z`, the count and the escaped flag from mode
   A's terminal records, and B2's `aux` once it exists. The colouring
   is not run.

Both need one sample a pixel, so the export refuses antialiasing
rather than average it. pyfae gets the same as arrays. EXR would need a
new dependency (decision 6).

### 3.4 B1 and B3: integers past 2^24

**B1 is true, and deeper than the handoff says.** A parameter is not
only uploaded as f32: the config stores it as one
(`formula_params: BTreeMap<String, f32>`). An exact 32-bit parameter is
a change to the config format, its migration, the wire format and the
API's schema. A literal in the source is already exact (`0x846ca68b` is
its 32-bit pattern), so the need is only for a 32-bit value that must
be a control. The one cheap route: a parameter declared `type: "u32"`,
stored as two f32 entries (16 bits each), drawn as one hex field, and
read as one `u32`. That is the handoff's own workaround, done once by
the parameter system.

**B3's diagnosis is partly wrong.** A decimal point is not required:
`"100"` is accepted. `"256"` fails because the centre is checked by
deep zoom's fixed point, which has 8 integer bits: the view's centre
cannot pass 128 in size. Exponents are refused on purpose, and
SCRIPTING.md says why. The limit is not the script's setter but the
view model, the pan arithmetic and the GPU's fixed point included, so
"carry the centre as f64" touches every path.

The use case does not need the view. An integer plane is
`floor(pixel * Scale) + Origin`, and with an exact `u32` Origin (B1's
route) that sum is exact at any size. So B1's route covers B3. Now (S):
say the range in the error message, since "not a plain decimal number"
is wrong for `"256"`.

### 3.5 C4: shared code

No import. Every source is self-contained by design: a config carries
the sources it uses so that a saved file renders anywhere, a curated
item is its content hash, and the API stores one source a script. An
include would have to be resolved to text before any of that.

What was duplicated is small and belongs in the language. `count_ones`,
`reverse_bits` and `leading_zeros` are WGSL built-ins the language does
not expose yet; `rotate_left` and `rotate_right` are two shifts; and a
hue ramp is one function (`hsv(h, s, v)`; `lang/builtins.rs` has none).
Add those. The duplication left over is between a formula and the
colouring made for it, which B2 shrinks.

### 3.6 E2: tangents and chaos indicators

The handoff asks for "forward-mode dual numbers generated by the
compiler from `step()`". `lang/derive.rs` does that already, with
respect to the pixel: every variable the iterate depends on gets a
derivative, real variables too, and a map that is not holomorphic gets
the pair P, Q that is its 2x2 real Jacobian. A colouring reads the
result as `ctx.dz`.

For a map started at the pixel whose step does not read the pixel, that
derivative is the tangent map's product, which is what a Lyapunov
exponent is the growth rate of. So the work is three extensions, not a
new mechanism:

1. **A renormalised derivative.** A raw product overflows f32 after
   about `88 / lambda` steps. Carry it normalised with its log beside
   it, and expose the mean log growth (the exponent), its running
   maximum (FLI), and MEGNO from the same two numbers.
2. **The seed.** A parameter-plane picture (Markus-Lyapunov: the pixel
   sets the parameters, the tangent is in `x`) differentiates with
   respect to the state's start, not the pixel. Whether `derive.rs`
   takes another seed cleanly is the first thing to read; it is not
   known yet.
3. **Where it is read.** As `ctx` fields of a colouring, and of a
   field.

The tests are in the repository already: `standard_map_ftle.rhai` and
`markus_lyapunov.rhai` carry their tangents by hand, as the handoff's
`excitable_maps.rhai` does. The derived exponent must match them. MEGNO
on the standard map is the handoff's own test. The credit to Mario
Markus stands; the Markus-Lyapunov field is his.

A fallback if the seed does not generalise: a shadow orbit. The
compiler runs `step` on a second state a small distance away and
renormalises. It needs no derivative and takes any formula, but f32
limits it to about three digits of the growth, and it gives no MEGNO.

### 3.7 E1: Taylor integration

Not built now, for three reasons:

- **None of its evidence can be checked here.** The two hand-written
  integrators, their numpy references and the measurements are on the
  other session's machine. The quoted 1e-13 is an f64 number; on the
  GPU the state is f32, so a high order buys step size, not accuracy,
  and the quoted gains may not carry over.
- **Nothing in this repository uses it.** There is no n-body or vortex
  formula in `assets/`.
- **It is the largest item**: Taylor-mode differentiation is a
  recurrence for every operation, a second compiler transform beside
  `derive.rs`.

What would bring it back: the two formulas and their references in the
repository, rendering here; their frame time against RK4 and leapfrog
at equal picture quality on this GPU; and then a choice between the
handoff's (a) and (b). Its remark that dynamic arrays are the main GPU
cost matches what was measured here before (naga copies and spills
arrays), so unrolling constant-size arrays into registers may be worth
doing on its own.

---

## 4. Order of work

**Phase 0: the reference scripts.** Nine of the handoff's tests need
files that are not here: `arx/arxref.py` and the cipher formulas and
colourings, Outer Billiards' `measure`, `excitable_maps.rhai`,
`four_body.rhai`, `point_vortices.rhai`, and the injected `.fae`
files. The handoff says they were delivered as zips. Until they are in
the repository, those items are tested by tests written here instead.

**Phase 1: small and independent**, each its own commit, in this
order: D1's float image, C1, C2, A3, C4's built-ins, C3's lint, A2, B3's
message. C5's notes go in with each.

**Built 2026-12-09** on branch `engine-work` (a branch rather than main:
several are features), one commit each:
- **D1** (`2d1bd6ad`): `export --raw out.npy`, every engine's float image
  before the density effects and the tone map (`renderer::raw`,
  `RenderJob::with_raw`).
- **C1** (`4e73cd0c`): a helper may take the state whole, read only.
- **C2** (`1bc6218d`): `atan2(y, x)` in scripts, and a Maths section in
  SCRIPTING.md. Rhai's own `atan(y, x)` already was the function.
- **A3** (`c86de883`): `flame.custom_variation(source)` returns the KEY
  (a string), which `add_variation` and `set_variation_param` take; no
  handle type was needed. The script registers nothing: the flame
  carries the source and `custom::ensure` registers it where it is read.
- **C4** (`98110ebd`): `count_ones`, `leading_zeros`, `trailing_zeros`,
  `reverse_bits` (built-ins, exact on every path), `rotate_left` /
  `rotate_right` (two shifts), `hsv(h, s, v)`. On the way: the ignored
  GPU parity test over `tests/formulas/` had been failing since
  2026-11-14 (a stateless colouring has no `ufc_init`); fixed, and every
  entry agrees.
- **C3** (`9845b5a9`): `lang::rhai::operator_mixes`, on Rhai's own tokens;
  every shipped source is clean, so the warning adds no noise. The
  compile report's `warnings`, empty until now, carries it, and the Rhai
  Editor shows it without refusing Use.
- **A2** (`e4072d03`): a field colouring's colour is a separate `fn
  color(sum, grad, n[, p])` beside `shade`, not `shade` returning a
  colour as §2 first said: the colourings' reason holds (`shade`'s value
  still feeds the relief). Other field shaders are byte for byte as they
  were.
- **B3** (`93bc3acb`): the centre's error names its range (under 128).
- **C5** (`f18272a5`): a bool parameter takes a bool in every parameter
  setter; a helper assigning its parameter is told how (`let y = x;`);
  the backtick rule written down.

**Phase 2: one design each**, after decisions 1 and 2: B2's side
channel, then D1's records with it; A1 step 1 by hand, then the
question of step 2. All phases are built before the branch merges (the
user, 2026-12-10).

- **A1 step 1, built 2026-12-10:** `assets/formulas/variation-buddhabrot.rhai`,
  a shipped example. Each thread keeps one orbit in its state (`c`, its
  last point, how far along, how long); with it drawn, it draws a fresh
  `c` from the launch square, runs it once to classify it, and if the
  Filter (Escaped, Bounded, Every orbit) keeps it, gives back its points
  one a call; a call that finds none hides its point. Two things the
  first render showed: an escaped orbit must leave out its last point
  (past the bailout, it ringed the picture), and the many short orbits
  fill the launch square and the disc `|z| < 2` evenly, so Min
  Iterations defaults to 20. **Fixed 2026-12-10, after it crashed the
  editor:** the classifying run first ran whole in one call, up to 64
  tries of up to Max Iterations steps each -- and under the Escaped
  filter every `c` inside the set runs all of them -- so a call could
  cost tens of thousands of steps, a dispatch outran the driver's
  timeout and the device was lost. The run now lives in the thread's
  state and advances at most Steps per Call (64) steps a call, the point
  hidden meanwhile (Tries is gone), so no call is longer than that.
  Then, measured by in-view hits a millisecond (512 x 512, 1e8
  samples): the main cardioid and period-2 bulb rejected at once (power
  2), and Steps per Call 8 rather than 64 -- the GPU's lockstep groups
  make a drawing thread wait for its classifying neighbours -- took it
  from 159k to about 560k, 3.5x (budgets 2, 4, 16, 64 and 256 were
  slower). Tests:
  `the_buddhabrot_variation_draws_whole_kept_orbits` (the interpreter,
  f64: every point continues its orbit or starts one at `c`, every orbit
  draws its whole length, and its `c` escapes or stays as the Filter
  says) and `the_classic_buddhabrot_renders` (ignored, GPU: the density
  is symmetric about the real axis, correlation past 0.9).

  **What it showed about step 2:** about two thirds of the source is
  the same for any map -- the state, the launch, the classification, the
  Filter, the hide -- and a third is the map (`buddhabrot_step`). So
  lowering a formula to such a variation would save each map that
  boilerplate. The maps waiting for it are the handoff's (billiards,
  four-body and point-vortex paths, Chialvo and Rulkov), none of them in
  this repository. Step 2 is the user's call; the recommendation is to
  build it once a second map needs it. **The user, 2026-12-10: later,
  not before the merge;** written up with the variation's deep zoom and
  speed in [buddhabrot.md](../../experimental/buddhabrot.md).

- **B2, built 2026-12-10:** the `aux` side channel as §3.2 (b), in four
  words rather than one: a formula's state fields `aux0` to `aux3` (an
  int, a `u32` or a bool; a float through `float_bits(x)`, read back by
  `bits_float`), read by any colouring as `ctx.aux0` to `ctx.aux3`
  (`Predef::Aux`; 0 where the formula has none). The formula's WGSL
  gains `formula_aux`, which the direct template calls after `start`
  and each step into a private `esc_aux`; the terminal record gains a
  `vec4<u32>` after the tags (16 bytes, only for a formula with words,
  whatever the colouring, so a colouring edit still recolours); the
  recolour pass and the layer probe load it. Offset relief keeps the
  pixel's words across its neighbours' orbits. A formula with words
  never perturbs (its perturbation is not registered). Every other
  shader is byte-identical (the shader dumps). Tests:
  `a_formulas_aux_words_reach_the_colouring` (the interpreter: a count,
  a float's bits, a bool, a missing word, a formula without words; the
  WGSL validates; the two refusals) and
  `a_formulas_aux_words_reach_the_records_and_the_recolour` (ignored,
  GPU: the records hold the words exactly; a colouring reading
  `ctx.aux0` draws the count's picture, iterated and recoloured).
- **D1's records, built 2026-12-10:** `export --records` writes mode A's
  terminal records as a `.npy` of one structured dtype
  (`renderer::raw::RECORD_DTYPE`: `z`, `dz`, `n`, `escaped`, `converged`,
  `period`, `aux`), row-major from the top; beside `--raw` as
  `NAME.records.npy`, from the same render (`RenderJob::with_records`,
  `RenderOutput::records`, `EscapeRenderer::read_records`, which waits by
  the queue's callback). One sample a pixel; a field, mode D, a terrain
  or another engine is refused. pyfae gets the raw image and the records
  as arrays (`render(..., raw=True, records=True)`, `Image.raw()`,
  `Image.records()`), which phase 1's raw image had not. Tests:
  `an_escape_renders_records_are_its_orbits_ends` (each record's `z` is
  the raw image's red and green to the bit, its count the blue and its
  `aux0`; the `.npy` bytes field by field; antialiased is refused) and
  pyfae's `test_an_escape_render_gives_its_raw_image_and_records`.

**Phase 3:** E2, starting with a read of `derive.rs`'s seed.

- **E2's design, 2026-12-10, from that read.** `derive.rs` seeds every
  derivative from the pixel (`d_pixel = 1` as the init starts), and
  tracks only what follows the pixel and what the iterate needs. The
  seed generalises without a new mechanism: the Jacobian transform
  (`with_jacobian`, a pair `(P, Q)` for each real or complex variable)
  is run with a different root.
  1. **The seed: `INFO.tangent`**, a formula's or a field's, names the
     state fields the tangent starts from: one complex field (`["z"]`,
     the iterate) or one or two real ones (`["x"]`, `["theta", "i"]`).
     With two reals the pair is the plane's two axes, so the tangent is
     the whole 2x2 Jacobian the hand-written twins carry. The companions
     are set as `start` ends (the derivative with respect to the state's
     start, not the pixel: the pixel's own derivative is zero), and only
     what the seeded fields depend on gets them.
  2. **The renormalisation**, appended to every pass: the tangent's
     size `N` (the largest entry of the seeded fields' 2x2 block, the
     twins' norm), every companion divided by it, and `ln N` added up.
  3. **What a program reads**, in its `step` (a field's `term`):
     `ctx.growth` (`ln N` of this pass), `ctx.lyapunov` (the mean of the
     growths so far: the exponent), `ctx.fli` (the running maximum of
     their sum: the fast Lyapunov indicator) and `ctx.megno` (the mean
     MEGNO, `<Y>_n` with `Y_n = 2/n sum k growth_k`: for an
     area-preserving map near 0 on a stable periodic orbit, 2 on a
     torus, growing with chaos; on a dissipative map it falls without
     bound on an attracting orbit -- corrected 2026-12-10 from the other
     session's review, which also noted that FLI and MEGNO compare
     pixels only at one pass count). Each includes this pass
     when read after the state's update; the transform rewrites the
     reads as the statements that compute them, so the interpreter and
     the WGSL run them unchanged. Reading one without `INFO.tangent` is
     an error.
  4. **A colouring** gets them through B2: the formula keeps
     `aux0: float_bits(ctx.lyapunov)`, the colouring reads
     `bits_float(ctx.aux0)`. No second side channel.
  5. A formula with a tangent renders direct (its perturbation is not
     registered), as one with `aux` words does.
  Tests: the standard map's derived exponent against
  `standard_map_ftle.rhai`'s hand-carried Jacobian (the same norm, so
  the same numbers to rounding), Markus-Lyapunov's against the textbook
  sum in f64, MEGNO on the standard map (near 2 on an island, large in
  the sea), and the field on the GPU against the interpreter.

  **Built 2026-12-10** as designed, with one addition the first test
  forced: a tangent collapsed to the floor starts again from the
  identity. Markus-Lyapunov starts at `x = 0.5`, the logistic map's
  critical point, so the derivative with respect to the start is exactly
  zero for good, where the textbook sum floors that one term at
  `ln 1e-20` and goes on; restarting counts the same floor, so the 1D
  case equals the textbook sum. `derive::with_tangent` (the taint and
  need analyses take their roots as parameters; `reduce` got its slope,
  1); `INFO.tangent` and the four `ctx` names (`lang::rhai`,
  `lang::check`); `interp::field` (a field's sum in f64, for the tests).
  Results: the standard map equals its twin to 1e-9 in the interpreter
  and to 1-2 bytes (by one level) of 36,864 on the GPU at three K; the
  derived Markus-Lyapunov equals the textbook sum to 1e-9; MEGNO 1.5-2.6
  on a K = 0.5 island and past 50 in the K = 6 sea; a formula's tangent
  in `z` gives `sum ln|2 z_k|` to within the norm's ln sqrt 2 over the
  orbit, read by its colouring through `aux0`.

  **Seen while reading:** the built-in Markus-Lyapunov (and its twin)
  adds `ln|r_n (1 - 2 x_{n+1})|`, pairing each term's `r` with the NEXT
  `x`; the textbook exponent pairs `r_n` with `x_n`. For a forcing
  sequence that switches `r` the two differ in finite time. Left as it
  is (the user's call); the derived exponent is the textbook's. **The
  user, 2026-12-10:** the built-in and its twin stay as they are; the
  textbook version ships beside them as a Rhai example,
  `assets/formulas/field-markus-lyapunov-textbook.rhai` (the tangent in
  `x`, `ctx.growth`), tested against the textbook sum in f64 for two
  sequences and shown to differ from the twin
  (`the_textbook_markus_lyapunov_example_is_the_textbook_sum`).

**Merged 2026-12-10** (PR #192, every phase built; A1 step 2 left for
later). What was waiting, after:

- **B1 (and B3's exact plane): planned for later**, the user wanting it:
  [exact-u32-parameters.md](../../experimental/exact-u32-parameters.md)
  (two exact 16-bit halves, no config format change).
- **E1: likely not worth building** (the other session, 2026-12-10).
  Its own measurement, on its CPU renderer against f64 references
  (`taylor-evidence.md`, outside this repository): on the vortices every
  integrator agrees with f64 on 99.8-100% of pixels; on four bodies f32
  sets the ceiling (f64 runs agree on 99.3%, Taylor 88%, leapfrog 86%),
  so a wider state would help more than a better integrator. It
  withdrew two earlier numbers (the vortex 96% against 98.6% did not
  reproduce; leapfrog's 78% came from a 3,000-step cap). Open: GPU time,
  since Taylor needs far fewer steps on the slowest pixels (7,144
  against 33,530 at the 99th percentile) and a GPU group waits for its
  slowest; on that CPU it was about 10x slower. Not measured here.
- **The other session's notes:** MEGNO's landmarks hold for
  area-preserving maps only, and FLI and MEGNO compare pixels only at
  one pass count (ESCAPE.md corrected). Its "flame export is not
  reproducible" is by design: the dispatch seed is random unless the
  config sets `deterministic_rng` (RENDERER.md). Its `hsv()` against a
  hand-written hue ramp, one level apart on a few pixels, is not looked
  at (no ramp to compare here).

---

## 5. Decisions (the user, 2026-12-09: every recommendation)

1. **A1's route: a Rhai variation in the flame engine.** Step 1 by hand;
   step 2 (lowering a formula to one) only if step 1 shows the need.
   Not a histogram mode in the escape engine.
2. **B2's shape: the fixed `aux` side channel.** Not named fields, not
   a formula's own colour.
3. **B1: left for now.** No exact 32-bit parameter; B3's exact plane
   waits with it.
4. **C3: a warning**, once the shipped sources have been run through
   it. Not an error.
5. **C4: built-ins**, no import mechanism.
6. **D1's format: `.npy` alone.** No EXR, so no new dependency.
7. **E1: waits** until its formulas are in the repository and measured.
8. **The reference scripts** go in `tests/formulas/` (with their numpy
   references beside them) as they arrive and become tests. None ships
   as curated content for now.

---

## 6. Not verified

- E1's step counts, agreement percentages and cost figures.
- That `escape.param` takes no bool, and the backtick rule (C5): to be
  checked when documented.
- A2's and A3's "identical output" tests, which compare against files
  from the other session.
- Whether `derive.rs` can differentiate with respect to the state's
  start (E2, step 2).
- Whether a formula's state fits a variation's f32 slots in the cases
  the other session cares about (A1, step 2).
