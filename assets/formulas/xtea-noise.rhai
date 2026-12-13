// XTEA Noise: every cell of the plane encrypted. A cell is a pair of
// 32-bit integers -- its column and row, `floor(pixel * Cells)` plus the
// Origin -- and XTEA (Needham and Wheeler, 1997) enciphers the pair under
// a 128-bit key. Its two output words go to the colouring (`aux0`,
// `aux1`; the XTEA Bits colouring draws them): at 32 rounds, noise that
// any change of key turns into other noise; at one to four, the cipher's
// structure before it has mixed.
//
// The key words and the Origin are `u32` parameters, the Seed an `i32`
// (docs/projects/exact-u32-parameters.md): a float holds an integer
// exactly only to 2^24, and a key word is 32 bits, so each is held as two
// 16-bit halves and read back whole, exact on the GPU and in the
// interpreter alike. The panel draws a `u32` in hex, an `i32` as a signed
// decimal; either takes the other's form typed.

const PARAMS = #{
    key0: #{ value: u32(0x243f6a88), caption: "Key 0", hint: "The key's first 32 bits" },
    key1: #{ value: u32(0x85a308d3), caption: "Key 1", hint: "The key's second 32 bits" },
    key2: #{ value: u32(0x13198a2e), caption: "Key 2", hint: "The key's third 32 bits" },
    key3: #{ value: u32(0x03707344), caption: "Key 3", hint: "The key's last 32 bits" },
    rounds: #{ value: 32, min: 1, max: 32, caption: "Rounds", hint: "XTEA's cycles: 32 is the cipher; a few show its structure before it has mixed" },
    cells: #{ value: 16.0, min: 1.0, max: 1000000.0, exponential: true, caption: "Cells", hint: "Cells to a unit of the plane: zooming in shows them larger" },
    origin_x: #{ value: u32(0), caption: "Origin X", hint: "The column the plane's 0 is: the cells are whole numbers, exact to 2^32" },
    origin_y: #{ value: u32(0), caption: "Origin Y", hint: "The row the plane's 0 is" },
    seed: #{ value: i32(0), caption: "Seed", hint: "Mixed into the row before it is enciphered: another noise for each" },
};

const INFO = #{
    title: "XTEA Noise",
    description: "Each cell of the plane enciphered by XTEA under a 128-bit key of four exact 32-bit parameters: noise at 32 rounds, the cipher's structure at a few. Draw it with the XTEA Bits colouring.",
};

fn start(pixel, p) {
    // The cell: whole numbers, wrapping past 2^32 as the cipher's words do.
    let x = u32(floor(pixel.re * p.cells).to_int()) + p.origin_x;
    let y = u32(floor(pixel.im * p.cells).to_int()) + p.origin_y;
    let v0 = x;
    let v1 = y ^ u32(p.seed);
    let sum = u32(0);
    let i = 0;
    while i < p.rounds {
        let a = sum & u32(3);
        let ka = p.key3;
        if a == u32(0) { ka = p.key0; }
        if a == u32(1) { ka = p.key1; }
        if a == u32(2) { ka = p.key2; }
        v0 = v0 + ((((v1 << 4) ^ (v1 >> 5)) + v1) ^ (sum + ka));
        sum = sum + u32(0x9e3779b9);
        let b = (sum >> 11) & u32(3);
        let kb = p.key3;
        if b == u32(0) { kb = p.key0; }
        if b == u32(1) { kb = p.key1; }
        if b == u32(2) { kb = p.key2; }
        v1 = v1 + ((((v0 << 4) ^ (v0 >> 5)) + v0) ^ (sum + kb));
        i = i + 1;
    }
    #{ z: complex(0.0, 0.0), c: pixel, aux0: v0, aux1: v1, aux2: x, aux3: y }
}

// Nothing iterates: the picture is the cipher's output, made in `start`.
fn step(s, p) { s }

fn escaped(s, p) { true }
