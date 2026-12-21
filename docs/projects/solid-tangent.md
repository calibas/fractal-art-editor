# A solid's tangent along its position

Tier 2 of [basin-distance-estimates.md](../experimental/basin-distance-estimates.md)
(the formula sessions' item 12), planned 2026-12-21 on branch
`solid-tangent`. The user's choices: the columns and the stretch
accessors both (below), and better colouring options for solids are
planned next, which the columns serve.

**Status (2026-12-21): built**, steps 1-9, unmerged. As planned but for
one addition: `wgsl::local_vars` also keeps a derived companion `distance`
reads (`final_body`), not only the loop's and the test's. The example
reads the same as the hand-carried version to the digit on the CPU
(band-free median 0.440, max 0.609 of the brute-force distance at both
thresholds) and renders the same on the GPU (mean difference 0.18 of
255). Tests: `a_solids_columns_are_its_walks_derivative`,
`a_solids_derivative_is_refused_where_it_cannot_be_read`,
`newtons_basins_are_signed_and_band_free`; the lib suite, the shader
dumps and the escape and solid visual suites pass unchanged.

## What a solid writes

```rhai
const INFO = #{ title: "...", tangent: "position", march: "inside" };

fn distance(s, p, ctx) {
    let dz = s.z - s.zp;
    let v = length(dz);
    // ln |dJ^T u|: how fast the state's change over the last step moves
    // along its own direction, per unit of position.
    let lg = ctx.dstretch(s.z, dz / v);
    exp(ln(0.5 * v * ln(1.0 / v)) - lg)
}
```

- `INFO.tangent: "position"` (a solid only): the compiler carries the
  derivative of the state with respect to the position, along its three
  axes, as it carries a formula's tangent (`lang::derive`), in log scale
  so it neither under- nor overflows f32.
- `ctx.dpos(s.field, k)`: the field's derivative along axis `k` (0, 1, 2:
  x, y, z), the field's own kind (a number, complex, `vec3`, `quat`),
  divided by the running scale; `ctx.dpos_scale`: that scale's natural
  log. So the true column is `ctx.dpos(s.z, k) * exp(ctx.dpos_scale)`.
- `ctx.stretch(s.field, u)`: `ln |J^T u|`, `J` the field's 3 columns and
  `u` a direction of the field's kind -- the log of the gradient of `u .
  field` with respect to the position, the scale included.
- `ctx.dstretch(s.field, u)`: the same of the change over the last step,
  `(J_n - J_{n-1})^T u` -- the basin distance's difference form, which
  needs no root and cancels a root sphere's neutral directions. The
  engine keeps the previous step's columns.
- Read in `step` and in `distance` (`start` has no derivative yet, and
  `escaped` stays one test).

## How

1. **Placeholders.** Three host calls, `Host::Dpos(part, k)`,
   `Host::DposPrev(part, k)` and `Host::DposScale`, which the Rhai
   lowering emits a part at a time (`ctx.dpos` of a `quat` is four;
   `stretch` the sum over k of (the sum over parts of dpos x u)^2, halved
   in the log, plus the scale) and the checker types. Refused without
   `INFO.tangent: "position"`, and outside a solid.
2. **The derivative** (`lang::derive::with_position_tangent`): the
   variables the placeholders name, and what they need
   (`needed_from`), followed from two roots -- the position's x and y as
   one complex direction (`#pixel`, as the pixel derivative is) and its z
   (`#pixelz`) as a second -- by the forward-mode transform `J`, twice:
   each variable a pair (P, Q) a root. `J` learns the second root (a
   `pixel_z` pair) and takes the placeholders as constant.
3. **The columns from the pairs**: along x, `P + Q`; along y, `i (P - Q)`;
   along z, the second pair's `P + Q` -- a real variable's real part.
4. **The scale.** At each pass's end every pair that passes to the next
   pass (what the loop reads before it writes, as the formula tangent's
   renormalisation keeps since 804293b2), both roots', and the previous
   columns, divided by `N` -- their largest entry, floored -- and `ln N`
   added to the scale.
5. **The previous columns**: for a field `dstretch` or `DposPrev` reads, a
   copy of its pairs at each pass's start, scaled with the rest.
6. **The placeholders replaced** in `step` and `distance` by those
   expressions; the result an ordinary program, so the interpreter
   (`solid-samples`) and the WGSL back end run it unchanged.
   `wgsl::local_vars` learns the new companions' prefixes.
7. **The example** `solid-newton-basins.rhai` rewritten on it (its 40-odd
   lines of hand-carried columns gone), its test and its check against
   the brute-force distance as before.
8. **Tests**: the columns against finite differences of the solid's
   walk (`interp::solid_sample`), on a map that folds and one that does
   not; the scale (a converging orbit's columns stay in range); `stretch`
   and `dstretch` against the same sums written by hand; refusals.
   On the GPU: the example renders.
9. **Docs**: ESCAPE.md's *A Rhai solid* and *A basin solid*; the
   backlog.

## Not here

Tier 3 (a built-in `basin_distance()`), and the colouring options for
solids the user plans, which can read `ctx.dpos`.
