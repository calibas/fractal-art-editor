// Newton's Basins: the points whose Newton iteration for q^3 = c, on
// quaternions, reaches one chosen root -- a basin of attraction, cut by a
// ball, as a solid. Use it from Escape mode ("Use as solid").
//
// The iteration converges rather than escapes, so the distance is not the
// escape-time 0.5 |z| ln|z| / |dz| but its basin counterpart
// (docs/experimental/basin-distance-estimates.md): with v how far the
// last step moved z and u its direction, near a root where Newton
// converges quadratically
//
//     d = 0.5 v ln(1 / (A v)) / |dJ^T u|
//
// dJ the change of the orbit's derivative over the last step (the
// difference needs no root, and with a real c it cancels the directions
// the root sphere leaves unchanged), A = 1 / |c|^(1/3), the quadratic
// constant at the roots. Without the log factor -- the remaining error
// over the derivative, the Distance option's second choice -- the
// estimate halves each time a neighbouring ray needs one more step to
// converge, so the march's steps and the normals come out in bands.
// With a Relaxation other than 1 the roots attract linearly, and the
// estimate is v / |dJ^T u|, which has no log and no bound.
//
// Neither is a bound in 3D: a basin's potential reads 0 at every preimage
// of its root and has no limit at the preimages of a critical point. So
// the distance is signed -- negative in the chosen root's basin, positive
// in the others' -- and `march: "inside"` stops only where it is 0 or
// less: the estimate sets the step, and the surface is where the basin
// changes. A point that has not converged by Levels reads 0, the surface.
//
// The iteration is four-dimensional; the solid is the 3D section (real,
// i, j) at Slice along k. With a real c, the default, q^3 = c has a real
// root and a 2-sphere of roots -- every unit imaginary direction -- so
// Root 2 and Root 3 are the same sphere and the solid is the plane's
// z^3 - 1 picture turned about the real axis. Give c an imaginary part
// and its three roots are apart.
//
// The derivative is carried by hand: the three columns along the
// section's axes, through the map's derivative each step, and the last
// step's, both rescaled together whenever they grow past 1e10 or shrink
// past 1e-10 (a converging orbit shrinks them), the scale kept as its log.

const PARAMS = #{
    c: #{ value: quat(1.0, 0.0, 0.0, 0.0), caption: "C", hint: "The q in q^3 = c: real, i, j, k. Real, the two other roots are a sphere" },
    root: #{ value: 0, caption: "Basin", choices: ["Root 1", "Root 2", "Root 3"], hint: "Whose basin is the solid. Root 1 is c's real cube root's when c is real; Roots 2 and 3 are then the one sphere" },
    relax: #{ value: 1.0, min: 0.2, max: 1.8, caption: "Relaxation", hint: "1 is Newton's method, quadratic at each root; any other value steps that part of the way, and the roots attract linearly" },
    w: #{ value: 0.0, min: -1.5, max: 1.5, caption: "Slice", hint: "Where the 3D section sits along k" },
    eps: #{ value: 0.001, min: 0.00001, max: 0.05, exponential: true, caption: "Converged", hint: "A step that moves z less than this ends the orbit: large enough that f32 resolves it, small enough that the root is near" },
    estimate: #{ value: 0, caption: "Distance", choices: ["Band-free (log)", "Error over tangent"], hint: "The basin distance with its log factor, or without it -- the remaining step over the derivative, which bands" },
    levels: #{ value: 48.0, min: 1.0, max: 64.0, caption: "Levels", hint: "The most steps an orbit takes before it counts as on the surface" },
};

const INFO = #{
    title: "Newton's Basins (Rhai)",
    description: "The basin of one root of q^3 = c under Newton's method on quaternions, as a solid: its distance the band-free basin estimate, signed by basin and marched inside.",
    radius: 2.0,
    march: "inside",
};

// The step without the relaxation's share: q - (q^3 - c) / (3 q^2).
fn newton(q, c) {
    let q2 = q * q;
    q - (q2 * q - c) * inv(q2 * 3.0)
}

// Its derivative along v: the product rule on (q^3 - c) inv(3 q^2), where
// d(inv A) = -inv(A) dA inv(A); quaternions do not commute, so each term
// keeps its order.
fn newton_along(q, v, c) {
    let q2 = q * q;
    let ia = inv(q2 * 3.0);
    let df = v * q2 + q * v * q + q2 * v;
    let da = (v * q + q * v) * 3.0;
    v - (df * ia - (q2 * q - c) * ia * da * ia)
}

// Root k of q^3 = c: c's cube root in its own complex slice, turned by
// k thirds. A real c's slice is taken as (real, i).
fn cube_root(c, k) {
    let b = length(c.v);
    let u = if b > 1.0e-12 { c.v / b } else { vec3(1.0, 0.0, 0.0) };
    let r = sqrt(c.w * c.w + b * b) ** (1.0 / 3.0);
    let t = (atan2(b, c.w) + 6.283185307179586 * k.to_float()) / 3.0;
    quat(r * cos(t), u * (r * sin(t)))
}

fn start(pos, p) {
    let z = quat(pos.x, pos.y, pos.z, p.w);
    #{ z: z, zp: z + quat(1.0e3, 0.0, 0.0, 0.0),
       m1: quat(1.0, 0.0, 0.0, 0.0), m2: quat(0.0, 1.0, 0.0, 0.0), m3: quat(0.0, 0.0, 1.0, 0.0),
       p1: quat(0.0, 0.0, 0.0, 0.0), p2: quat(0.0, 0.0, 0.0, 0.0), p3: quat(0.0, 0.0, 0.0, 0.0),
       ls: 0.0, gone: false }
}

fn step(s, p) {
    let q = s.z;
    // At q = 0 the step has no inverse: the orbit leaves.
    if length(q) < 1.0e-12 {
        s.gone = true;
        s.zp = q;
        s.z = quat(1.0e5, 0.0, 0.0, 0.0);
    } else {
        s.p1 = s.m1;
        s.p2 = s.m2;
        s.p3 = s.m3;
        s.m1 = s.m1 * (1.0 - p.relax) + newton_along(q, s.m1, p.c) * p.relax;
        s.m2 = s.m2 * (1.0 - p.relax) + newton_along(q, s.m2, p.c) * p.relax;
        s.m3 = s.m3 * (1.0 - p.relax) + newton_along(q, s.m3, p.c) * p.relax;
        s.zp = q;
        s.z = q * (1.0 - p.relax) + newton(q, p.c) * p.relax;
        // Rescaled both ways, the last step's columns with them, so their
        // difference keeps its meaning.
        let big = max(length(s.m1), max(length(s.m2), length(s.m3)));
        if big > 1.0e10 || big < 1.0e-10 {
            s.m1 = s.m1 / big;
            s.m2 = s.m2 / big;
            s.m3 = s.m3 / big;
            s.p1 = s.p1 / big;
            s.p2 = s.p2 / big;
            s.p3 = s.p3 / big;
            s.ls = s.ls + ln(big);
        }
    }
    s
}

fn escaped(s, p) {
    s.gone || length(s.z - s.zp) < p.eps || length(s.z) > 1.0e4
}

fn distance(s, p) {
    let dz = s.z - s.zp;
    let v = length(dz);
    if s.gone || v >= p.eps || length(s.z) > 1.0e4 {
        0.0
    } else {
        let u = dz / max(v, 1.0e-30);
        // How fast the potential changes across the step's direction:
        // |dJ^T u|, or |J^T u| for the reading without the difference.
        let g = if p.estimate == 0 {
            let a = dot(s.m1 - s.p1, u);
            let b = dot(s.m2 - s.p2, u);
            let e = dot(s.m3 - s.p3, u);
            sqrt(a * a + b * b + e * e)
        } else {
            let a = dot(s.m1, u);
            let b = dot(s.m2, u);
            let e = dot(s.m3, u);
            sqrt(a * a + b * b + e * e)
        };
        let r = sqrt(dot(p.c, p.c)) ** (1.0 / 3.0);
        let quadratic = (p.relax - 1.0).abs() < 1.0e-6;
        let lead = if p.estimate == 1 {
            // The remaining error: about A v^2 where the roots attract
            // quadratically (the next step's size), v where linearly.
            if quadratic { v * v / max(r, 1.0e-12) } else { v }
        } else if quadratic {
            0.5 * v * ln(1.0 / (v / max(r, 1.0e-12)))
        } else {
            v
        };
        // In logs, the derivative's scale apart: it under- and overflows
        // f32 long before the distance does.
        let d = min(exp(ln(max(lead, 1.0e-30)) - ln(max(g, 1.0e-30)) - s.ls), 0.2);
        // Which root the orbit reached: with a real c, by its real part
        // and its distance from the real axis, which the root sphere shares.
        let target = cube_root(p.c, p.root);
        let near = if length(p.c.v) < 1.0e-12 {
            let dr = s.z.w - target.w;
            let dv = length(s.z.v) - length(target.v);
            sqrt(dr * dr + dv * dv)
        } else {
            length(s.z - target)
        };
        if near < 1.0e-2 { -d } else { d }
    }
}
