# The formula language

What you need to write a formula, a coloring, a solid, a field, a
variation, an effect or a simulation in Rhai for Fractal Art Editor:
the types, the operators, every function, what each kind of script must
define, and a complete example of each.

The scripts here run for every pixel, on the graphics card. They look
like [Rhai](https://rhai.rs/book/) and are parsed as Rhai, but they are
compiled to shader code, so they have their own types and functions. How
the compiler works is in [ESCAPE.md](ESCAPE.md#the-formula-language).

- [Two sorts of `.rhai` file](#two-sorts-of-rhai-file)
- [Which kind of script it is](#which-kind-of-script-it-is)
- [Types](#types) · [Operators](#operators) · [Functions](#functions) · [Statements and helpers](#statements-and-helpers)
- [If you know WGSL or GLSL](#if-you-know-wgsl-or-glsl)
- [`PARAMS` and `INFO`](#params-and-info)
- [The context, `ctx`](#the-context-ctx)
- [Where pixels sit](#where-pixels-sit)
- [Color and exposure](#color-and-exposure)
- [Examples, one of each kind](#examples-one-of-each-kind)
- [Plotting any function](#plotting-any-function)
- [Trying a script from the command line](#trying-a-script-from-the-command-line)

## Two sorts of `.rhai` file

| | Scene script | Formula (this page) |
| --- | --- | --- |
| Runs | once, on the processor | for every pixel, on the graphics card |
| Starts with | `script("Name", "generator");` | `const`, or a function such as `fn step` |
| Has | `flame`, `escape`, `sim`, `config`, `anim`, `print` | none of those: only what is on this page |
| Run with | `FractalArtEditor generate --script` | the Rhai Editor, or inside a scene script: `escape.custom_formula(...)` |
| Reference | [SCRIPTING.md](SCRIPTING.md) | this page |

**A formula cannot be given to `generate`.** Put its source in a scene
script, between backticks; there is an example [below](#plotting-any-function).
The source itself must then hold no backtick, even in a comment.

## Which kind of script it is

The functions it defines decide, the first match in this order:

| Kind | Known by | Must define | May define | A scene script uses it with |
| --- | --- | --- | --- | --- |
| Effect | `effect` | `effect(c, p, ctx)` → `rgba`, `vec3`, or `#{ color, blend, amount }` | more passes, named in `INFO.passes` | the Rhai Editor only |
| Simulation coloring | `cell_color` | `cell_color(cell, p, ctx)` → `vec3`, `rgba`, or `#{ color, coverage }` | | `sim.custom_coloring(source)` |
| Simulation model | `cell_step` | `cell_step(cell, p, ctx)` → `vec4`, the cell's next state | `cell_seed(inside, noise, p, ctx)`, `cell_step2` to `cell_step4`, `max_dt(p)`, `kernel(p)`, `discs(p)`, `agent_seed`, `agent_step`, `agent_step2`, `agent_count` | `sim.custom_model(source)` |
| Variation | `variation`, `variation3` | `variation(z, p, ctx)` → a complex, or `variation3(v, p, ctx)` → a `vec3` | `prepare(p)`, `init(p)` | `flame.custom_variation(source)` |
| Field | `term` | `start(pos, p, ctx)` and `term(s, p, ctx)`, each → the state; `term` sets `s.value` | | `escape.custom_formula(source)` |
| Field coloring | `shade` | `shade(sum, grad, n, p)` → a palette position, or `#{ t, lum }` | `color(sum, grad, n, p)` → `vec3` or `rgba` | `escape.custom_coloring(source)` |
| Solid | `distance` | `start(pos, p)` and `step(s, p)`, each → the state; `distance(s, p)` → a number | `escaped(s, p)`, `prepare(p)` | `escape.custom_formula(source)` |
| Coloring | `finish` | `finish(s, z, p, ctx)` → a palette position, or `#{ index, solid }` | `start(z, p, ctx)`, `step(s, z, p, ctx)`, `color(s, z, p, ctx)` → `vec3` or `rgba` | `escape.custom_coloring(source)` |
| Formula | `escaped` or `step` | `start(pixel, p, ctx)` and `step(s, p, ctx)`, each → the state | `escaped(s, p)` → a bool, `prepare(p)` | `escape.custom_formula(source)` |

- `ctx` is always the last argument and may be left out.
- **The state** is the map `start` returns, `#{ z: pixel, count: 0 }`.
  In a formula and a solid, `z` is the iterate and has to be there. What
  a pass needs from `start`, the pixel included, goes in the state:
  `step` is given nothing else.
- `step` returns the state: set its fields and end with `s`.
- A formula without `escaped` runs all its iterations.
- A coloring runs beside a formula and is given the formula's `z`. Its
  own state is a separate map.

## Types

| Type | Written | Notes |
| --- | --- | --- |
| int | `3`, `0xff` | 32 bits; `+ - *` wrap |
| `u32` | `u32(3)` | unsigned 32 bits; `+ - *` wrap. An int next to one joins it; `to_int` turns it back |
| float | `3.0`, `1e-6` | 32 bits on the graphics card, about 7 digits |
| bool | `true`, `false` | does not mix with numbers: `to_float(b)` is 1 or 0 |
| complex | `complex(1.0, 2.0)` | parts `.re` and `.im`. This is also the type for a pair of numbers: there is no `vec2` |
| `vec3` | `vec3(1.0, 2.0, 3.0)`, `vec3(1.0)` | parts `.x` `.y` `.z`, which can be set |
| `vec4`, `rgba` | `vec4(x, y, z, w)`, `rgba(r, g, b, a)` | one type; parts `.x` `.y` `.z` `.w` or `.r` `.g` `.b` `.a`, and `.rgb` |
| `quat` | `quat(w, x, y, z)`, `quat(w, v)`, `quat(w)` | a quaternion; parts `.w` `.x` `.y` `.z`, and `.v`, a `vec3` |
| array | `[1.0, 2.0]`, `array(n, 0.0)` | one dimension, a fixed length; `a[i]`, `a.len()` |

- **A variable keeps the type it starts with.** `let n = 0;` is an int,
  and `n = 0.5` is then an error: start it with `0.0`.
- **`floor`, `ceil`, `round` and `trunc` of a float give an int.**
  `let j = to_float(floor(x));` starts a float.
- An int beside a float is converted: `1 + 0.5` is 1.5.

## Operators

| Operators | On | Notes |
| --- | --- | --- |
| `+ - * /` | numbers, complex, vectors | **two ints divide to an int**, toward zero: `7 / 2` is 3 and `-7 / 2` is -3. Write `7.0 / 2.0` for 3.5 |
| `%` | numbers | the remainder has the left side's sign: `-7.5 % 2.0` is -1.5 |
| `**` | numbers, complex, quaternions | power |
| `== != < <= > >=` | numbers | a complex has no order: compare `z.re` or `z.abs()` |
| `&& \|\| !` | bools | |
| `& \| ^ << >>` | ints and `u32` | the 32 bits; `>>` fills with zeros |
| `+= -= *= /=` and the rest | | as their operators |

**Precedence is Rhai's, not C's.** From the tightest: `<< >>`, then `**`,
then `* / %`, then `+ -`, then `< <= > >=`, then `== !=`, then `&` and
`&&` together, then `|`, `^` and `||` together. So `a + b << 2` is
`a + (b << 2)`, and a minus sign binds tighter than any of them:
`-x ** 2.0` is `(-x) ** 2.0`. Put parentheses around every bit operation.

## Functions

Each can be written as a call, `sin(x)`, or as a method, `x.sin()`.

| Functions | Of | Gives |
| --- | --- | --- |
| `sin` `cos` `tan` `asin` `acos` `atan` `sinh` `cosh` `tanh` `asinh` `acosh` `atanh` | float, complex | radians |
| `cot` `coth` | float, complex | cosine over sine, and its hyperbolic |
| `cosxx` | complex | Fractint's `cosxx`: `cos` with its imaginary part's sign turned |
| `exp` `expm1` | float, complex | e to the x; the same minus 1 |
| `ln` `log1p` | float, complex | **the natural log**; that of 1 + x |
| `log` `log2` | float, complex | **base 10**; base 2 |
| `sqrt` `sqr` `recip` | float, complex | the root, the square, 1 over x. The root of a negative number needs a complex: `sqrt(complex(x, 0.0))` |
| `pow(a, b)` | float, complex, `quat` | `a ** b` |
| `abs` | int, float | the absolute value |
| `abs` | complex | **its size**, a float |
| `abs` | `vec3` | each part's |
| `norm_sqr` | complex | its size squared, the cheap test for escape |
| `arg` | complex | its angle, -π to π |
| `atan2(y, x)` | float | the angle of (x, y) |
| `re` `im` | complex | its parts, as `.re` and `.im` |
| `conj` `flip` `fold` | complex | `re - im i`; the two parts swapped; each part's absolute value (the Burning Ship) |
| `complex(re, im)` | float | a complex |
| `floor` `ceil` `ceiling` `round` `trunc` | float | an int; `round` takes halves away from zero |
| `round_even` | float | a float, halves to the even number (WGSL's `round`) |
| `fract` | float, complex | `x - floor(x)`, so never negative |
| `min` `max` `clamp(x, low, high)` | numbers, `vec3` | |
| `mix(a, b, t)` | float, complex, vectors | `a + (b - a) * t` |
| `length` `normalize` `dot(a, b)` `cross(a, b)` | vectors | |
| `inv` `conj` | `quat` | and `sin`, `cos`, `tan`, `sinh`, `cosh`, `tanh`, `exp`, `ln`, `log`, `sqrt` of one |
| `hsv(h, s, v)` | floats, 0 to 1 | a `vec3`; the hue wraps |
| `to_float` `to_int` `to_f32` | numbers, bools | conversions; `to_f32` rounds to 32 bits where the processor computes in 64 |
| `u32(x)` | numbers | unsigned: a float is cut and clamped |
| `float_bits(x)` `bits_float(k)` | float; int, `u32` | a float's 32 bits as a `u32`, and back, exactly |
| `count_ones` `leading_zeros` `trailing_zeros` `reverse_bits` `rotate_left(x, k)` `rotate_right(x, k)` | int, `u32` | on the 32 bits |
| `hash2(p)` | complex | two numbers in 0 to 1, as a complex; for noise at whole-number points |
| `isinf` `isnan` | float | a bool. Do not rely on them on a Mac: test `abs(x) < 1e30` |
| `ident` `zero` | float, complex | the value itself, and 0: entries of a function menu |
| `PI()` `E()` | | the constants, with their brackets |
| `array(n, v)` `a.len()` | | an array of `n` copies of `v`; its length |
| `rand()` | | a new number in 0 to 1 at each call. Not in an effect or a simulation coloring, which hash instead |
| `vary("name", z)` | complex | a Rhai variation applied to `z`; in a solid, `vary("name", v)` a built-in one applied to a `vec3` |

Functions of one kind only:

| Kind | Functions |
| --- | --- |
| Coloring | `palette(t)`, `palette_srgb(t)`, `palette_table(k)`, `palette_curve(t)`; in `start` and `step`, `texture(uv)`, `texel(x, y)`, `texture_size()` |
| Effect | `input(uv)`, `input_at(x, y)`; `buffer(name, uv)`, `buffer_at(name, x, y)` |
| Variation | `palette(t)`, `palette_srgb(t)`, `rand_u32()`, `emit(z, w)`, `emit_offset(d, w)`, `suppress_main()`; an inverse's `no_preimage()` |
| Field | `reduce(t)`, an angle brought to -π to π |
| Solid | `trap_point(v)` |
| Simulation coloring | `palette(t)`, `read(dx, dy)`, `read_at(x, y)`, `pcg(n)` |
| Simulation model | `read(dx, dy)`, `read_at(x, y)`, `rand(k)`, `pcg(n)`, `init_at(x, y)`, `drive()`, `outside(dx, dy)`, `param(k)`, `tap(i)`, `disc(i)`, `pyr_sample(level, x, y)`, `pyr_level(r)`, `pyr_diff(i, x, y)`, `scratch(dx, dy, k)`, `write_scratch(k, v)`, `memory(k)`, `write_memory(k, v)`, `take_deposit()`; an agent's `claim(x, y)`, `claim_check(x, y)`, `deposit(x, y, amount)` ([SIMULATION.md](SIMULATION.md#models-written-in-rhai)) |
| A 3D simulation model | `read(dx, dy, dz)`, `read_at(cell)`, `near(k)`, `near_count()`, `near_cell(cell, k)`, `place(cell)`, `settle(place)`, `outside(dx, dy, dz)`; an agent's `claim(cell)`, `claim_check(cell)`, `deposit(cell, amount)`. A `cell` or a `place` is a `vec3`, or three numbers in its place. `rand`, `pcg`, `drive`, `param`, `memory` and `take_deposit` as a flat model's ([3D models](#3d-simulation-model)) |

## Statements and helpers

- `let x = ...;`, `if`, `while`, `loop`, `do ... while`, `do ... until`,
  `for i in a..b`, `break`, `continue`, `return`. There is no `switch`.
- **Deep zoom** works out a formula's derivative by itself, and cannot
  for one with `break`, `continue` or an early `return`: it says so, and
  the formula still draws at ordinary zooms.
- `if` is a value too: `let x = if a { 1.0 } else { 2.0 };`.
- **A loop stops after 4,096 turns**, whichever of these it is, and
  carries on with what follows it: `for i in 0..12000` adds up 4,096
  terms. The limit keeps a formula from hanging the graphics card. Each
  loop counts its own turns, so go further with one inside another:
  `for b in 0..12 { for i in b * 1000..(b + 1) * 1000 { ... } }`. A
  range known to be longer, by its numbers or by a parameter's `max`, is
  warned about in the Rhai Editor, by `generate` and by `export`.
- One expression may be 2,048 levels deep; each link of a chain such as
  `a + b + c` is one. (A scene script's limit is 512.) Past it, build the
  value up in steps: `let t = a + b; t += c;`.
- **Helpers** are any other functions: `fn twice(x) { x * 2.0 }`. They
  see only their arguments, not `p` or `ctx` unless given them, and
  cannot call themselves.
- A helper's arguments are its own copies: it may change them, and the
  caller's stay as they were. The state is the exception: a helper may
  read `s` but not set its fields. Give back a value and set it in `step`.
- A helper gives a number, a complex or a vector, never a map.
- `escaped` is a single test: `let` is fine in it, loops and changed
  variables are not.
- Some names are Rhai's and cannot be used for a variable or a parameter:
  `default`, `match`, `case`, `new`, `with`, `is`, `go`, `var`, `static`,
  `shared`, `sync`, `thread`, `null`, `nil`, `void`, `this` and others
  ([the list](ESCAPE.md#the-formula-language)).
- `print` does not exist here.

## If you know WGSL or GLSL

| You would write | Write instead |
| --- | --- |
| `vec2(x, y)` | `complex(x, y)`, with `.re` and `.im` |
| `length(v)` of a pair | `z.abs()`; `dot(v, v)` is `z.norm_sqr()` |
| `a * b` of pairs, part by part | `complex(a.re * b.re, a.im * b.im)`: `*` is the complex product |
| `smoothstep(a, b, x)` | `let t = clamp((x - a) / (b - a), 0.0, 1.0); t * t * (3.0 - 2.0 * t)` |
| `step(a, x)` | `if x >= a { 1.0 } else { 0.0 }` |
| `select(f, t, c)`, `c ? t : f` | `if c { t } else { f }` |
| `sign(x)` | `if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }` |
| `log(x)` | `ln(x)`: `log` is base 10 |
| `floor(x)` as a float | `to_float(floor(x))`, or `x - fract(x)` |
| `mod(x, y)` (GLSL) | `x - y * to_float(floor(x / y))`: `%` keeps the sign |
| `x / 2` of an int as a float | `x / 2.0` |
| `exp2(x)` | `2.0 ** x` |
| `inversesqrt(x)` | `1.0 / sqrt(x)` |
| `hypot(x, y)` | `complex(x, y).abs()` |
| `radians(d)`, `degrees(r)` | `d * PI() / 180.0`, `r * 180.0 / PI()` |
| `reflect(v, n)` | `v - n * 2.0 * dot(v, n)` |
| `bitcast<u32>(x)`, `floatBitsToUint(x)` | `float_bits(x)` |
| `v.xzy`, `mat3` | neither exists: write the parts out |
| `var x: f32 = 0.0;` | `let x = 0.0;`: a `let` can be changed |
| `x++` | `x += 1` |

## `PARAMS` and `INFO`

Both are optional constants at the top of the file. Every entry of
`PARAMS` is a slider, read as `p.name`:

- `scale: 2.0`, a value alone, or `scale: #{ value: 2.0, min: 0.0, max: 4.0, caption: "Scale", hint: "Shown as the tooltip." }`.
- The value's type decides the control: a float, an int (`5`), a bool, a
  complex, a `vec3`, a `quat`, an exact `u32(7)` or `i32(-7)`, and in an
  effect a color, `rgba(...)`.
- `choices: ["Sine", "Triangle"]` with an int value is a menu; the script
  reads the choice's number, from 0.
- `function: "sin"` is a menu of functions, called as `p.name(z)`.
- `exponential: true` makes the slider logarithmic, `free: true` lets a
  value go past its ends, and `show_if: #{ mode: 1 }` shows it only then.
- **The ends of a slider are not limits for a script**: with `max: 99`,
  `escape.param("n", 500)` is taken as 500. Where a value can do harm (a
  loop's count, a divisor), `clamp` it in the formula.

`INFO` has a `title` and a `description` in every kind. The rest belong
to one:

| Kind | `INFO` |
| --- | --- |
| Formula | `center`, `magn`, `maxiter`, `angle`: the view it starts at when picked in the app; `coloring`; `cycle`; `tangent` |
| Coloring | `region` (`"inside"`, `"outside"`, `"both"`), `bounded`, `bailout`, `pick`, `skips_escaping` |
| Solid | `radius`, `depth`, `march`, `tangent`, `coloring`, `slow` |
| Field | `gradient`, `coloring`, `tangent` |
| Variation | `name`, `phase`, `category`, `z`, `replace`, `resets_orbits`, `emits` |
| Effect | `category`, `passes`, `buffers`, `warmup` |
| Simulation model | `dt`, `max_dt`, `steps`, `state`, `diffusion`, `presets` and more; a 3D one's `dimensions`, `lattices`, `grid`, `solid` ([SIMULATION.md](SIMULATION.md#models-written-in-rhai)) |

## The context, `ctx`

| Kind | `ctx` has |
| --- | --- |
| Formula, coloring and field | the settings `julia` (a bool), `c` (the Julia constant), `maxiter`; the view `center`, `magn`, `angle` (degrees), `width`, `height`; the pixel `pixel` (its point in the plane), `x`, `y`, `random` (one number a pixel) |
| Formula and field, in `step` or `term` | `pass`, from 0; with `INFO.tangent`, `growth`, `lyapunov`, `fli`, `megno` |
| Formula, in `creases` | `crease_decay`, `crease_pattern`, `crease_sign`, `crease_reach` |
| Coloring, anywhere | `bailout`, `degree`, `aux0`, `aux1`, `aux2`, `aux3`, `rotation`, `render_px`, `supersample`, `has_derivative` |
| Coloring, in `step` | `prev` (`z` before this pass), `step_c` |
| Coloring, in `finish` and `color` | `numiter` (the passes run), `escaped`, `converged`, `period`, `escape_fraction`, `dz`; in `color` alone `value`, what `finish` gave |
| Solid | with `INFO.tangent: "position"`: `dpos(field, k)`, `dpos_scale`, `stretch(field, u)`, `dstretch(field, u)`, `basin_distance(field)` |
| Variation | `accum`, `weight`, `color`, `hide`, `rgb`, `w`, the transform's `a` to `f`, `camera_x`, `camera_y`, `camera_z`, `camera_pitch`, `camera_yaw`, `camera_bank`, `perspective` |
| Effect | `uv` (0 to 1, a complex), `xy`, `width`, `height`, `density_mean`, `pixel_scale`, `pass`, `passes`, `step`, `level`, `levels`, `frame`, `time`, `dt` |
| Simulation model | `dt`, `step`, `cell` (a complex), `width`, `height`, `seed_lo`, `seed_hi`, `layer`, `periodic`, `field_min`, `field_max`, `agent`, `kernel_radius`, `kernel_taps`, `exact_discs`, `scale_warped`, `scratch_on`, `memory_count` |
| A 3D simulation model | the same, but `cell` is a `vec3`, with `depth` and `middle` (a `vec3`: the grid's middle cell) |
| Simulation coloring | `cell`, `width`, `height`, `step`, `seed_lo`, `seed_hi` |

`width` and `height` are ints. What each means in full is in
[ESCAPE.md](ESCAPE.md#the-formula-language),
[VARIATIONS.md](VARIATIONS.md#variations-written-in-rhai),
[EFFECTS.md](EFFECTS.md#effects-written-in-rhai) and
[SIMULATION.md](SIMULATION.md#models-written-in-rhai).

## Where pixels sit

**Escape-time: y points up.** The view is `h = 4 / 2^escape.zoom` high in
the plane, and a pixel is a square of side `h / height`. Without
rotation, the pixel in column `i` and row `j`, counted from 0 at the top
left of the saved picture, has its point at its middle:

- `re = center_x + (i + 0.5 - width / 2) * h / height`
- `im = center_y + (height / 2 - j - 0.5) * h / height`

A new config's center is (-0.5, 0). In numpy, for a picture `w` by `h_px`:

```python
side = 4 / 2**zoom / h_px
re = cx + (np.arange(w) + 0.5 - w / 2) * side
im = cy + (h_px / 2 - np.arange(h_px) - 0.5) * side
c = re[None, :] + 1j * im[:, None]
```

**Simulations: y points down.** Cell (0, 0) is the top left of the
picture, `ctx.cell` is the cell's whole-number column and row, and
`read(0, 1)` is the cell below. In 3D, z points up, and the cell is a
`vec3`.

**Effects: y points down.** `ctx.uv` is (0, 0) at the top left and (1, 1)
at the bottom right.

## Color and exposure

`fn color` gives the pixel's color in linear light, not as screen values,
and **an escape-time picture has an exposure of 2**, so what is saved is
twice as bright: 0.5 comes out white. To get the color you wrote, put
this in the scene script, after it chooses the formula:

- `config.set("exposure", 1.0);`

At exposure 1, 1.0 is saved as 255 and 0.5 as 186: the saved value is
`v ** (1 / 2.2)`, a plain power, not the sRGB curve (188). For a value `v` from a picture program or a web color,
use `v ** 2.2`. A simulation has exposure 1 already. `export --raw`
writes the numbers `color` gave, before the exposure.

## Examples, one of each kind

Each is complete and compiles as it stands (a test compiles this page).

### Formula

```rhai
// The Mandelbrot set, and its Julia sets when the Julia switch is on.
const PARAMS = #{ bailout: #{ value: 4.0, min: 1.0, caption: "Bailout" } };
const INFO = #{ title: "Mandelbrot", center: complex(-0.5, 0.0), maxiter: 500 };

fn start(pixel, p, ctx) {
    if ctx.julia { #{ z: pixel, c: ctx.c } } else { #{ z: complex(0.0, 0.0), c: pixel } }
}

fn step(s, p) {
    s.z = s.z * s.z + s.c;
    s
}

fn escaped(s, p) {
    s.z.norm_sqr() > p.bailout
}
```

### Coloring

```rhai
// How near the orbit came to a point.
const PARAMS = #{ point: #{ value: complex(0.0, 0.0) }, scale: 2.0 };
const INFO = #{ title: "Point Trap" };

// Not from z: the Mandelbrot set's starts at 0, the point itself.
fn start(z, p) { #{ closest: 1e9 } }

fn step(s, z, p) {
    s.closest = min(s.closest, (z - p.point).abs());
    s
}

// A palette position: the palette repeats every 1.
fn finish(s, z, p) { s.closest.sqrt() * p.scale }
```

Beside `finish`, `fn color` gives the color itself, whatever the palette;
there is one under [Plotting any function](#plotting-any-function).

### Solid

```rhai
// The Menger sponge. The state's color is the surface's.
const PARAMS = #{ scale: #{ value: 3.0, min: 1.1, max: 4.0, caption: "Scale" } };
const INFO = #{ title: "Menger", radius: 1.7320508 };

fn start(pos, p) {
    #{ z: pos, k: 0, out: false, color: 0.0 }
}

fn step(s, p) {
    // Fold: the parts made positive, the largest first.
    let v = abs(s.z);
    if v.x < v.y { v = vec3(v.y, v.x, v.z); }
    if v.x < v.z { v = vec3(v.z, v.y, v.x); }
    if v.y < v.z { v = vec3(v.x, v.z, v.y); }
    // How far the second fold's point is from the axis: one color a cube.
    if s.k == 1 { s.color = fract(length(v)); }
    let shift = p.scale - 1.0;
    let z = v * p.scale - vec3(shift);
    if z.z < -0.5 * shift { z.z += shift; }
    s.z = z;
    s.k += 1;
    if length(z) > 1.7320508 { s.out = true; }
    s
}

fn escaped(s, p) { length(s.z) > 1000.0 }

fn distance(s, p) {
    if s.out { (length(s.z) - 1.7320508) * p.scale ** (-to_float(s.k)) } else { 0.0 }
}
```

**A solid's own color**: a state field named `color` is a position in the
palette, 0 to 1. To see it, the scene script picks the coloring that
shows it, `escape.coloring("ifs_address")`, and sets
`escape.coloring_param("source", 1)` (the color, not the address) and
`escape.coloring_param("reach", 0)` (light the whole surface).

**How many iterations**: a solid has a parameter of its own for that,
`levels`, 16 unless set: `escape.param("levels", 40)`. `escape.max_iter`
does nothing. The slider ends at 64; a script can go to 256.

### Field

```rhai
// Waves added up, each smaller and finer than the last.
const PARAMS = #{ freq: #{ value: 2.0, min: 1.0, max: 8.0, caption: "Frequency" } };
const INFO = #{ title: "Waves" };

fn start(pos, p) { #{ pos: pos, size: 1.0, scale: 1.0, value: 0.0 } }

// One term; its value is added to the pixel's sum. The iterations
// (escape.max_iter) are the number of terms.
fn term(s, p) {
    s.value = 0.0;
    // Finer than a pixel can show, and soon past what a float holds.
    if s.scale < 1e5 {
        s.value = s.size * sin(s.pos.re * s.scale) * cos(s.pos.im * s.scale);
        s.size *= 0.5;
        s.scale *= p.freq;
    }
    s
}
```

A field keeps no record of each pixel's orbit, so `export --records`
refuses one: `--raw` writes its coloring's numbers.

### Field coloring

```rhai
// The field's total, its slope, and the number of terms.
const PARAMS = #{ bands: 4.0 };
const INFO = #{ title: "Bands" };

fn shade(sum, grad, n, p) { #{ t: fract(sum * p.bands), lum: 1.0 } }
```

### Variation

```rhai
// A whorl: each point turned by an angle that grows with its radius.
const PARAMS = #{ turn: #{ value: 1.2, min: -6.0, max: 6.0, caption: "Turn" } };
const INFO = #{ title: "Whorl", name: "doc_whorl" };

fn variation(z, p) {
    let r = z.abs();
    let a = z.arg() + p.turn * r;
    complex(r * cos(a), r * sin(a))
}
```

### Effect

```rhai
// Darker toward the edges.
const PARAMS = #{ amount: #{ value: 0.7, min: 0.0, max: 1.0, caption: "Amount" } };
const INFO = #{ title: "Edges", category: "color" };

fn effect(c, p, ctx) {
    let d = complex(ctx.uv.re - 0.5, ctx.uv.im - 0.5).abs();
    c.rgb * (1.0 - p.amount * clamp(d * 1.4, 0.0, 1.0))
}
```

### Simulation model

```rhai
// Conway's Life: x is 1 for a live cell.
const INFO = #{ title: "Life", dt: 1.0, steps: 200, state: "discrete", time_step: false };

// inside is 1 in the config's starting shape, noise a random number.
fn cell_seed(inside, noise) {
    let alive = if inside > 0.0 && noise < 0.4 { 1.0 } else { 0.0 };
    vec4(alive, 0.0, 0.0, 0.0)
}

fn cell_step(cell, p, ctx) {
    let n = 0.0;
    for dy in -1..2 {
        for dx in -1..2 {
            if dx != 0 || dy != 0 { n += read(dx, dy).x; }
        }
    }
    let alive = if n == 3.0 || (n == 2.0 && cell.x > 0.5) { 1.0 } else { 0.0 };
    vec4(alive, 0.0, 0.0, 0.0)
}
```

### 3D simulation model

`dimensions: 3` in `INFO` gives the grid a depth, and its cells are drawn
as a solid: the ones whose `channel` is at `level` or above. `lattices`
names the ways the cells may be packed, the model's own first: `"cubic"`
(a cell touches 6 others), `"hexagonal"` (8: 6 around it, one above, one
below), `"fcc"` and `"hcp"` (12). A rule that goes over `near(k)` runs on
any of them.

```rhai
// A crystal that grows where exactly one neighbor is solid.
const INFO = #{
    title: "One Neighbor", dt: 1.0, steps: 40, state: "discrete", time_step: false,
    dimensions: 3, lattices: ["fcc", "cubic"], grid: [96, 96, 96],
    solid: #{ channel: 0, level: 0.5, style: "cells" },
};

fn cell_seed(inside, noise, p, ctx) {
    let start = length(place(ctx.cell) - place(ctx.middle)) < 0.5;
    vec4(if start { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0)
}

fn cell_step(cell, p, ctx) {
    if cell.x > 0.0 { return cell; }
    let n = 0;
    for k in 0..near_count() {
        if near(k).x > 0.0 { n += 1; }
    }
    if n == 1 { vec4(1.0, n, ctx.step, 0.0) } else { cell }
}
```

Neighbors 0 up to the layer's are in the cell's own layer, going round;
then come the ones above, then the ones below. `place` is where a cell is
in space, its neighbors one unit away, and `settle` the cell a place
falls in: distances are right on every lattice only through them.

### Simulation coloring

```rhai
// The first channel through the palette.
const PARAMS = #{ scale: 1.0 };
const INFO = #{ title: "First Channel" };

fn cell_color(cell, p, ctx) { palette(clamp(cell.state.x * p.scale, 0.0, 0.999)) }
```

## Plotting any function

A formula does not have to be a fractal. With one iteration, `step` runs
once at each pixel and can compute anything of the plane; its results go
to the coloring through the four fields `aux0` to `aux3`, each a `u32`,
which `float_bits` puts a float into exactly. This is a whole scene
script:

```rhai
script("Plot", "generator", ["norng"]);

escape.custom_formula(`
const PARAMS = #{ freq: 6.0 };
const INFO = #{ title: "Ripples" };

fn start(pixel, p) { #{ z: pixel, aux0: u32(0) } }

fn step(s, p) {
    let r = s.z.abs();
    s.aux0 = float_bits(sin(p.freq * r) / (1.0 + r));
    s
}
`);

escape.custom_coloring(`
const INFO = #{ title: "Signed Value" };

fn finish(s, z, p, ctx) { bits_float(ctx.aux0) }

// Red above zero, blue below.
fn color(s, z, p, ctx) {
    let v = bits_float(ctx.aux0);
    if v > 0.0 { vec3(v, 0.0, 0.0) } else { vec3(0.0, 0.0, -v) }
}
`);

escape.max_iter = 1;
escape.center("0", "0");
escape.zoom = 0.0;              // the view is 4 high
config.set("exposure", 1.0);    // the colors as written
```

`export --records` writes the numbers themselves, to read in Python:

```python
r = np.load("plot.npy")
v = r["aux"][..., 0].copy().view("f4")   # the values, exactly
```

## Trying a script from the command line

```bash
FractalArtEditor generate --script plot.rhai -o plot.fae     # runs the scene script; prints compile errors
FractalArtEditor export -i plot.fae -o plot.png -w 800 -H 600
FractalArtEditor export -i plot.fae -o plot.npy --records -w 800 -H 600
FractalArtEditor solid-samples -i solid.fae --points points.txt   # a solid's distance at chosen points
```

From the source, each is `cargo run --release -- generate ...`. Use
`--release`: an unoptimized build is many times slower. The flags are in
[EXPORT.md](EXPORT.md#cli), and running on a machine without a graphics
card in [HEADLESS.md](HEADLESS.md).
