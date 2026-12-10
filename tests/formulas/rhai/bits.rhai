// The functions of an int's and a u32's 32 bits (engine-work-plan.md, C4),
// and a colour from hue, saturation and value: each word a literal, so the
// GPU and the interpreter see the same bits.

const INFO = #{ title: "Bits" };

fn start(pixel, p) {
    #{ z: pixel, w: u32(0x9e3779b9), k: 0x7f4a7c15 }
}

fn step(s, p) {
    let w = s.w;
    let k = s.k;
    // An ARX round: add, rotate, xor.
    let r = rotate_left(w + u32(k), 7) ^ rotate_right(w, 13) ^ reverse_bits(w);
    let i = rotate_left(k, 5) ^ reverse_bits(k) ^ rotate_right(k, 30);
    let n = count_ones(r) + 2 * leading_zeros(r) + 3 * trailing_zeros(r) + count_ones(i) + leading_zeros(u32(0)) + trailing_zeros(i);
    let c = hsv(to_float(n % 7) / 7.0, 0.6, 0.9);
    s.w = r;
    s.k = i;
    s.z = s.z * 0.5 + complex(to_float(n) * 0.001 + c.x * 0.01, to_float(to_int(r >> 24)) * 0.0001 + c.y * c.z * 0.01);
    s
}
