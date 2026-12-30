// Escape Count, the built-in colouring's twin: the discrete escape
// count, the classic banded look, `n * scale`.

const PARAMS = #{
    scale: #{
        value: 0.05, min: 0.000001, max: 1.0, exponential: true,
        caption: "Scale",
        hint: "How fast the palette moves from band to band. Smaller gives broader bands; deep zooms need very small values.",
    },
};

const INFO = #{ title: "Escape Count", description: "The number of steps the orbit took to escape, times a scale: the classic banded look.", region: "outside" };

fn finish(s, z, p, ctx) {
    to_float(ctx.numiter) * p.scale
}
