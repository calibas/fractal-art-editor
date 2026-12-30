/// Angle-rotated radial clip using the same four-shape blender as `z`
/// (hypergon, star, lituus, super-shape). Computes `total` at the input
/// angle `a`; if `|p| ≤ total` (the input is inside the shape), rotates the
/// angle by `angle` to get `a2`, computes `total2` at `a2`, and emits a new
/// point at radius `total2 · |p| / total` in the rotated direction `a2`.
/// Points outside the shape pass through unchanged. Effectively shears the
/// inside of the four-shape silhouette by a constant rotation.
///
/// # Authors
/// - Michael Faber

// W (Faber), the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    angle: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "Angle",
        hint: "Turns the picture.",
    },
    hypergon: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Hypergon",
        hint: "How strongly the hypergon shows. 0 is off.",
    },
    hypergon_n: #{
        value: 4, min: 1, max: 50,
        caption: "Hypergon N",
        hint: "How many sides the hypergon has.",
    },
    hypergon_r: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Hypergon R",
        hint: "How far the hypergon's sides curve.",
    },
    star: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Star",
        hint: "How strongly the star shows. 0 is off.",
    },
    star_n: #{
        value: 5, min: 1, max: 50,
        caption: "Star N",
        hint: "How many points the star has.",
    },
    star_slope: #{
        value: 2.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "Star Slope",
        hint: "How pointed the star's arms are.",
    },
    lituus: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Lituus",
        hint: "How strongly the spiral shows. 0 is off.",
    },
    lituus_a: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Lituus A",
        hint: "How fast the spiral closes in on the center.",
    },
    super_shape: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Super",
        hint: "How strongly the lobed shape shows. 0 is off.",
    },
    super_m: #{
        value: 1.0, min: -50.0, max: 50.0, free: true,
        caption: "Super M",
        hint: "How many lobes the shape has.",
    },
    super_n1: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Super N1",
        hint: "How puffy or sharp the shape is. Small values are sharper.",
    },
    super_n2: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "Super N2",
        hint: "Changes one half of each petal.",
    },
    super_n3: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Super N3",
        hint: "Changes the other half of each petal.",
    },
};

const INFO = #{ title: "W (Faber)", name: "rhai_w", category: "advanced_2d", phase: "any" };

fn prepare(p) {
    let hypergon_r = p.hypergon_r;
    let hypergon_n = to_float(p.hypergon_n);
    let star_n = to_float(p.star_n);
    let star_slope = p.star_slope;
    let lituus_a = p.lituus_a;
    let super_m = p.super_m;
    let super_n1 = p.super_n1;
    #{ hypergon_d: sqrt(1.0 + hypergon_r * hypergon_r), d1: hypergon_n, lituus_a_neg: -lituus_a, d3: star_n, star_slope_t: tan(star_slope), super_m4: super_m * 0.25, super_n1_neg: -1.0 / (super_n1 + 1.0e-7) }
}

fn w_blend_total(a, hypergon, star, lituus, super_w, super_n2, super_n3, hypergon_d, hypergon_n, lituus_a_neg, star_n, star_slope_t, super_m4, super_n1_neg) {
    let pi = 3.14159265358979;
    let two_pi = 6.28318530717959;
    let total = 0.0;
    if (hypergon != 0.0 && hypergon_n > 0.0) {
        let safe_n = max(1.0, hypergon_n);
        let temp1 = (abs(a) - to_float(floor(abs(a) / (two_pi / safe_n))) * (two_pi / safe_n)) - pi / safe_n;
        let t = tan(temp1);
        let temp2 = t * t + 1.0;
        let h_d_sq = hypergon_d * hypergon_d;
        if (temp2 >= h_d_sq) {
            total = total + hypergon;
        } else {
            let safe_t2 = max(1.0e-30, temp2);
            total = total + hypergon * (hypergon_d - sqrt(max(0.0, h_d_sq - temp2))) / sqrt(safe_t2);
        }
    }
    if (star != 0.0 && star_n > 0.0) {
        let safe_n = max(1.0, star_n);
        let inner = (abs(a) - to_float(floor(abs(a) / (two_pi / safe_n))) * (two_pi / safe_n)) - pi / safe_n;
        let temp1 = tan(abs(inner));
        let denom = (temp1 + star_slope_t) * (temp1 + star_slope_t);
        let safe_d = max(1.0e-30, abs(denom));
        total = total + star * sqrt(star_slope_t * star_slope_t * (1.0 + temp1 * temp1) / safe_d);
    }
    if (lituus != 0.0) {
        let base = a / pi + 1.0;
        total = total + lituus * pow(max(1.0e-30, abs(base)), lituus_a_neg);
    }
    if (super_w != 0.0) {
        let ang = a * super_m4;
        let s = sin(ang);
        let c = cos(ang);
        let inner = pow(max(1.0e-30, abs(c)), super_n2) + pow(max(1.0e-30, abs(s)), super_n3);
        total = total + super_w * pow(max(1.0e-30, inner), super_n1_neg);
    }
    total
}

fn variation(z, p) {
    let angle = p.angle;
    let hypergon = p.hypergon;
    let star = p.star;
    let lituus = p.lituus;
    let super_w = p.super_shape;
    let super_n2 = p.super_n2;
    let super_n3 = p.super_n3;
    let hypergon_d = p.hypergon_d;
    let hypergon_n = p.d1;
    let lituus_a_neg = p.lituus_a_neg;
    let star_n = p.d3;
    let star_slope_t = p.star_slope_t;
    let super_m4 = p.super_m4;
    let super_n1_neg = p.super_n1_neg;
    let pi = 3.14159265358979;
    let two_pi = 6.28318530717959;
    let a = atan2(z.im, z.re);
    let r_in = sqrt(z.re * z.re + z.im * z.im);
    let a2 = a + angle;
    if (a2 < -pi) {
        a2 = a2 + two_pi;
    }
    if (a2 > pi) {
        a2 = a2 - two_pi;
    }
    let total = w_blend_total(a, hypergon, star, lituus, super_w, super_n2, super_n3, hypergon_d, hypergon_n, lituus_a_neg, star_n, star_slope_t, super_m4, super_n1_neg);
    if (r_in <= total) {
        let total2 = w_blend_total(a2, hypergon, star, lituus, super_w, super_n2, super_n3, hypergon_d, hypergon_n, lituus_a_neg, star_n, star_slope_t, super_m4, super_n1_neg);
        let safe_total = (if abs(total) < 1.0e-30 { 1.0e-30 } else { total });
        let r = total2 * r_in / safe_total;
        return complex(r * cos(a2), r * sin(a2));
    }
    z
}
