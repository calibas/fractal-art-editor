// XTEA Bits: the XTEA Noise formula's output words as colour. The
// formula leaves the cipher's two 32-bit words in `aux0` and `aux1` (and
// the cell's column and row in `aux2`, `aux3`); this reads one, or the
// two xored, and keeps its top or bottom bits: 1 bit is black and white,
// 8 a palette's 256 steps. A palette across 0 to 1 shows it as the cipher
// gives it.

const PARAMS = #{
    word: #{
        value: 0,
        caption: "Word",
        choices: ["First (v0)", "Second (v1)", "Both, xored", "The cell's column", "The cell's row"],
        hint: "Which number of the formula is drawn.",
    },
    bits: #{ value: 8, min: 1, max: 24, caption: "Bits", hint: "How many colors there are: 1 gives two, 8 gives 256." },
    from: #{
        value: 0,
        caption: "From",
        choices: ["The top", "The bottom"],
        hint: "Which end of the number is shown. With only a few rounds, the bottom shows the most structure.",
    },
};

const INFO = #{
    title: "XTEA Bits",
    description: "The XTEA Noise formula's output words as color: one of them, or both xored, cut to its top or bottom bits.",
};

fn finish(s, z, p, ctx) {
    let w = ctx.aux0;
    if p.word == 1 { w = ctx.aux1; }
    if p.word == 2 { w = ctx.aux0 ^ ctx.aux1; }
    if p.word == 3 { w = ctx.aux2; }
    if p.word == 4 { w = ctx.aux3; }
    // `bits` bits from the top or the bottom, as a share of their range:
    // 0 to just under 1.
    let kept = w >> (32 - p.bits);
    if p.from == 1 { kept = (w << (32 - p.bits)) >> (32 - p.bits); }
    kept.to_float() / 2.0 ** p.bits.to_float()
}
