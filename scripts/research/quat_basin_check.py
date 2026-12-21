"""Quaternion Newton for q^3 - 1 on the 3D section (real, i, j): the 4x3 Jacobian.

Real coefficients keep each complex slice, so the solid is the 2D Newton fractal
revolved about the real axis and the true 3D distance is the 2D distance of
(x, sqrt(y^2 + z^2)). Compares an estimate built from the Jacobian's norm with
one built from the potential's gradient J^T u.
"""
import numpy as np
from basin_de_check import true_distance

def qmul(a, b):
    a0, a1, a2, a3 = a
    b0, b1, b2, b3 = b
    return np.array([a0*b0 - a1*b1 - a2*b2 - a3*b3,
                     a0*b1 + a1*b0 + a2*b3 - a3*b2,
                     a0*b2 - a1*b3 + a2*b0 + a3*b1,
                     a0*b3 + a1*b2 - a2*b1 + a3*b0])

def qinv(a):
    return np.array([a[0], -a[1], -a[2], -a[3]]) / np.dot(a, a)

ONE = np.array([1.0, 0, 0, 0])

def N(q):
    q2 = qmul(q, q)
    f = qmul(q2, q) - ONE
    fp = 3.0 * q2
    return q - qmul(f, qinv(fp))

def DN(q, h=1e-6):
    cols = []
    for k in range(4):
        d = np.zeros(4); d[k] = h
        cols.append((N(q + d) - N(q - d)) / (2 * h))
    return np.stack(cols, axis=1)  # 4x4

def estimates(pos, eps):
    q = np.array([pos[0], pos[1], pos[2], 0.0])
    J = np.zeros((4, 3)); J[0, 0] = J[1, 1] = J[2, 2] = 1.0
    qprev, Jprev = q, J
    for n in range(1, 300):
        qprev, Jprev = q, J
        J = DN(q) @ J
        q = N(q)
        dz = q - qprev
        v = np.linalg.norm(dz)
        if v < eps:
            u = dz / v
            dJ = J - Jprev
            g_grad = np.linalg.norm(dJ.T @ u)         # |grad v|
            g_norm = np.linalg.norm(dJ)               # Frobenius norm instead
            L = np.log(1.0 / v)
            return n, 0.5 * v * L / g_grad, 0.5 * v * L / g_norm, v / np.linalg.norm(J)
    return None

if __name__ == "__main__":
    rng = np.random.default_rng(3)
    rows = []
    while len(rows) < 120:
        pos = rng.uniform(-1.5, 1.5, 3)
        est = estimates(pos, 1e-3)
        if est is None:
            continue
        z2d = complex(pos[0], np.hypot(pos[1], pos[2]))
        d = true_distance(z2d, 1.0)
        if not np.isfinite(d):
            continue
        rows.append((est[0], est[1] / d, est[2] / d, est[3] / d))
    rows = np.array(rows)
    for ci, name in [(1, "0.5 v ln(1/v) / |dJ^T u|"), (2, "0.5 v ln(1/v) / |dJ|_F"), (3, "e/|J|_F (norm heuristic)")]:
        x = rows[:, ci]
        print(f"{name:28s} est/true p5={np.percentile(x,5):.3g} median={np.median(x):.3g} p95={np.percentile(x,95):.3g} max={x.max():.3g}")
        print(f"   corr(n, log ratio) = {np.corrcoef(rows[:,0], np.log(x))[0,1]:+.2f}")
