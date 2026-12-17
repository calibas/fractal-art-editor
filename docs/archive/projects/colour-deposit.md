# What the histogram stores of a colour

> **Archived 2026-12-17** -- finished: merged (PR #198). Reference: [RENDERER.md](../../main/RENDERER.md) (the compute step's `deposit`).

**Status 2026-12-17: DONE**, merged (PR #198), for 0.7.0; built on branch
`colour-deposit` (section 11). The user looked at the pictures (2026-12-16): "Looks better
visually, especially with deep zoom, though I think most fractals will
barely change at all." For 0.7.0
([v0.7.0-release.md](../../projects/v0.7.0-release.md)). The measurements below were made
on the branch `deep-zoom-symmetry`, where the fault was found; the code
references are `main`'s.

## 1. What is wrong

Every flame sample the kernel plots adds four whole numbers to its
pixel's u32 histogram: each colour channel times 100, truncated, and 100
for the density (`shaders/core/main_template.wgsl`, the direct path:
`u32(clamp(final_color.r, 0.0, 1.0) * weighted_scale)`). The accumulate
pass divides the colour sums by the density sum
(`shaders/accumulate.wgsl`), so a pixel's colour is a float -- but **each
sample's colour was cut to a whole hundredth before it was added**, always
downwards.

- Where the samples on a pixel differ in colour the cut averages to a
  loss of about 0.005 a channel: 1% of a channel of 0.5. Nobody sees it.
- The colour is LINEAR when it is stored (the palette is decoded from
  sRGB first, `srgb_to_linear`, a power of 2.2), which puts dark colours
  far down: sRGB (0.05, 0.14, 0.26) is linear (0.001, 0.013, 0.052) -- 0,
  1 and 5 units. And where a region
  is one palette colour every sample is cut the same way: the loss is
  systematic, a share of the channel that differs by channel, so the HUE
  moves.

Measured:

| | true colour (linear) | stored | lost |
|---|---|---|---|
| a test palette, the plain render | 0.0272, 0.0330, 0.1006 | 0.0200, 0.0300, 0.1000 | 26% of the red, 9% of the green |
| a Grand Julian at 4e8 (the report) | 0.0342, 0.0399, 0.1113 | 0.0300, 0.0300, 0.1100 | 12% of the red, 25% of the green |

On the second the picture is blue where the palette is teal (its tone map
has a saturation of 1.8). Roughly: a channel under 0.1 linear -- sRGB
under 0.35 -- loses a share that shows.

**The density is cut the same way** where a sample's weight is not one:
`u32(100 * weight)`. A weight under 0.01 deposits nothing, 0.015 deposits
1. The weights that are not one: depth-density compensation (clamped to
0.0156 .. 64), the far-density fade (`exp(-z^2 * fade)`, which so ends in
a hard edge where it passes 0.01), the analytic blur's strength, and
importance sampling, which already rounds by chance (`is_deposit`) for
this reason. Read from the code, not measured.

**It has been seen before and matched rather than fixed.** The CPU's copy
of the tile scatter truncates on purpose (`src/export/high_res.rs`:
"Binning exact f64 here instead made the series export subtly brighter /
more saturated than the (truncating) GPU paths"), and a fog test notes
that "the histogram truncates each deposit to 1/100, so the decoded
0.2176 reads back as 0.21". The colour scale was once a slider, removed
because "the value cancels in the color-recovery math": it does, but for
the truncation.

Apophysis and JWildfire accumulate floats. Ours is the one that is wrong.

## 2. What right is

The mean of what a sample deposits is what the sample is: each channel
`c * 100 * weight`, the density `100 * weight`. Then a pixel's colour is
the mean of its samples' colours, and its light the sum of their weights,
whatever the palette and whatever the weights.

## 3. Ways to get there

**A. Round each deposit by chance** (proposed). Each of the four numbers
is rounded down, or up with the chance of its fraction, on one draw for
the four. The mean is exact at any colour and any weight. Nothing about
the histogram changes: the unit stays 100, so do the wrap limits and the
export's folds (`export::fold`).

- Its cost is a draw a plot. Not the orbit's stream: a hash of what the
  plot already has, so the chaos game is not touched -- the same samples
  land on the same pixels, and only the units differ.
- Its noise: a channel is off by at most a unit a sample, so a pixel of
  `N` samples of one colour has its channel within about `0.005 /
  sqrt(N)` (one standard deviation, at the worst fraction). Against the
  channel that is `0.005 / (c sqrt(N))`; the density's own shot noise is
  `1 / sqrt(N)`. So **for any channel above 0.005 linear the dither is
  under the shot noise that is already there**, and it falls with it.

**B. A finer unit** (100 to, say, 4096). Still a truncation, forty times
smaller. But the u32 headroom falls by the same factor: at 100 a pixel
wraps past 43 million hits between folds, at 4096 past a million -- in
ONE dispatch for the viewport, whose histogram is cleared each batch, and
a dispatch is up to tens of millions of plots. A flame that gathers on a
point would wrap. Not proposed alone.

**C. Both**: A at a unit of 1000, for a third of the dither. Only if A's
noise is seen where the argument above says it is not; it needs the wrap
review B needs.

**D. Carry the remainder** from one of a thread's samples to its next, in
place of a draw. No hash, and exact over a thread -- but the remainder is
light moved from one pixel to another, and statistically it is no better
than A. Not proposed.

**E. A float histogram.** WGSL has no atomic floats.

## 4. The design (A)

One helper, in `header.wgsl`, and every deposit through it:

```wgsl
// `v` rounded to a whole number by chance, `u` in [0, 1): down, or up
// with the chance of its fraction, so the mean is `v`.
fn deposit(v: f32, u: f32) -> u32 {
    let fl = floor(max(v, 0.0));
    return u32(fl + select(0.0, 1.0, u < (v - fl)));
}
```

(`is_deposit` is this already; it becomes the one.)

**The draw.** A hash of the thread, the iteration and the frame's seed
(`pcg_hash`, which the kernel has), one a plot, shared by the four
channels so the ratio colour recovery reads rounds one way in numerator
and denominator. To be decided by the measurement in section 5: a cheaper
draw from bits the plot already has (the orbit's generator state,
multiplied and shifted, without advancing it) if a `pcg_hash` a plot
shows.

**Where a colour is truncated today**, each to change:

| where | what |
|---|---|
| `main_template.wgsl`, the direct path | the plain deposit, and importance sampling's (which rounds the scale and truncates the channels: the same fault in little) |
| `main_template.wgsl`, the analytic blur | the mean's deposit and the residual's, into the blur's histograms |
| `accumulate_samples.wgsl` | the tile scatter (high-resolution exports); its draw a hash of the sample's slot and where it landed |
| `src/export/high_res.rs`, twice | the CPU's copy of the scatter: exact in f64, the `floor` gone -- which is what it was before it was made to match |

Focused Rendering (the deep-zoom branches) has its own rounding,
`ct_round`, which today multiplies the plain render's TRUNCATED value by a
forced sample's weight so that a targeted picture is the untargeted one.
With the plain render exact it is `deposit` and nothing else.

**What does not change**: escape-time and simulation pictures (they hand
the tail a float image), the tone map, the accumulator, the histogram's
layout, the wrap limits, the exact 64-bit count (the density word of a
sample of weight one is 100 on the nose, rounded or not).

Shader rules that apply: parenthesised bit operations (`mixed_operators`),
no self-compare (the comparison above is the fast-math-safe one), and the
untargeted shader's text changes, so the dumps are regenerated on purpose.

## 5. Performance

Asked: no effect. Expected: none to see -- a plot is four atomic adds to
memory, beside which a multiply and a few shifts are small -- but **not
measured yet**, and it is the first step.

- How: `time_ordinary_flames` (`src/renderer/flame_timing.rs`), before
  and after on one renderer, with an A/A run for the noise, at eight
  buffer placements (a change of shader moves placements, and placement
  alone moves a flame's speed by a quarter).
- The bar: within the A/A spread on every flame of the set. If a
  `pcg_hash` a plot shows: the cheaper draw above; if that shows too, the
  plan comes back here before anything merges.

## 6. What moves

- **Every flame picture, a little**: dark channels come up by at most
  0.01 linear (0.005 on average). Dark palettes change visibly, as on
  the report; bright ones not to the eye.
- **The visual suite's baselines** (tolerance compare): those that move
  past it are re-made with `--update-baseline` and looked at, each one.
  The WASM suite compares exact hashes: its seven baselines are re-made.
- **Gates that say "exactly"**: importance sampling's neutral bias
  (bit-identical to the feature off: still so if both go through one
  `deposit` with one draw); the folded export (sums of whole words: still
  bit-identical); the CPU against the GPU scatter (now equal in the mean,
  no longer word for word: its gate becomes a tolerance); the fog test's
  0.21.
- **The shader dumps**, regenerated. The engine contract, if its
  fingerprint reads the template (to check).
- A picture rendered from a saved config differs slightly from 0.6's of
  the same config, as with any change to the renderer.

## 7. Gates to add

1. **Colour against the game in f64**: an affine flame on a dark palette,
   its game played on the CPU in f64 with the palette's exact colours;
   each block's mean colour against the render's, a channel at a time.
   Fails on `main` today by a quarter of the red.
2. **Light under a fractional weight**: the far-density fade and
   depth-density compensation against the same sum on the CPU.
3. **The paths agree**: the direct path, the tile scatter and the CPU's
   copy, one flame, colour and light.
4. **A word's weight** (on the deep-zoom branch,
   `what_a_word_deposits_does_not_change_the_picture`): unchanged in what
   it asks.

## 8. Order

1. Measure the draw's cost (section 5). Nothing else until it is within
   the bar.
2. Gate 1, failing.
3. `deposit` in the direct path; gate 1 passes; importance sampling
   through it.
4. The analytic blur's deposits; the tile scatter; the CPU's copy; gates
   2 and 3.
5. The baselines, each looked at; the dumps; the lints; the library's
   tests; the visual suite.
6. Seen in the app on a dark palette and a bright one.

**When.** The deep-zoom branches (`general-deep-zoom`, `plan-reuse`,
`deep-zoom-symmetry`) rewrite the same deposit lines. This goes on a
branch of its own after they merge, or on top of them -- not from `main`
as it stands, which would conflict line for line.

## 9. For the user to decide

1. **When**: after the deep-zoom branches merge (recommended), or first.
2. **The unit**: stay at 100 (recommended; section 3's argument), or C.
3. **The far fade's edge**: with the density rounded by chance the fade
   no longer ends where its weight passes 0.01 -- it goes on, fainter.
   That is the formula as written; if the hard edge was liked, it is a
   threshold to add on purpose.

## 10. First results (2026-12-16)

Built in the direct path only: the plain deposit, importance sampling's,
a forced sample's (`ct_round` no longer called) and the analytic blur's
two, each channel and the density through `deposit` (`rng.wgsl`) on one
draw a plot. Not yet: the tile scatter, the CPU's copy, the gates, the
baselines and the dumps.

**The draw and the rounding, as measured.** `time_ordinary_flames`, 14
flames, eight placements, each build bracketed by a run of `main`'s
shader (four `main` runs: a flame's median moved 1.8% between them, the
GPU warming):

| version | median, against `main` | the worst flame |
|---|---|---|
| a PCG step a plot, `floor` + compare | 1.018 | Square Tile 1.057 |
| a Weyl sequence (one add a plot), `floor` + compare | 1.010 | Square Tile 1.044 |
| **a Weyl sequence, `u32(v + u)`** | **1.001** | Julian Disc 1.015 (its runs spread 1.0%) |

So the draw is a per-thread Weyl sequence from a hashed start (one add
a plot) and the rounding one add before the truncation the old code did:
`u32(v + u)` passes the next whole number with the chance of the
fraction. Every flame is within the spread of `main` against itself.

**Pictures** (`output/colour-compare/`, before and after side by side,
1280 x 720, 300 million samples, fixed seeds):

| config | mean colour of the lit pixels, 8-bit | pixels moved past 8 levels |
|---|---|---|
| the reported Grand Julian at 4e8 (`gj-deepzoom-wrong-colors`) | (0, 0, 96) to (0, 80, 96): blue to its palette's teal | 88% |
| Julian Disc (preset) | up 0.6 to 0.9 a channel | 4.1% |
| Spherical3 (preset) | up 0.6 to 1.7 | 1.8% |
| Plastic (preset) | within 0.4 | 0.6% |
| Square Tile (preset) | within 1.0 | 0.0% |

Ordinary presets do not change to the eye; a dark palette under a
strong saturation, as reported, changes completely, to the palette's
own colour.

**The far fade's edge** (decision 3), on Cup (3D) with the fade at 2, 8
and 32 from the camera: no edge seen either way; the lit pixels 0.1%
more and the mean brightness about 1% up after. On this flame the fade
does not cut through anything visible; a config made to show the edge
would be needed to judge it.

## 11. As built (2026-12-17)

**Every deposit rounds by chance**, `deposit(v, u) = u32(max(v, 0) + u)`
(`rng.wgsl`):

- the direct path: the plain sample, importance sampling's (one draw,
  the plain path's: `is_deposit` and the stream it drew from are gone),
  a forced sample's (`ct_round`, `ct_draw`, `ct_deposit` gone: with the
  plain render exact, a forced sample needs nothing of its own) and the
  analytic blur's two;
- the tile scatter (`accumulate_samples.wgsl`): its draw a hash of the
  sample's position and colour. Hashed with its slot as before, the
  draws followed the order samples arrive in, and a folded export no
  longer matched the unfolded one byte for byte
  (`a_folded_export_is_the_unfolded_export` caught it);
- the CPU's copy (`high_res.rs`, both arms): the exact value in f64, the
  rounding's mean.

**The draw** is a per-thread Weyl sequence from a hashed start, a
multiple of 2^-16. With a 24-bit draw `100 + u` could round to 101 in f32,
and a long export counted 48 samples too many in 1.2 billion
(`a_long_exports_count_does_not_wrap`); at 2^-16 the sum is exact for
any word under 256, so a unit-weight sample's density word is 100 on the
nose and the exact 64-bit count stands.

**Gates** (in the library's suite; GPU where there is one), each failing
on `main`'s shaders and passing here:

| gate | `main` | here |
|---|---|---|
| `a_dark_colour_is_stored_as_it_is`: a one-colour gasket's stored colour against the palette's, decoded | red 22.8% low | within 1% |
| `a_faint_sample_keeps_its_light`: the far fade at weights 0.3725 and 0.004 | the faint one deposited nothing | within 3% |
| `fog_heads_for_the_decoded_background`, its tolerance 0.015 to 0.003 | 0.21 for 0.2176 | exact |
| `the_exports_scatter_stores_a_colour_as_the_render_does` | (agrees; both truncated) | within a level |

The CPU's copy runs only for an export too large for one buffer and is
not gated by a render; it is one line of f64 a channel.

**What moved:** the shader dumps (8, regenerated); 16 of the visual
suite's 383 baselines past its tolerance, each looked at
(`output/visual-moved/`): the same pictures, a channel 2 to 10 levels up,
most in green and blue, curliecue2's bands smoother; re-made with
`--update-baseline`, which rewrites only those. The library's 2,514
tests pass.

**The WASM suite's seven exact-hash baselines**, re-made
(`test_wasm.py --baselined --update-baseline`, after the user ran it
once). On the way: the suite had found only the 2d category's configs
since the `.fae` rename (it looked for `.fflame`), so six of its seven
baselines had not been checked since October and were stale -- the old
`2d-simple-linear` a solid square from before persistent orbits, where
the desktop has drawn a speckle since 2026-10-01. Each new one is the
desktop's render of the same config: five exactly (mean difference
0.00), the two variations configs within 0.9 and 2.4 levels.

**Decision 3, the far fade's edge:** the formula as written. On Cup (3D)
no edge was seen either way, and with the density rounded by chance a
fade's tail goes on, fainter, where it used to stop at a weight of 0.01.

