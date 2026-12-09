Note: This comes from outside this project. Everything needs to be carefully checked and verfied.

# FAE engine work: handoff

Everything below came out of the fractal exploration sessions (billiards, mechanics,
continued fractions, ciphers, maps, N-body, vortices). The Rhai side is finished; these
items need changes to the engine, the Rhai-to-WGSL transpiler or the CLI. Each item gives
what went wrong, the workaround in use now, what to build, and how to test it.

Repo: `calibas/fractal-art-editor`. The reference scripts live in `/home/claude/<project>/`
on the exploration sandbox, and all of them are delivered as zips. Language docs:
`docs/main/ESCAPE.md`, `SCRIPTING.md`, `VARIATIONS.md`.

## Recommended order

1. **Raw state export** (D1): small, and it makes every later item testable in one render.
2. **Integer and precision fixes** (B1–B3): small to medium, unblocks exact integer and
   cipher formulas.
3. **Release #41** (A1–A3): already planned.
4. **Transpiler ergonomics** (C1–C5): small, independent of each other.
5. **Jacobian / tangent propagation** (E2), then **`taylor_step`** (E1): the largest items.
   E2 comes first because forward-mode differentiation is the base that the Taylor jets
   extend.

---

## A. Release task #41 (already planned)

### A1. Orbit-density render mode for custom escape formulas
Buddhabrot or phase-portrait accumulation. Each pixel launches an orbit, and every
`step()` splats a point into a histogram. The histogram is then tone-mapped by the
existing flame pipeline (log density, vibrancy, gamma, highlight mode).
- **Hook:** an optional `fn plot(s, p)` returns the point to splat (`complex`, or
  `vec3` for 3D). An optional weight and colour index could come back as a map:
  `#{ at, w, c }`. With no `plot`, splat `s.z`.
- **Filter:** splat all orbits, only escaped orbits (Buddhabrot) or only non-escaped
  orbits (anti-Buddhabrot). Orbits are splatted after the outcome is known, so either
  buffer the orbit or run it twice. Running it twice is cheaper on the GPU.
- **Launch sampling:** launch from a grid or from random points in the view rectangle,
  with a separate density view rectangle, as Buddhabrot needs.
- **Consumers waiting on it:** Galton board and billiard trajectories, four-body and
  point-vortex paths (phase portraits), and the attractors of the excitable maps (Chialvo,
  Rulkov).
- **Test:** a classic Buddhabrot from the stock Mandelbrot formula with `plot = s.z`,
  escaped-only. Then the four-body free-fall preset should show body-1 paths.

### A2. Direct colour for fields
Colourings can return linear `vec3` from `fn color(s, z, p, ctx)`. Fields cannot, so
they always go through the palette. Give fields the same optional `fn color`.
- **Test:** a field that returns `vec3(x, y, 0)` renders as a red/green ramp,
  independent of the palette.

### A3. `flame.add_custom_variation(source)` in generator scripts
Generator scripts cannot attach Rhai variations. The workaround is `/home/claude/orb/inject.py`,
which writes the `.fae` file directly with a `custom_variations` entry keyed
`u<id_hex>_<sha256(src)[:8]>`.
- **Build:** `let v = flame.add_custom_variation(src);` returns a handle usable as
  `xf.add_variation(v, weight)`, with params set through the handle. The key derivation
  should match what the editor already writes.
- **Test:** regenerate the Area Maps / Inverse McMullen / KIFS flames from their
  generator scripts without inject.py. The output must be identical to the injected
  `.fae` files.

---

## B. Integer and precision support (found in the cipher work)

### B1. Exact integer parameters
Params are f32, so any value above 2^24 is rounded. XTEA keys, ChaCha constants and
any 32-bit constant had to be split into `hi`/`lo` 16-bit params (`w32(hi, lo)`).
- **Build:** a `u32` (and `i32`) param kind that is stored and uploaded as an integer,
  with hex entry in the UI (`0x9abcdef0`) and in `escape.param`.
- **Test:** an XTEA key word of `0x9abcdef0` set as a single param, with output
  bit-exact against `arx/arxref.py`.

### B2. Integer state visible to colourings
Colourings see only `z: complex<f32>`. A 32-bit word does not fit, so ARX Cipher packs
the observed word as two 16-bit halves (`z.re` low, `z.im` high) and the colouring
reassembles it. AES packs two bytes the same way.
- **Options:** (a) let colourings read named state fields with their types (the
  cleanest; it also fixes C1's sibling problem), or (b) add a fixed side channel such
  as `zi: vec4<u32>` written by the formula and read by the colouring.
- **Test:** ARX Cipher passes `s.a` (u32) straight to the colouring, with no packing.

### B3. View centre parsing and precision
`escape.center("x", "y")` accepts only plain decimals. A decimal point is required,
exponents are rejected, and `"256"` fails with "not a plain decimal number". Large
values also lose resolution in f32 pixel coordinates. Every integer-plane formula
(Speck, ARX, AES) therefore maps its plane as `floor(Origin + pixel * Scale)`, with the
origin as a parameter, instead of using the view.
- **Build:** accept integers and exponents. Then carry the view centre as an f64 or
  double-float offset that is added before `floor`, so that a 2^32 plane can be zoomed
  to single-input resolution. The double-double code from the deep-zoom work is the
  natural place to get this from.
- **Test:** `escape.center("4294967040.0", "0.0")` at a zoom where one pixel is one
  input; the ARX plane renders inputs 2^32−256 to 2^32−1 exactly.

---

## C. Transpiler and language ergonomics

### C1. Helpers cannot read the state
In Outer Billiards, `fn measure(s, p, ctx)` referenced `s.z` and failed with "the state
is read by its fields, s.z". The expression had to be inlined into both `finish` and
`color`.
- **Build:** allow the state struct to be passed to helper functions, by value is fine.
- **Test:** the original `measure` helper compiles and matches the inlined version.

### C2. `atan2` missing in generator scripts
Generator scripts have no `atan2`, so an `at2` helper was hand-written. Add it, plus
anything else from the formula maths library that is missing on the generator side.

### C3. Lint for mixed arithmetic and bitwise operators
`v0 + A ^ B` parses as `(v0 + A) ^ B` under standard precedence, where XTEA needs
`v0 + (A ^ B)`. This is correct Rhai, but it cost an hour of debugging. Emit a warning
when `+ - *` and `^ & |` are mixed in one expression without parentheses (rustc and
clang both do this).

### C4. Shared code between a formula and its colouring
Popcount, bit reversal and the hue ramp are duplicated in `cipher_colour.rhai`,
`aes_colour.rhai` and `speck_colour.rhai`. A small `import "lib.rhai"` / include
mechanism, resolved at compile time, would remove that. Low priority.

### C5. Document what already works
These all work but are discoverable only by trial: `prepare(p, ctx)` returning arrays
(the AES S-box: a 256-entry `array` built once and indexed per pixel on the GPU), u32
bit operations being exact, and `escape.param` not taking bools. Current limits that
are fine to keep but should be in ESCAPE.md: `escaped` is one comparison, function
params are immutable, and backticks are not allowed inside a formula embedded in a
scene template string.

---

## D. Verification tooling

### D1. Raw state export
Every port is verified against a numpy reference. Today that means decoding PNGs: to
check a 32-bit word, the formula was rendered 32 times, one bit per render, and
thresholded by luminance. This broke once when a colouring defaulted to a hue scheme.
- **Build:** `export --raw out.npy` (or `.exr`) writes, per pixel, `z` (2× f32), the
  iteration count, the escaped flag and, optionally, named state fields (with B2). The
  colouring is not run.
- **Test:** one raw export of ARX Cipher reproduces `arxref.py` bit-for-bit.

---

## E. Numerical dynamics

### E1. Taylor-series integration (`taylor_step`)
Hand-written Taylor integrators exist in two formulas and are the reference for this:
- `nbody/four_body.rhai`, Taylor branch: pair separations; `|d|^2` by Cauchy product;
  `|d|^-3` by the power rule; forces by another product.
- `vort/point_vortices.rhai`, Taylor branch: the reciprocal recurrence on `conj(d)`,
  `r_0 = 1/w_0`, `r_n = −(Σ_{m=1..n} w_m r_{n−m}) / w_0`.

Both use **scaled jets**: the coefficients of `y(t + hτ)` in τ, with h the last step.
These stay O(1) near close approaches, where plain coefficients overflow f32. Both use
**Jorba–Zou step control** from the last two orders (max-abs norms, safety factor
0.4965853037914095) and **Horner evaluation**.

**Evidence that it is worth building in:**
- Vortices, order 8: reaches 1e-13 in about 38 steps. RK4 needs about 1,661 steps for
  the same error. Boundary agreement with the reference goes from 96.15% (RK4) to
  98.57% (Taylor): the edge error is more than halved.
- Four-body free fall: 99.8% of pixels reach an outcome. Leapfrog at 3,000 steps
  reaches 78%.
- Cost: about 2,800 multiply-adds per step at order 8, against leapfrog's 130.

**Design options:**
- **(a) Library function.** `taylor_step(y, h, K)` takes a user `fn rhs(y, p)` written
  in a restricted op set (`+ − ×`, `/`, `recip`, `sqrt`, `pow` with a constant
  exponent, `exp`, `ln`, `sin`/`cos` as a pair). The transpiler generates the
  order-by-order recurrences for each op. This is Taylor-mode automatic
  differentiation.
- **(b) Compiler transform.** Same input. The transpiler emits the jet arithmetic
  inline and, when `K` is a compile-time constant, unrolls it into registers instead of
  `array((K+1)*dim)`. Dynamic arrays are the main GPU cost today.

Either way the user writes only `rhs`, and the step returns the new state, the step
taken and the error estimate.
- **Test:** rewrite the vortex and four-body Taylor branches as a ~10-line `rhs` each.
  The results must match the hand-written versions (99.9%+ of pixels on the 80×80
  grids; the numpy references are `vort/taylor_v.py` and `taylor/taylor.py`).

### E2. Jacobians and chaos indicators
`pws/excitable_maps.rhai` carries a tangent vector by hand, multiplies it by the map's
Jacobian each step and renormalises it, to get the Lyapunov exponent. Every map formula
has to repeat this.
- **Build:** forward-mode dual numbers generated by the compiler from `step()` (or from
  `rhs` for flows). Expose the tangent and built-in accumulators: **Lyapunov exponent**,
  **FLI** (the running maximum of log |δ|) and **MEGNO**
  (`Y(t) = (2/t) ∫ (δ̇·δ / δ·δ) s ds`, plus its time average). Colourings receive them
  as `ctx` fields or state outputs. For flows, the variational equations ride along in
  the Taylor jets (E1).
- **Credit:** Mario Markus, for the Lyapunov-space fractals this extends.
- **Test:** the Chialvo/Rulkov Lyapunov images match the hand-coded tangent version.
  MEGNO on the standard map converges to 2 in regular regions and grows linearly in
  chaotic ones.

---

## Not in scope here
- The planned third render mode (whole-image feedback simulations: DLA,
  Belousov–Zhabotinsky, McCabe Turing patterns). It is already on the roadmap and is
  separate from this list.
- Finite-field elliptic curve and LWE pictures. These are expected to be noise with
  symmetries; revisit them only if a coordinate view suggests structure.
