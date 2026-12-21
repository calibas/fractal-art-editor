"""Numerical check of basin distance estimates on z^3 - 1 (Newton, relaxed Newton).

For sample points in a basin: iterate until |z - root| < eps, carrying J = dz_n/dz_0.
Compare estimates against a brute-force distance to the nearest point with a
different label (basin of another root, or non-convergent).
"""
import numpy as np

ROOTS = np.exp(2j * np.pi * np.arange(3) / 3)


def newton(z, h, maxit=80):
    """Vectorised relaxed Newton for z^3 - 1; returns label (or -1)."""
    z = z.copy()
    with np.errstate(all="ignore"):
        for _ in range(maxit):
            z = z - h * (z**3 - 1) / (3 * z**2)
    d = np.abs(z[..., None] - ROOTS)
    k = np.argmin(d, axis=-1)
    return np.where(np.min(d, axis=-1) < 1e-3, k, -1)


def true_distance(z0, h, ndir=64, nrad=300):
    lab0 = newton(np.array([z0]), h)[0]
    radii = np.geomspace(1e-6, 1.0, nrad)
    th = np.linspace(0, 2 * np.pi, ndir, endpoint=False)
    pts = z0 + radii[None, :] * np.exp(1j * th)[:, None]
    lab = newton(pts, h)
    diff = lab != lab0
    best = np.inf
    for i in range(ndir):
        idx = np.argmax(diff[i])
        if diff[i, idx]:
            best = min(best, radii[idx])
    return best


def estimates(z0, h, eps):
    z = z0
    J = 1.0 + 0j
    errs = []
    for n in range(1, 500):
        fp = 3 * z**2
        f = z**3 - 1
        fpp = 6 * z
        dN = 1 - h * (1 - f * fpp / fp**2)
        J = J * dN
        z = z - h * f / fp
        k = np.argmin(np.abs(z - ROOTS))
        e = abs(z - ROOTS[k])
        errs.append(e)
        if e < eps:
            r = ROOTS[k]
            # a = N''(r)/2 for h=1 is 1/r; for h != 1 the root is linear, lambda = 1 - h
            lam = 1 - h
            A = e / abs(J)
            if abs(lam) < 1e-9:
                L = np.log(1.0 / e)  # |a| = 1 here
                B = 0.5 * e * L / abs(J)
                g = L * 2.0**-n
                C = np.sinh(g) * e * 2.0**n / (2 * abs(J))
            else:
                B = C = np.nan
            return n, A, B, C
    return None


def run(h, eps, nsamp, seed=1):
    rng = np.random.default_rng(seed)
    rows = []
    while len(rows) < nsamp:
        z0 = complex(rng.uniform(-1.5, 1.5), rng.uniform(-1.5, 1.5))
        est = estimates(z0, h, eps)
        if est is None:
            continue
        d = true_distance(z0, h)
        if not np.isfinite(d):
            continue
        rows.append((est[0], est[1] / d, est[2] / d, est[3] / d, d))
    return np.array(rows)


def report(name, rows, cols):
    print(f"== {name}  ({len(rows)} samples)")
    for ci, cname in cols:
        v = rows[:, ci]
        print(f"  {cname:28s} est/true  p5={np.percentile(v,5):.3f} median={np.median(v):.3f} "
              f"p95={np.percentile(v,95):.3f} max={v.max():.3f} min={v.min():.4f}  "
              f"spread p95/p5={np.percentile(v,95)/np.percentile(v,5):.1f}")


if __name__ == "__main__":
    for eps in (1e-1, 1e-3):
        rows = run(1.0, eps, 150)
        report(f"Newton h=1, eps={eps}", rows,
               [(1, "A = e/|J|"), (2, "B = 0.5 e ln(1/e)/|J|"), (3, "C = sinh(g)/(2|grad g|)")])
        # banding: A/true and B/true per n relative to their median at n
        # measure dependence on n: correlation of log ratio with n
        for ci, cname in [(1, "A"), (2, "B"), (3, "C")]:
            c = np.corrcoef(rows[:, 0], np.log(rows[:, ci]))[0, 1]
            print(f"  corr(n, log {cname}/true) = {c:+.2f}")
        for n in sorted(set(rows[:, 0].astype(int))):
            m = rows[:, 0] == n
            if m.sum() >= 5:
                print(f"    n={n:2d} (#{m.sum():3d}): median A/true={np.median(rows[m,1]):.4f}  B/true={np.median(rows[m,2]):.3f}  C/true={np.median(rows[m,3]):.3f}")
    for h in (0.7, complex(1.0, 0.3)):
        rows = run(h, 1e-3, 120)
        report(f"relaxed Newton h={h}, eps=1e-3 (linear, lambda={1-h})", rows, [(1, "A = e/|J|")])
        c = np.corrcoef(rows[:, 0], np.log(rows[:, 1]))[0, 1]
        print(f"  corr(n, log A/true) = {c:+.2f}")
        for n in sorted(set(rows[:, 0].astype(int))):
            m = rows[:, 0] == n
            if m.sum() >= 5:
                print(f"    n={n:2d} (#{m.sum():3d}): median A/true={np.median(rows[m,1]):.3f}")
