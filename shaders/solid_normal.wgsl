// A solid flame's surface normal at a pixel, from the depths about it.
// Spliced into normals.wgsl and shade.wgsl (which fits a pixel that took
// its depth from its neighbours), after their `sp`, `depth_at` and
// `reconstruct`.
//
// A plane fitted to the depths about the pixel, by weighted least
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
// The window is as wide as the depths' NOISE asks, for a slope known to
// `SLOPE_ERROR`: five pixels across where there is none, so that a small
// facet has a side of its own, and up to 61, since a few pixels of a large
// picture, or an early one, span less of the world than the noise. What the
// noise is, `depth_noise` says: not the scatter about the plane, which
// a rough surface has too.
//
// And in w, the pixel's depth, taken to the plane where it lies a little
// off one it plainly belongs to: a depth's own error is enough to put
// a point in its own shadow.
const SLOPE_ERROR: f32 = 0.2;

fn solid_normal(px: i32, py: i32, d: f32) -> vec4<f32> {
    let dust = vec4<f32>(0.0, 0.0, 0.02, d);
    // What has no opacity has no side (`shade.wgsl` believes no more).
    if (opacity_at(px, py) <= 0.0) {
        return dust;
    }
    let pos = reconstruct(f32(px), f32(py), d);
    let across = length(reconstruct(f32(px + 1), f32(py), d).xy - pos.xy);
    let shell = max(sp.surface_thickness, across);
    let noise = depth_noise(px, py, shell);
    if (noise > 2.0 * shell) {
        return dust;
    }
    // The window: its reach in steps, and pixels a step. A slope's error is
    // the noise over the root of the sum of the steps' squares along an
    // axis: 7.07 steps in a 5x5 window, 14 in a 7x7. (A cell's pixels err
    // together: `finest` squared fewer depths.)
    let finest = depth_cell();
    let need = noise * f32(finest * finest) / (SLOPE_ERROR * across * f32(finest));
    var reach = 2;
    var stride = finest;
    if (need > 7.07) {
        reach = 3;
        stride = finest * clamp(i32(ceil(need / 14.0)), 1, 10);
    }
    var fit = solid_plane(px, py, d, reach, stride, shell);
    // A window that loses the plane (a small part, a sharp turn) is no
    // better than a smaller, noisier one.
    if (stride > finest && fit.believed < 0.3) {
        fit = solid_plane(px, py, d, 3, max(stride / 4, finest), shell);
    }
    // depth - d = p.x * ox + p.y * oy + p.z, ox and oy in pixels.
    let p = fit.p;
    let own = p.z / (2.0 * shell);
    let one = smoothstep(0.12, 0.4, fit.believed);
    let settles = one * (1.0 - smoothstep(1.0, 2.0, abs(own)));
    let belief = clamp(max(one * exp(-own * own), settles), 0.02, 1.0);
    let settled = d + p.z * settles;
    let tangent_x = reconstruct(f32(px + 1), f32(py), d + p.x) - pos;
    let tangent_y = reconstruct(f32(px), f32(py + 1), d + p.y) - pos;
    var n = cross(tangent_y, tangent_x);
    // Toward the eye, not the picture's plane: under perspective, a wall off
    // the middle can face the one and not the other, and a side turned from
    // the eye was drawn black.
    let to_eye = vec3<f32>(-sp.perspective_strength * pos.xy, 1.0 - sp.perspective_strength * pos.z);
    if (dot(n, to_eye) < 0.0) {
        n = -n;
    }
    let len = length(n);
    if (len < 1.0e-12) {
        return dust;
    }
    return vec4<f32>(n * (belief / len), settled);
}

// How opaque a pixel's surface is: its depth's four lowest bits, 15 whole
// (solid_surface.wgsl). 1 where there is none.
fn opacity_at(px: i32, py: i32) -> f32 {
    let enc = histogram[sp.depth_word_offset + u32(py) * sp.width + u32(px)];
    if (enc == 0u) {
        return 1.0;
    }
    // The decoded bits: `depth_at`.
    let ord = ~enc;
    let bits = select(~ord, ord ^ 0x80000000u, (ord & 0x80000000u) != 0u);
    return f32(bits & 15u) / 15.0;
}

struct SolidPlane {
    p: vec3<f32>,
    // The share of the window on the plane.
    believed: f32,
}

// The standard deviation of a depth about its surface: from its difference
// with the mean of the two beside it, which a slope does not move, along
// both axes of a 7x7 window. The mean of those, clipped again and again at
// half as much more than itself: the jumps between a surface's facets are
// fewer than its pixels, and fall away; noise is in every one.
fn depth_noise(px: i32, py: i32, shell: f32) -> f32 {
    let c = depth_cell();
    var at: array<f32, 49>;
    for (var i = 0; i < 49; i = i + 1) {
        at[i] = depth_at(px + (i % 7 - 3) * c, py + (i / 7 - 3) * c);
    }
    var mean = 4.0 * shell;
    for (var round = 0; round < 6; round = round + 1) {
        let most = 1.5 * mean;
        var sum = 0.0;
        var n = 0.0;
        for (var i = 7; i < 42; i = i + 1) {
            let x = i % 7;
            let here = at[i];
            if (x == 0 || x == 6 || here > 1.0e37) {
                continue;
            }
            // Past an edge there is no depth, and no jump to count.
            if (max(at[i - 1], at[i + 1]) < 1.0e37) {
                sum = sum + min(abs(at[i - 1] + at[i + 1] - 2.0 * here), most);
                n = n + 1.0;
            }
            if (max(at[i - 7], at[i + 7]) < 1.0e37) {
                sum = sum + min(abs(at[i - 7] + at[i + 7] - 2.0 * here), most);
                n = n + 1.0;
            }
        }
        if (n == 0.0) {
            return 0.0;
        }
        mean = sum / n;
    }
    // The second difference of noise is root six times it, its mean size
    // 0.8 of that; and what six clips take from a normal one's.
    return mean * 0.7;
}

fn solid_plane(px: i32, py: i32, d: f32, reach: i32, stride: i32, shell: f32) -> SolidPlane {
    let side = 2 * reach + 1;
    // In windows' steps, not pixels.
    var p = vec3<f32>(0.0, 0.0, 0.0);
    var believed = 0.0;
    for (var round = 0; round < 3; round = round + 1) {
        var w = 0.0;
        var m = vec3<f32>(0.0, 0.0, 0.0);     // weighted sums of ox, oy, depth
        var xx = 0.0; var xy = 0.0; var yy = 0.0; var xd = 0.0; var yd = 0.0;
        for (var iy = -reach; iy <= reach; iy = iy + 1) {
            for (var ix = -reach; ix <= reach; ix = ix + 1) {
                let there = depth_at(px + ix * stride, py + iy * stride);
                if (there > 1.0e37) {
                    continue;
                }
                let nd = there - d;
                let o = vec2<f32>(f32(ix), f32(iy));
                // The first round knows no plane: farther pixels may
                // differ by more.
                let off = (nd - dot(p.xy, o) - p.z) / (shell * select(1.0, 1.0 + 2.0 * length(o), round == 0));
                let q = 1.0 / (1.0 + off * off);
                let k = q * q;
                w = w + k;
                m = m + k * vec3<f32>(o, nd);
                xx = xx + k * o.x * o.x; xy = xy + k * o.x * o.y; yy = yy + k * o.y * o.y;
                xd = xd + k * o.x * nd; yd = yd + k * o.y * nd;
            }
        }
        if (w < 1.0e-6) {
            break;
        }
        m = m / w;
        let a = xx / w - m.x * m.x; let b = xy / w - m.x * m.y; let c = yy / w - m.y * m.y;
        let e = xd / w - m.x * m.z; let f = yd / w - m.y * m.z;
        let det = a * c - b * b;
        believed = w / f32(side * side);
        if (det < 0.02) {
            // Too few, or in a line: no plane through them.
            believed = 0.0;
            break;
        }
        let g = vec2<f32>(e * c - f * b, f * a - e * b) / det;
        p = vec3<f32>(g, m.z - dot(g, m.xy));
    }
    return SolidPlane(vec3<f32>(p.xy / f32(stride), p.z), believed);
}
