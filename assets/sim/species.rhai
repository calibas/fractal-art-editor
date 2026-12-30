// Four (or three) species at once: the balance between them as hue, how
// far from even as brightness.
//
// The Rhai twin of the built-in `species` colouring
// (src/sim/colorings.rs; docs/projects/rhai-plugins.md, P4): the same
// parameters and the same picture.

const PARAMS = #{
    scale: #{
        value: 1.0, min: 0.1, max: 10.0, caption: "Scale",
        hint: "How bright the leading field is.",
    },
    rotate: #{
        value: 0.0, min: 0.0, max: 1.0, caption: "Rotate",
        hint: "Moves the colors around the fields.",
    },
    fields: #{
        value: 0, choices: ["Four", "Three"], caption: "Fields",
        hint: "How many of the fields are colored. Three leaves out the fourth, for the lattice that keeps a memory there.",
    },
};
const INFO = #{
    title: "Four-way mix",
    id: "species",
    description: "The four channels a quarter turn apart around the palette: the hue is which leads, the brightness by how much, and balanced cells go dark. For the coupled Turing lattice.",
};

fn cell_color(cell, p) {
    let s = cell.state;
    let cx = s.x - s.z;
    let cy = s.y - s.w;
    if p.fields == 1 {
        cx = s.x - 0.5 * (s.y + s.z);
        cy = 0.8660254 * (s.y - s.z);
    }
    let hue = fract(atan2(cy, cx) / 6.283185307 + p.rotate);
    let bright = clamp(sqrt(cx * cx + cy * cy) * p.scale, 0.0, 1.0);
    let c = palette(hue);
    rgba(c.x * bright, c.y * bright, c.z * bright, 1.0)
}
