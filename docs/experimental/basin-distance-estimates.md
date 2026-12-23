# Distance estimates for basin solids

> Research, 2026-12-21, for the formula sessions' item 12 (a basin --
> convergent -- solid has no engine help for its distance; the Quaternion
> Basins solid used remaining error over the tangent's norm). Written by
> a research agent and filed here unchanged but for this note and the
> scripts' paths: the checks are `scripts/research/basin_de_check.py`
> and `scripts/research/quat_basin_check.py` (numpy, float64; run from
> that folder). Since it was written, `ctx.period`'s off-by-one (item 1,
> mentioned in 3.6 and 6.5) is fixed, and tier 1 (6.2, here called tier 1 of
> three: the recipe and an example) is built: ESCAPE.md's *A basin solid* and
> `assets/formulas/solid-newton-basins.rhai`; so are tier 2 (6.3,
> `INFO.tangent: "position"`) and tier 3 (6.4, `ctx.basin_distance`,
> without the optional extras), [solid-tangent.md](../archive/projects/solid-tangent.md).


Date: 2026-12-21. Scope: how to give mode D a usable distance for solids defined
by *convergent* iteration (Newton and other root finders on quaternions or
3D/4D maps, attracting fixed points and cycles), and what the engine could
provide. Prompted by `output/formula-sessions-feedback.md` item 12 /
`docs/projects/BACKLOG.md` ("Distance estimates for basin solids").

Labels used throughout:

- **[Lit]** -- stated in a cited source.
- **[Derived]** -- my own derivation or reading of the literature, not found
  stated in a source; checked numerically where marked **[Checked]**
  (scripts in `scripts/research/`: `basin_de_check.py`, `quat_basin_check.py`).

---

## 0. Summary

1. **The literature has one established basin DE, for super-attracting
   roots** (Newton's simple roots, order k = 2; Halley's, k = 3): the
   escape-time estimate with `|z_n - z*|` in place of `|z_n|`,
   `d ~ |z_n - z*| * |log|z_n - z*|| / |dz_n/dz_0|` [Lit: mathr 2013, mathr
   2025; David Makin's Ultra Fractal `MMF_NewtonDistanceEstimator`]. For
   merely attracting fixed points (0 < |lambda| < 1: relaxed Newton, multiple
   roots, Nova-like maps) the only published form is the ratio
   `|z_n - z*| / |dz_n/dz_0|` (the Koenigs coordinate's phi/phi'), and its
   author reports that it gives spots and is "not really useful" [Lit: mathr
   2025, quoting Milnor].
2. **The heuristic the Quaternion Basins solid uses (remaining error over the
   tangent's norm) is that attracting-case ratio.** For a super-attracting
   root it is missing the `log(1/e)` factor, and that factor is exactly what
   makes the estimate independent of the iteration at which it is read:
   without it the estimate halves at every iteration band (quadratic
   convergence), so it is discontinuous across bands, which shows as banded
   step lengths and faceted normals [Derived, Checked: on Newton's z^3 - 1
   its median ratio to the true distance is 0.25 when read at error 0.1 and
   0.10 at 1e-3, while the log form reads 0.44 at both and never exceeded
   the true distance]. (The solid's source is not in the repository; this
   reads the feedback's description of it.)
3. **Two refinements matter in 3D/4D** [Derived]:
   - read the error from successive iterates (`dz = z_n - z_{n-1}`,
     `dJ = J_n - J_{n-1}`), as Makin's estimator does: it needs no root, in
     the linear case the unknown `(lambda - 1)` cancels, and with a
     *manifold* of roots (every real-coefficient quaternion polynomial: the
     non-real roots are 2-spheres) it cancels the Jacobian's neutral
     directions, along which `J_n` never shrinks -- error over `||J_n||`
     there scatters over eight decades [Checked];
   - use the gradient of the potential, `dJ^T u` with `u` the unit error
     direction, rather than a matrix norm: exact instead of a bound (0.45 vs
     0.32 of the true distance, median, in the check).
4. **The estimate is an estimate, not a bound.** Only the 1D complex,
   super-attracting, immediate-basin case has a theorem (Koebe 1/4 through the
   Böttcher map) [Derived from the standard escape-time argument]. Basin
   potentials also have singularities the escape-time potential does not:
   zeros at every preimage of the root (the estimate drops to 0: "spots")
   and poles at every preimage of a free critical point (the estimate
   blows up). So: **sign the distance by basin and march `"inside"`**, which
   the engine already supports; the estimate then only sets the step, and
   the surface is where the basin label changes.
5. **Recommendation** (section 6): (a) document the recipe and ship an
   example solid now; (b) let solids declare `INFO.tangent` (a vec3/quat
   field, rooted at the position: a d x 3 Jacobian, log-scaled as formulas'
   tangents already are); (c) a built-in `basin_distance(...)` that reads the
   tangent and the last two passes and returns the band-free estimate,
   computed in logs, plus `ctx.order` / `ctx.multiplier` and a convergent
   smooth count.

---

## 1. Sources

| # | Source | What it gives |
|---|---|---|
| S1 | mathr (Claude Heiland-Allen), "Distance estimation for Newton fractals", 2013-06-22, <https://mathr.co.uk/blog/2013-06-22_distance_estimation_for_newton_fractals.html> | Newton-fractal DE `e * -log(e) / |dz|` with `e = |z - root|`; root radius `eps = 0.1`, "should be as large as possible"; author has "not worked out yet exactly why it works" |
| S2 | mathr, "Julia Set Distance Estimate", 2025-02-25, <https://mathr.co.uk/web/julia-set-distance-estimate.html> | The three standard limits (escape, super-attracting, attracting); Koenigs phi/phi' for the attracting case "zero and infinite at points inside the basin", spots at preimages of the attracting orbit, "worse for strong (but not super) attraction"; an L'Hopital fallback that "doesn't really work" |
| S3 | David Makin, `MMF_NewtonDistanceEstimator` (Ultra Fractal formula reference), <https://www.ultrafractal.com/formulas/reference/mmf/MMF_NewtonDistanceEstimator.html>; forum thread "convergent distance estimation" (fractalforums.com, 2008; <https://www.fractalforums.com/programming/convergent-distance-estimation> -- the forum's database was down during this research, content known only from the search snippet) | `v = 0.5*cabs((p - 1)*(z - zold)); DE = -v*log(v)/cabs(dz - odz)` for Newton on `z^p - r`: differences of successive iterates and derivatives, no root needed |
| S4 | Inigo Quilez, "Distance to fractals", <https://iquilezles.org/articles/distancefractals/> | `d = G/|G'|` from the Hubbard-Douady potential; the 1/2 factor for ray marching; the sinh form `sinh(g)/(ldg*exp(g))` noted as precision-sensitive |
| S5 | Mikael Hvidtfeldt Christensen (Syntopia), "Distance Estimated 3D Fractals (V): The Mandelbulb & Different DE Approximations", 2011, <http://blog.hvidtfeldts.net/index.php/2011/09/distance-estimated-3d-fractals-v-the-mandelbulb-different-de-approximations/> | `0.5*G/|grad G|`, `(0.5/exp(G))*sinh(G)/|grad G|`; Makin/Buddhi delta-DE (numerical gradient; "the escape length must be evaluated for the same iteration count, otherwise you get artifacts"); scalar derivative vs Jacobian ("the Jacobian should give the best results" -- Knighty); the formulas "were never proved for exotic stuff like the Mandelbulb triplex algebra"; fudge factors |
| S6 | Wikipedia, "Plotting algorithms for the Mandelbrot set" (exterior and interior distance estimation), <https://en.wikipedia.org/wiki/Plotting_algorithms_for_the_Mandelbrot_set> | Exterior DE is an upper bound b with no point of M within b/4 (Koebe 1/4); interior DE from the attracting cycle's multiplier and its derivatives; caveats: the cycle point and period must be found precisely, a period found as a multiple overestimates |
| S7 | Wikibooks, "Fractals/Iterations in the complex plane/Koenigs coordinate", <https://en.wikibooks.org/wiki/Fractals/Iterations_in_the_complex_plane/Koenigs_coordinate> | `phi(z) = lim f^n(z)/lambda^n` for an attracting, non-super-attracting fixed point; IQ's shader colouring by `log|phi|` |
| S8 | Wikibooks, "Fractals/Iterations in the complex plane/demm", <https://en.wikibooks.org/wiki/Fractals/Iterations_in_the_complex_plane/demm> | Exterior DE attributed to Milnor (*Dynamics in One Complex Variable*, App. G) and Peitgen et al., *The Science of Fractal Images* (1988) p.199; larger escape radii improve accuracy |
| S9 | J. Milnor, *Dynamics in One Complex Variable* (3rd ed., Princeton 2006), §8 (Koenigs linearisation, Cor. 6.4 / Thm 8.2), §9 (Böttcher), Appendix G | The local coordinates: Koenigs `phi(f(z)) = lambda phi(z)`; Böttcher `B(f(z)) = B(z)^k`; every attracting basin contains a critical point; phi has zeros at preimages of the fixed point and critical points at preimages of the critical point (quoted in S2) |
| S10 | J. C. Hart, D. J. Sandin, L. H. Kauffman, "Ray tracing deterministic 3-D fractals", SIGGRAPH 1989; J. C. Hart, "Sphere tracing", *The Visual Computer* 12 (1996) | The quaternion Julia DE (the escape-time lower bound applied to `q^2 + c`); sphere tracing is safe when the distance never exceeds the true distance (e.g. f/Lipschitz constant) |
| S11 | D. Janovská, G. Opfer, "Computing quaternionic roots by Newton's method", *ETNA* 26 (2007) 82-102, <https://etna.ricam.oeaw.ac.at/vol.26.2007/pp82-102.dir/pp82-102.pdf> | Newton variants for `x^n = a` in H yield the same iteration and converge locally quadratically (abstract-level; the PDF could not be read here) |

Searches that found nothing specific: a published distance estimate for
*ray-marched* 3D/4D Newton or other basin fractals (Mandelbulber,
Fragmentarium, Syntopia's series and the forum archives as searchable all
treat escape-time or folding fractals); fractalforums.com threads
("convergent distance estimation", "smooth colouring of convergent
fractals", "spotty interior distance estimate for julia sets") were
unreachable (database errors), so their content is known only from search
snippets. As far as I could find, a 3D basin DE is not in the literature:
the 3D recommendations below are derivations.

---

## 2. Background: why the escape-time DE works, and what changes for basins

**Escape time** [Lit: S4, S5, S6, S8]. Outside a filled Julia set of a
degree-k polynomial, the Böttcher coordinate `Phi` conjugates the map to
`w -> w^k` near infinity; the Green's function (Hubbard-Douady potential)
`G(z) = lim k^-n log|z_n|` is harmonic, zero on the set, positive outside.
The estimate is `d ~ G/|grad G|`, and with `G -> 0`:

    G/|grad G| = |z_n| log|z_n| / |z_n'|,      z_n' = dz_n/dz_0

Koebe's 1/4 theorem applied to the conformal inverse of `Phi` gives
`sinh(G)/(2 e^G |G'|) <= d <= 2 sinh(G)/|G'|`; near the set
`0.5 G/|G'| <= d <= 2 G/|G'|`, so `0.5 |z| log|z| / |z'|` is a safe step
(S5 quotes the bound pair; S6 the factor 4). The `k^-n` cancels, which is
why the estimate does not depend on where the iteration is stopped, given
a large bailout.

**Basins** [Lit: S9 for the coordinates; the rest Derived]. Near an
attracting fixed point `z*` with multiplier `lambda = f'(z*)` the local
model is

- *super-attracting* (`lambda = 0`, local degree k >= 2; Newton's simple
  roots k = 2, Halley's k = 3): Böttcher, `B(f(z)) = B(z)^k`,
  `|z_n - z*| ~ |a|^(-1) |a (z_0 - z*)|^(k^n)` with `a` the leading
  coefficient (for k = 2, `a = f''(z*)/2`);
- *attracting* (`0 < |lambda| < 1`; relaxed Newton with relaxation h has
  `lambda = 1 - h` at a simple root, a root of multiplicity m has
  `lambda = 1 - 1/m`): Koenigs, `phi(f(z)) = lambda phi(z)`,
  `|z_n - z*| ~ |lambda|^n |phi(z_0)|`.

The basin boundary is (part of) the Julia set of `f`: the boundary of each
Newton basin is the Julia set of the Newton map (S1). Unlike escape time,
the "set" and the "outside" are now both basins, so **the same estimate is
valid from both sides of the surface** (each side converges to some
attractor) -- a basin solid can be given a *signed* distance by labelling
which attractor a point reached.

---

## 3. Methods

### 3.1 Super-attracting log potential (the established one)

**Formula** [Lit: S1, S2]:

    d ~ |z_n - z*| * log(1 / |z_n - z*|) / |z_n'|       (n large)

S1's code returns `e * -log(e) / cabs(dz)` once `e = |z - root| < 0.1`.
S3 (Makin) writes the same with successive differences and a scale:
`v = 0.5 |(p - 1)(z_n - z_{n-1})|`, `d = v log(1/v) / |z_n' - z_{n-1}'|`.

**Derivation as a potential** [Derived, the escape-time argument transposed].
Define the basin's Green's function with its pole at the root

    g(z_0) = lim_{n->oo} k^-n log( 1 / (|a| |z_n - z*|) )

(`g -> +oo` at the root, `g -> 0` on the basin boundary, `g(f(z)) = k g(z)`;
`-log|B|` in the Böttcher coordinate). Then

    grad g = k^-n * J_n^T u / |z_n - z*|,    u = (z_n - z*)/|z_n - z*|
    g / |grad g| = L_n * e_n / |J_n^T u|,    L_n = log(1/(|a| e_n)),  e_n = |z_n - z*|

(in 1D complex, `|J_n^T u| = |z_n'|`). The `k^-n` cancels as in escape time.

**Why the log factor is not optional** [Derived, Checked]. In the
quadratic model `e_{n+1} = |a| e_n^2`, `|J_{n+1}^T u| = 2|a| e_n |J_n^T u|`:

    e_{n+1} / |J_{n+1}^T u|  =  (1/2) * e_n / |J_n^T u|        -- halves per step
    L_{n+1} = 2 L_n   =>   L_{n+1} e_{n+1}/|J_{n+1}^T u| = L_n e_n / |J_n^T u|   -- invariant

So **remaining error over the tangent** (the Quaternion Basins heuristic)
**jumps by 2x (by k for order k) every time a neighbouring ray needs one more
iteration to converge**: a step function of the iteration band. With the log
factor -- and the right normalization `|a|` inside the log -- it is
continuous. Makin's `(p - 1)/2` is exactly `|a| |z*|` for Newton on
`z^p - r` (`a = N''(z*)/2 = (p - 1)/(2 z*)`), i.e. his scaling is the band-free
normalization for those roots [Derived]. With a wrong normalization
(`L' = L + c`) the jump per band is about `c / (2(L + c))` -- ~6% for c = 1
at `e ~ 1e-3` (L ~ 7) -- so a rough `|a|` is acceptable.

**Bound or estimate.** In 1D, on the *immediate* basin of a root that holds
no other critical point (Newton's simple roots of most polynomials; z^3 - 1),
the Böttcher map is a conformal isomorphism onto the unit disk, and Koebe
1/4 gives [Derived, the standard argument]

    sinh(g) / (2 |grad g|)  <=  d  <=  2 sinh(g) / |grad g|

so `0.5 g/|grad g|` is a safe step near the boundary and the **sinh form is
safe everywhere in the immediate basin, including at the root** (where
`g/|grad g| -> 0` but `sinh(g)/(2|grad g|) -> 1/(4|B'(z*)|)`). Outside the
immediate basin (preimage components) and in 3D/4D (no conformality, S5) it
is an estimate.

**Failure modes.**

- *Spots at preimages of the root* [Derived; reported for the attracting
  case in S2]: `g` has a logarithmic pole at every preimage `w` of `z*`
  (`B` vanishes there), so `g/|grad g| ~ |z - w| log(1/|z - w|) -> 0`. A
  `"near"` march stops there: false surfaces deep inside a basin. The sinh
  form removes this inside the immediate basin; elsewhere use the sign and
  `"inside"`.
- *Holes at precritical points*: wherever `J_n` is singular (a preimage of a
  free critical point of the Newton map -- for a polynomial f, the zeros of
  `f''` -- or, in 4D, a rank drop) the estimate is infinite. Cap it (the
  shipped solids cap at a tenth of the ball, `solid-quaternionbrot.rhai`).
- *f32*: `z_n - z*` cannot be resolved below ~1e-7 |z*|, and one quadratic
  step past `e ~ 1e-4` lands there. Read the estimate at a *moderate*
  error (1e-2 .. 1e-4; S1's advice is "as large as possible", 0.1) -- the
  normalization makes this legitimate -- and stop. Compute in logs
  (`log d = log e + log L - log|J^T u|`), since `|J|` under/overflows long
  before `d` does.
- *Wrong k*: a relaxation `h != 1` turns a super-attracting root into a
  linear one (section 3.2). The formula must know the regime.

### 3.2 Attracting (linear) roots: the Koenigs ratio

**Formula** [Lit: S2]: `d ~ |z_n - z*| / |z_n'|`, i.e. `|phi|/|phi'|` of the
Koenigs coordinate `phi = lim lambda^-n (z_n - z*)` [S7, S9]; the
`lambda^n` cancels, and so does `(lambda - 1)` if the error is read from
successive differences: `|z_n - z_{n-1}| / |z_n' - z_{n-1}'|` [Derived].

**Properties** [Derived]. It is invariant under n -> n+1 in the linear model
(`e` and `J` both scale by `|lambda|`), so it has no banding. But it is only
proportional to the distance: in a model where the boundary repels at rate
`mu`, `|phi| ~ delta^(-alpha)` with `alpha = log(1/|lambda|)/log mu`, and
`|phi|/|phi'| ~ delta / alpha` -- the scale varies with `lambda` and over the
boundary. There is no Koebe bound: the Koenigs map is not injective on the
basin (every attracting basin holds a critical point, S9).

**Failure modes** [Lit: S2]: `phi` has zeros at all preimages of the fixed
point and critical points at all preimages of the critical point; the ratio
"is unbounded, and oscillates wildly as z tends to J"; spots "worse for
strong (but not super) attraction". S2's L'Hopital variants
(`|z_n'|/|z_n''|`, ...) are called "unprincipled" and "doesn't really work".
Slow convergence (`|lambda| -> 1`, high multiplicity, near-parabolic) makes
the estimate meaningless; the count gets long and noisy.

### 3.3 The smooth convergence count as a potential (unifying view)

[Lit for the colouring idea: smooth counts for convergent fractals are
folklore -- Makin's Ultra Fractal formulas, fractalforums threads -- but I
could not reach a primary source. The DE connection is Derived.]

The fractional number of steps to reach a radius `eps`:

    super-attracting, order k:  nu = n - log_k( log(1/(|a| e_n)) / log(1/(|a| eps)) )
    attracting:                 nu = n + log(e_n / eps) / log(1/|lambda|)

Both are continuous across bands. For escape time, `G = C k^-nu` gives
`G/|grad G| = 1/(ln k |grad nu|)`; the same identity holds for 3.1. In
general **`d ~ 1/(c |grad nu|)`, with c the log of the boundary's local
expansion**: escape time and 3.1 set `c = ln k` (correct on average by
Koebe), the attracting case has no natural c. This gives a single
implementation for every regime -- carry the gradient of the smooth count
(`grad nu` from `J^T u`) -- and makes clear that *the colouring's smooth count
and the distance are one quantity*: a solid that colours by a smooth count
and marches by a band-free DE shows consistent bands.

### 3.4 Trap / fundamental-domain estimate

(The Kleinian-style idea: iterate until the point lands in a region known
to lie in the basin, then pull the margin back.) [Derived] With `T` a ball
of radius `rho` around `z*` inside the linearization domain,
`d >~ (rho - e_n*) / sigma_max(J_n*)` at the first entry `n*`, to first
order. It has no zeros at preimages of the root (there `e -> 0` and the
estimate is `rho/|J|`), but it goes to 0 at every band edge (`e_n* -> rho`)
and is a poor step near the boundary. Useful only as a floor combined with
3.1 by max, against spots. Not recommended as the main estimate.

### 3.5 Numerical gradient (delta DE)

[Lit: S5] Mandelbulber / Mandelbulb3D compute the potential's gradient by
finite differences; "the escape length must be evaluated for the same
iteration count, otherwise you get artifacts". For basins the analogue is
to difference a band-free potential (3.3) at one shared iteration count.
Costs 4-7 evaluations per step; the engine already derives tangents
symbolically (`lang::derive::with_tangent`), so this is a fallback only.

### 3.6 Interior DE for attracting cycles (parameter space)

[Lit: S6] The Mandelbrot set's interior DE uses the cycle's multiplier and
its derivatives; it estimates the distance from a *parameter* c to the
boundary of its hyperbolic component. It does not apply to a dynamical-plane
basin solid, but its caveats carry over: the cycle point and the period
must be found precisely, and a period detected as a multiple overestimates
(compare item 1 of the feedback: `ctx.period` reads one less than the
cycle length).

### 3.7 Comparison

| method | needs | band-free | bound? | singularities | verdict |
|---|---|---|---|---|---|
| 3.1 log potential, ratio form `0.5 e ln(1/(A e))/|J^T u|` | J, error (or differences), order k, scale A | yes (with A; ~6% jump a band if A is off by a factor of e) | 1D immediate basin: yes (Koebe); else estimate | 0 at preimages of the root, inf at precritical points | **main estimate for super-attracting roots** |
| 3.1 sinh form | + the true pass count n | yes | 1D immediate basin: both sides, incl. at the root | inf at precritical points | refinement for few-iteration points |
| error over tangent (the current heuristic), super-attracting roots | J, error | **no** (x1/k per band) | no | as 3.1 | replace |
| 3.2 Koenigs ratio `e/|J^T u|` (or differences) | J, error | yes | no; overestimates by up to ~1.4x seen | 0 at preimages of the attractor ("spots", S2), inf at precritical points | only estimate for linear roots; use with sign + `"inside"` |
| 3.3 smooth count gradient `1/(c |grad nu|)` | J, error, k or lambda | yes | as 3.1 / 3.2 | as 3.1 / 3.2 | the same numbers; shares bands with a smooth-count colouring |
| 3.4 trap entry `(rho - e)/sigma_max(J)` | J, a trap radius | no (0 at band edges) | first-order only | none at preimages | floor against spots only |
| 3.5 numerical gradient | 4-7 evaluations | if the potential is | as the potential | as the potential | fallback |
| matrix norm instead of `J^T u` | J | -- | more conservative | `J_n`'s norm fails with root manifolds | use the gradient (or at least `dJ`) |

---

## 4. In 3D and 4D

[Derived throughout; S5 for the general caution that these estimates are
unproved beyond complex quadratics.]

**Use the potential's gradient, not the Jacobian's norm.** With `J_n` the
d x 3 Jacobian of the state w.r.t. the 3D position (d = 3 or 4; for a 4D
iteration sectioned in 3D the columns are the derivatives along the
section's three axes, as `solid-bristorbrot.rhai` carries `m1, m2, m3`):

    grad_pos log e_n = J_n^T u / e_n,     |J_n^T u|^2 = sum_i (m_i . u)^2

`|J_n^T u|` is the exact gradient magnitude; `||J_n||` (Frobenius or largest
singular value) only bounds it from above. With `J_n` itself (not the
difference below) the gap is not a constant factor: **when the roots form a manifold** -- a real-coefficient polynomial
in quaternions keeps every complex slice `R + R u`, so the quaternion
Newton map is the complex one revolved about the real axis and each non-real
root is a 2-sphere of roots -- the Jacobian has two neutral directions
(eigenvalue 1 along the root sphere) and its norm stays O(1), so
`e/||J||` goes to 0 as the orbit converges, while `J^T u` (u normal to the
root sphere) shrinks with the error and keeps the ratio band-free.
**[Checked]** in `quat_basin_check.py` (section 5), which also shows the
difference `dJ = J_n - J_{n-1}` cancels the neutral directions by itself.

**Successive differences** are the practical form in any dimension: with
`dz = z_n - z_{n-1}`, `dJ = J_n - J_{n-1}`, `v = |dz|`, `u = dz/v`:

    super-attracting:  d ~ 0.5 * v * log(1/(A v)) / |dJ^T u|     (A ~ |a|)
    attracting:        d ~ s * v / |dJ^T u|                       (s a scale)

No root is needed; `v ~ e_{n-1}` for super-attracting and `(1 - lambda) e_{n-1}`
for linear (cancelled by `dJ`).

**Estimating the regime from the orbit** (all [Derived]):

- order: `q = log(v_n/v_{n-1}) / log(v_{n-1}/v_{n-2})` -> k (super) or 1 (linear);
- linear multiplier: `|lambda| ~ v_n/v_{n-1}`, or `exp(ctx.growth)` -- once
  the orbit is near the attractor, a pass's tangent growth is the dominant
  eigenvalue of `f'` there;
- quadratic scale: `|a| ~ v_n / v_{n-1}^2`;
- a cycle of period p: everything over p steps (`z_n - z_{n-p}`, `J_n - J_{n-p}`),
  the multiplier the product over the cycle.

These estimates are noisy in f32 once `v` nears ~1e-6; read them at the pass
where `v` first falls below the solid's threshold.

**Non-conformality.** For a general 3D/4D map no Koebe theorem holds; the
gradient estimate is the first-order distance to the level set and can
overshoot where level sets curve (S5's "only approximations"). Combined with
the spots and holes above, **a basin DE is a step length, not a bound** --
hence the signed distance and the `"inside"` march.

---

## 5. Numerical check [Checked]

Float64 Python, not the engine; scripts in `scripts/research/`
(`basin_de_check.py`, `quat_basin_check.py`). "True" distance: the nearest point with a
different basin label, searched along 64 directions at 300 geometric radii
(1e-6..1), so it is itself an upper estimate within ~3%. Random start
points in [-1.5, 1.5]^2 (^3), each iterated until the error falls below
`eps`; the table gives estimate / true distance.

**Newton on z^3 - 1 (super-attracting, k = 2, |a| = 1), 150 points each:**

| estimate | eps | p5 | median | p95 | max | p95/p5 |
|---|---|---|---|---|---|---|
| A: `e/|J|` (the heuristic) | 0.1 | 0.133 | 0.248 | 0.432 | 0.529 | 3.2 |
| A | 1e-3 | 0.052 | **0.097** | 0.144 | 0.159 | 2.8 |
| B: `0.5 e ln(1/e)/|J|` | 0.1 | 0.260 | 0.443 | 0.573 | 0.627 | 2.2 |
| B | 1e-3 | 0.271 | **0.438** | 0.556 | 0.593 | 2.1 |
| C: `sinh(g)/(2|grad g|)` | 0.1 | 0.355 | 0.461 | 0.577 | 0.628 | 1.6 |
| C | 1e-3 | 0.368 | **0.459** | 0.557 | 0.593 | 1.5 |

- **A's scale depends on where the iteration stops** (median 0.25 at
  eps = 0.1, 0.10 at eps = 1e-3): the band dependence of 3.1. Between
  neighbouring rays that stop one iteration apart it jumps by 2x.
  **B and C do not** (0.44 / 0.46 at both thresholds): the log factor makes
  the estimate a function of the point, not of the stopping rule.
- **B and C never exceeded the true distance** (max 0.63) -- consistent with
  the 1D Koebe argument (C between 1/4 and 1 of the distance in the
  immediate basin; the few values below 1/4 are outside it or are the
  search's resolution). `0.5 g/|grad g|` is a safe sphere-tracing step here
  without a fudge factor.
- **C fixes the low tail near the roots**: grouped by iteration count, B is
  0.22-0.28 of the distance for points converging in 1-2 iterations, C
  0.41-0.45; from n >= 4 they agree (g small, sinh g ~ g). Min over
  points: B 0.039, C 0.18.

**Relaxed Newton on z^3 - 1 (linear, 120 points each), `e/|J|`:**

| h (lambda = 1 - h) | p5 | median | p95 | max | p95/p5 |
|---|---|---|---|---|---|
| 0.7 (0.3) | 0.142 | 0.405 | 0.914 | **1.355** | 6.4 |
| 1 + 0.3i (-0.3i) | 0.134 | 0.374 | 0.662 | **1.258** | 4.9 |

No banding (no trend with n beyond noise), but twice the scatter of B and
**overestimates** in the upper tail (max 1.36x the distance): not a safe step,
as S2 found.

**Quaternion Newton on q^3 - 1, 3D section (real, i, j), 120 points,
4x3 Jacobian (central differences of the map, carried by the chain rule),
eps = 1e-3, difference form (`v = |z_n - z_{n-1}|`, `dJ = J_n - J_{n-1}`):**

| estimate | p5 | median | p95 | max |
|---|---|---|---|---|
| `0.5 v ln(1/v) / |dJ^T u|` (gradient) | 0.262 | **0.452** | 0.567 | 0.584 |
| `0.5 v ln(1/v) / ||dJ||_F` (norm of the difference) | 0.186 | 0.320 | 0.401 | 0.413 |
| `v / ||J_n||_F` (error over the Jacobian's norm) | 7.8e-6 | 0.0013 | 1.1e3 | 1.75e4 |

- The real-coefficient quaternion map keeps every complex slice, so this
  solid is the 2D picture revolved and the true distance is known exactly
  from the 2D search. The gradient-form estimate reproduces the 2D
  statistics (median 0.45 vs 0.44).
- **Error over the Jacobian's norm is unusable here** (spread 1e8): the root
  2-spheres leave two neutral directions, `||J_n||` stays O(1) while the
  error shrinks. The *difference* `dJ` cancels the neutral directions (a
  column along the root sphere stops changing), so even its norm works,
  0.7x the gradient form; `dJ^T u` is the tighter of the two.
- If the Quaternion Basins solid divides by the norm of `J_n` and its roots
  are isolated (non-real coefficients), it sees only the banding problem;
  if its roots form spheres, the difference form or `J^T u` is required.
  (Its source is not in the repository, so I could not tell which.)

---

## 6. Recommendation for the engine

### 6.1 What the engine already has (read in the repository)

- **`INFO.march: "inside"`** (ESCAPE.md, *A Rhai solid*): stops only where
  the distance is <= 0, steps at least a pixel, crawls, refines the hit back
  to where the ray entered (`ifs_refine`) and takes the normal there -- "such a
  distance should be signed". This is the right march for a basin solid with
  the signs below.
- **The derived tangent** (`lang::derive::with_tangent`, ESCAPE.md *A tangent
  and the chaos indicators*): the compiler differentiates `step`, normalises
  the tangent every pass by `N` (its largest entry, floored at 1e-20) and sums
  `ln N` -- i.e. it already keeps the Jacobian **in log scale**, which is what a
  convergent map needs (its Jacobian underflows f32 within a few passes of
  converging). `ctx.growth` (this pass's `ln N`) near an attractor reads
  `ln |lambda|` -- the multiplier the linear estimate wants.
- **But not for solids.** `INFO.tangent` is accepted for `EntryKind::Formula`
  and `EntryKind::Field` only (`src/lang/rhai.rs` ~1885; a solid's `INFO` keys
  are `title, id, name, description, author, authors, radius, depth, march,
  coloring, slow`), and it seeds one complex or one/two numbers (a 2x2 block).
  A solid's Jacobian is carried by hand, as `solid-bristorbrot.rhai` carries
  three quaternion columns `m1, m2, m3` with a shared rescale `wt` -- which
  only rescales on growth (> 1e10), not on the shrinking a convergent orbit
  does.
- Missing: the attractor's multiplier / convergence order as engine values,
  a convergent smooth count, and a distance helper.

### 6.2 Tier 0 -- documentation and an example (no engine change)

Document the recipe in ESCAPE.md (*A Rhai solid*), and ship an example
(`assets/formulas/solid-newton-basins.rhai` or similar) that does the
following (pseudocode in the language's shape -- `dmap`, `map`, `sq`,
`root_label`, `BALL` stand for the solid's own pieces; untested):

```
// state: z (quat), zp (previous z), m1..m3 (tangent columns: dz/dpos.x,y,z),
//        p1..p3 (previous columns), ls (log scale of the columns), lab (root label)
fn step(s, p) {
    s.zp = s.z;  s.p1 = s.m1;  s.p2 = s.m2;  s.p3 = s.m3;
    // columns through the map's derivative (by hand, or by vary-free algebra)
    s.m1 = dmap(s.z, s.m1);  s.m2 = dmap(s.z, s.m2);  s.m3 = dmap(s.z, s.m3);
    s.z = map(s.z);
    // rescale both ways: a converging orbit SHRINKS its tangent
    let big = max(length(s.m1), max(length(s.m2), length(s.m3)));
    if big > 1e10 || big < 1e-10 { /* divide m and p by big; s.ls += ln(big) */ }
    s
}
fn escaped(s, p) { length(s.z - s.zp) < p.eps }            // eps ~ 1e-3
fn distance(s, p) {
    let dz = s.z - s.zp;  let v = length(dz);
    if v >= p.eps { return 0.0; }                           // never converged: on the surface
    let u = dz / v;
    let g = sqrt(sq(dot(s.m1 - s.p1, u)) + sq(dot(s.m2 - s.p2, u)) + sq(dot(s.m3 - s.p3, u)));
    // quadratic roots: 0.5 v ln(1/(A v)) / g ; linear roots: s_lin * v / g
    let d = 0.5 * v * ln(1.0 / (p.a * v)) / max(g, 1e-30) * exp(-s.ls);
    let d = min(d, 0.1 * BALL);
    if root_label(s.z) == p.which { -d } else { d }        // signed by basin
}
const INFO = #{ ..., march: "inside" };
```

What it buys: band-free steps and normals (3.1), correctness with root
spheres (`J^T u`, section 4), no root needed (differences), no f32 underflow
(two-sided rescale), and false surfaces impossible (sign + `"inside"`).
`A` is `|a|`: for Newton on `z^p - c`, `(p - 1)/(2|z*|)` (Makin's scale);
otherwise a parameter or the estimate `v_n / v_{n-1}^2`.

### 6.3 Tier 1 -- `INFO.tangent` for solids

Accept `tangent: ["z"]` in a solid with `z` a `vec3` or `quat`, **rooted at
the position** (three seeds: the columns `dz/dpos`, through whatever `start`
does -- a 4D section's embedding included), carried by the existing derive
pass with its log scale. That removes the hand-carried columns (three
derivative evaluations a step written by hand; bristorbrot's comment notes
the cost) and the rescale bookkeeping. Generalising the seed block from 2x2
to d x 3 is the main work; the normalisation (`N` = largest entry, `ln N`
summed) is unchanged.

Expose, in `distance` (and `step`):

- `ctx.stretch(u)` -> `ln |J^T u|` for a state-space vector `u` (the log of the
  gradient magnitude of `u . z` w.r.t. the position) = the summed `ln N` plus
  `ln |block^T u|`. One accessor serves every potential-based DE, escape-time
  ones included (`log d = ln(0.5 r ln r) - ctx.stretch(z / r)`), and it is
  the exact gradient, not the norm bound.
- `ctx.stretch_prev(u)` or `ctx.dstretch(u)` -> the same for `J_n - J_{n-1}`, the
  difference form (the engine keeps the previous pass's block).
- `ctx.growth` already gives the per-pass multiplier.

### 6.4 Tier 2 -- a built-in basin distance

`basin_distance()` (or `ctx.basin_distance`), legal in a solid's `distance`
when the solid declares a tangent, computing in logs:

    v      = |z_n - z_{n-1}|            (or over p steps for a period-p cycle)
    u      = (z_n - z_{n-1}) / v
    lnw    = ln |(J_n - J_{n-1})^T u|   (summed ln N + the block's)
    q      = ln(v_n / v_{n-1}) / ln(v_{n-1} / v_{n-2})        -- the order
    if q > 1.5 (super-attracting, order k ~ round(q)):
        A    = v_n / v_{n-1}^k  (clamped)          -- or INFO / a parameter
        ln d = ln 0.5 + ln v + ln(ln(1/(A v))) - lnw
    else (linear):
        ln d = ln v - lnw                          -- times a scale, see 3.2
    d = min(exp(ln d), cap)                        -- cap: a fraction of the ball

evaluated **at the pass where `v` first falls below the solid's threshold**
(the engine records `v`, `u`-projection and the three last `v`s then, so a
solid may iterate on for colouring without the f32 floor spoiling the
estimate). It returns the unsigned distance; the solid signs it by basin.
Optionally:

- `ctx.converge_count`: the smooth count of 3.3 from the same quantities
  (for colourings: matches the distance's bands);
- `ctx.order` (`q`), `ctx.multiplier` (`exp(ctx.growth)` or `v_n/v_{n-1}`) for
  colourings and diagnostics;
- the sinh correction for small `n` (`d *= sinh(g)/g`, `g = k^-n ln(1/(A v))`),
  which removes the spot at the root itself and, in 1D, in the immediate
  basin; it needs the true pass count `n`, so it belongs in the engine.

### 6.5 What not to promise

- No basin DE here is a proven bound in 3D/4D; keep `"inside"` the
  recommended march for basin solids and say so in the docs. `"near"` with a
  fudge (0.5-0.8) is plausible for super-attracting roots with the band-free
  form, not for linear ones.
- Linear (relaxed, multiple-root) basins keep the spots at preimages of the
  attractor (S2); the sign makes them cost steps, not false surfaces.
- Free critical points give holes (infinite estimates): the cap is
  required, not optional.
- Item 1 of the feedback (`ctx.period` one short) matters for cycles: a
  helper working over p steps must get p right (S6's caveat: a period read as
  a multiple overestimates).
