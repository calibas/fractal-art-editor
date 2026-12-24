// A solid flame's surface normal at a pixel, from the depths about it.
// Spliced into normals.wgsl (the full-image pass) and shade.wgsl (the
// strip-tiled exports, which have no normals pass), after their `sp`,
// `depth_at` and `reconstruct`.
//
// A plane fitted to the 9x9 depths about the pixel, by weighted least
// squares: each round, a depth counts for less the farther it lies off the
// last round's plane, in shells (`surface_thickness`), so another surface
// beyond an edge drops out while a slope, however steep, stays in.
//
// Returned: the camera-space normal (toward the viewer), its LENGTH how
// far to believe it -- how much of the window lies on the plane, and
// whether the pixel does. Dust, where every pixel's depth is its own, has
// no direction to be lit from, and a normal made of its noise lights it in
// blotches (`shade.wgsl` lights what is not believed evenly).
//
// The window's depths are `stride` pixels apart: the least whose slope
// their scatter about the plane leaves known to `SLOPE_ERROR`. Nine pixels
// of a large picture span less of the world than its depths' own noise.
//
// And in w, the pixel's depth, taken to the plane where it lies a little
// off one it plainly belongs to: a depth's own error is enough to put
// a point in its own shadow.
const SLOPE_ERROR: f32 = 0.03;
const WIDEST: i32 = 8;

fn solid_normal(px: i32, py: i32, d: f32) -> vec4<f32> {
    let pos = reconstruct(f32(px), f32(py), d);
    let across = length(reconstruct(f32(px + 1), f32(py), d).xy - pos.xy);
    let shell = max(sp.surface_thickness, across);
    // depth - d = p.x * ox + p.y * oy + p.z, ox and oy in pixels.
    var p = vec3<f32>(0.0, 0.0, 0.0);
    var believed = 0.0;
    for (var stride = 1; stride <= WIDEST; stride = stride * 2) {
        let fit = solid_plane(px, py, d, stride, shell);
        // A wider window that loses the plane (a small part, a sharp turn)
        // is no better than the noisy one.
        if (stride > 1 && fit.believed < 0.6 * believed) {
            break;
        }
        p = fit.p;
        believed = fit.believed;
        if (fit.error <= SLOPE_ERROR * across) {
            break;
        }
    }
    let own = p.z / (2.0 * shell);
    let one = smoothstep(0.12, 0.4, believed);
    let settles = one * (1.0 - smoothstep(1.0, 2.0, abs(own)));
    let belief = clamp(max(one * exp(-own * own), settles), 0.02, 1.0);
    let settled = d + p.z * settles;
    let tangent_x = reconstruct(f32(px + 1), f32(py), d + p.x) - pos;
    let tangent_y = reconstruct(f32(px), f32(py + 1), d + p.y) - pos;
    var n = cross(tangent_y, tangent_x);
    if (n.z < 0.0) {
        n = -n;
    }
    let len = length(n);
    if (len < 1.0e-12) {
        return vec4<f32>(0.0, 0.0, 0.02, d);
    }
    return vec4<f32>(n * (belief / len), settled);
}

struct SolidPlane {
    p: vec3<f32>,
    // The share of the window on the plane, and the standard error of its
    // slope, in depth a pixel.
    believed: f32,
    error: f32,
}

fn solid_plane(px: i32, py: i32, d: f32, stride: i32, shell: f32) -> SolidPlane {
    var depths: array<f32, 81>;
    for (var i = 0; i < 81; i = i + 1) {
        depths[i] = depth_at(px + (i % 9 - 4) * stride, py + (i / 9 - 4) * stride) - d;
    }
    // In windows' steps, not pixels.
    var p = vec3<f32>(0.0, 0.0, 0.0);
    var believed = 0.0;
    var scatter = 0.0;
    for (var round = 0; round < 5; round = round + 1) {
        var w = 0.0;
        var m = vec3<f32>(0.0, 0.0, 0.0);     // weighted sums of ox, oy, depth
        scatter = 0.0;
        var xx = 0.0; var xy = 0.0; var yy = 0.0; var xd = 0.0; var yd = 0.0;
        for (var i = 0; i < 81; i = i + 1) {
            let nd = depths[i];
            if (nd > 1.0e37) {
                continue;
            }
            let o = vec2<f32>(f32(i % 9 - 4), f32(i / 9 - 4));
            // The first round knows no plane: farther pixels may differ by
            // more.
            let r = nd - dot(p.xy, o) - p.z;
            let off = r / (shell * select(1.0, 1.0 + 2.0 * length(o), round == 0));
            let q = 1.0 / (1.0 + off * off);
            let k = q * q;
            w = w + k;
            scatter = scatter + k * r * r;
            m = m + k * vec3<f32>(o, nd);
            xx = xx + k * o.x * o.x; xy = xy + k * o.x * o.y; yy = yy + k * o.y * o.y;
            xd = xd + k * o.x * nd; yd = yd + k * o.y * nd;
        }
        if (w < 1.0e-6) {
            break;
        }
        m = m / w;
        // Six and two thirds: the mean square of a step's distance along
        // one axis, over a whole window.
        scatter = sqrt(scatter / (w * w * 6.667));
        let a = xx / w - m.x * m.x; let b = xy / w - m.x * m.y; let c = yy / w - m.y * m.y;
        let e = xd / w - m.x * m.z; let f = yd / w - m.y * m.z;
        let det = a * c - b * b;
        believed = w / 81.0;
        if (det < 0.02) {
            // Too few, or in a line: no plane through them.
            believed = 0.0;
            break;
        }
        let g = vec2<f32>(e * c - f * b, f * a - e * b) / det;
        p = vec3<f32>(g, m.z - dot(g, m.xy));
    }
    return SolidPlane(vec3<f32>(p.xy / f32(stride), p.z), believed, scatter / f32(stride));
}
