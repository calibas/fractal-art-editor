// The relief stage's height field lit: a tilt toward a light, or a
// Lambert shade from a light at an elevation, grey about mid-grey for a
// blend over another colouring.
//
// The Rhai twin of the built-in `relief` colouring
// (src/sim/colorings.rs; docs/projects/rhai-plugins.md, P4): the same
// parameters and the same picture. `channel` and `softness` are the
// relief stage's: what it smooths into the height this reads.

const PARAMS = #{
    channel: #{
        value: 0, choices: ["x", "y", "z", "w"], caption: "Height from",
        hint: "Which value is used as the height.",
    },
    softness: #{
        value: 2.0, min: 0.0, max: 8.0, caption: "Softness",
        hint: "How much the relief is smoothed before it is lit. 0 is grainy; 2 gives raised cells with fine texture inside.",
    },
    height: #{
        value: 12.0, min: 0.0, max: 100.0, caption: "Height",
        hint: "How strong the relief is.",
    },
    light: #{
        value: 135.0, min: 0.0, max: 360.0, caption: "Light angle",
        hint: "Where the light comes from, counter-clockwise from the right. From the upper left, detail looks raised; from below, sunken.",
    },
    model: #{
        value: 0, choices: ["Tilt", "Lambert"], caption: "Lighting",
        hint: "How the relief is lit.\nTilt: By slope alone: as bright on one side as it is dark on the other.\nLambert: By a light at the chosen height. The lower it is, the more falls into shadow.",
    },
    elevation: #{
        value: 30.0, min: 1.0, max: 89.0, caption: "Light elevation",
        hint: "How high the light is. For Lambert.",
    },
    shadow: #{
        value: 0.8, min: 0.0, max: 1.0, caption: "Shadow",
        hint: "How dark the side away from the light is.",
    },
    highlight: #{
        value: 0.6, min: 0.0, max: 1.0, caption: "Highlight",
        hint: "How bright the side toward the light is.",
    },
};
const INFO = #{
    title: "Relief",
    id: "relief",
    description: "One channel as a height, smoothed and lit: gray, centered on mid-gray, for the color stack under Hard light, where it shades whatever is beneath. Add it with Add relief.",
};

fn cell_color(cell, p) {
    let gx = -cell.relief.y * p.height;
    let gy = cell.relief.z * p.height;
    let a = p.light * (3.14159265358979 / 180.0);
    let lx = cos(a);
    let ly = sin(a);
    let norm = 1.0 / sqrt(1.0 + (gx * gx + gy * gy));
    let response = (gx * lx + gy * ly) * norm;
    if p.model == 1 {
        let e = clamp(p.elevation, 1.0, 89.0) * (3.14159265358979 / 180.0);
        let se = sin(e);
        let ce = cos(e);
        let lambert = max((gx * (lx * ce) + gy * (ly * ce) + se) * norm, 0.0);
        response = if lambert >= se { (lambert - se) / max(1.0 - se, 0.0001) } else { (lambert - se) / max(se, 0.0001) };
    }
    let hi = clamp(response, 0.0, 1.0) * p.highlight;
    let lo = clamp(-response, 0.0, 1.0) * p.shadow;
    let v = 0.5 + 0.5 * (hi - lo);
    rgba(v, v, v, 1.0)
}
