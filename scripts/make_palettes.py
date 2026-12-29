#!/usr/bin/env python3
"""The palette packs made for the app: written from the colours below.

    python scripts/make_palettes.py                 # write the packs
    python scripts/make_palettes.py --check         # fail if a pack on disk differs
    python scripts/make_palettes.py --sheet DIR     # contact sheets to look at (numpy, Pillow)

Every palette here is our own; none was copied from another program or
library. Seven packs are colours picked by eye, evenly spaced unless one
says where it sits (`f0a35e@.8`). `loop(...)` ends on its first colour, so
the palette repeats without a line. The Perceptual pack is drawn as paths
through OKLCh (lightness, chroma, hue), so its lightness climbs evenly, and
is written as the stops that follow the path closely.

The Apophysis packs are not made here: `scripts/regroup_apophysis.py`.
"""
import argparse
import json
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKS = ROOT / "assets" / "palettes" / "packs"
SOURCE = "Made for Fractal Art Editor (scripts/make_palettes.py)"


# ------------------------------------------------------------------ colour

def hex_rgb(h):
    return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))


def to_srgb(v):
    return 12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055


def oklab_linear(L, a, b):
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)


def oklch_rgb(L, C, h):
    """The sRGB colour at lightness `L` and hue `h` (degrees), its chroma
    reduced from `C` only as far as the screen's range needs."""
    a, b = math.cos(math.radians(h)), math.sin(math.radians(h))
    lo, hi = 0.0, C
    inside = lambda c: all(-1e-4 <= v <= 1 + 1e-4 for v in oklab_linear(L, c * a, c * b))
    if inside(C):
        lo = C
    else:
        for _ in range(30):
            mid = (lo + hi) / 2
            lo, hi = (mid, hi) if inside(mid) else (lo, mid)
    return tuple(min(1.0, max(0.0, to_srgb(max(0.0, v)))) for v in oklab_linear(L, lo * a, lo * b))


# ---------------------------------------------------------------- palettes

def picked(name, colours, closed=False):
    words = colours.split()
    if closed:
        words.append(words[0].split("@")[0])
    stops, n = [], len(words) - 1
    for i, w in enumerate(words):
        h, _, at = w.partition("@")
        stops.append((float(at) if at else i / n, hex_rgb(h)))
    assert all(a[0] <= b[0] for a, b in zip(stops, stops[1:])), f"{name}: stops out of order"
    return name, stops


def loop(name, colours):
    return picked(name, colours, closed=True)


def path(name, keys, n=17, straight=False):
    """A palette through `keys`, (L, C, h) evenly spaced, in `n` stops: by
    way of the hues between them, or `straight` across (OKLab), as a
    palette that passes through white must, or it picks up those hues."""
    stops = []
    for i in range(n):
        t = i / (n - 1)
        x = t * (len(keys) - 1)
        k = min(int(x), len(keys) - 2)
        f = x - k
        if straight:
            (La, Ca, ha), (Lb, Cb, hb) = keys[k], keys[k + 1]
            at = lambda C, h, fn: C * fn(math.radians(h))
            a, b = (at(Ca, ha, fn) + (at(Cb, hb, fn) - at(Ca, ha, fn)) * f for fn in (math.cos, math.sin))
            stops.append((t, oklch_rgb(La + (Lb - La) * f, math.hypot(a, b), math.degrees(math.atan2(b, a)))))
        else:
            stops.append((t, oklch_rgb(*(p + (q - p) * f for p, q in zip(keys[k], keys[k + 1])))))
    return name, stops


PACK_LIST = [
    ("classic", "Classic Fractal", "Many-coloured palettes in the spirit of deep zooms: each repeats without a line", [
        loop("Peacock", "021a1c 04606b@.2 12b5a6@.4 e9d66b@.55 b8562b@.7 3b1454@.86"),
        loop("Rose Window", "12040f 6a1240@.2 e4587a@.4 ffe3c8@.56 4c7fb8@.74 10204a@.9"),
        loop("Cobalt and Amber", "070d33 1746a8@.18 5fb0f0@.34 fdf8e4@.48 ffb52e@.62 a33a0c@.78 2a0a16@.9"),
        loop("Emerald Halo", "03170f 0c6b45@.2 57d98a@.38 f6ffd9@.52 f2b53c@.66 7a2b1e@.82"),
        loop("Violet Halo", "0e0624 4a1f9e@.2 a56bff@.38 fff0fb@.52 ff8fa8@.66 7a1b4d@.82"),
        loop("Twilight Bands", "0b1236 4b2a7b@.18 c2517f@.36 ffc79a@.52 f3f3d2@.62 3f9d9b@.8"),
        loop("Stained Window", "1a0508 c0202c f4b52c 1d1206 2f8f4a a7e0d2 0a1530 2b5fd0 c98be0"),
        loop("Firecracker", "050208 7a0c12@.16 ef3b1d@.3 ffc637@.42 fffbe8@.5 5fb7ef@.64 1b3fa3@.8"),
        loop("Carnival Night", "2d0a4e e0218a ff9a3c fff07a 38c98f 1f77d0"),
        loop("Full Spectrum", "e8303a f59a23 f2e33a 3fc05a 2aa6d8 4a4fd6 b43cc4"),
        loop("Tropic Lagoon", "04203a 0a7ea4 4fe0c8 fbf7c9 ff8f6b 8c2f6b"),
        loop("Harlequin", "101010 d8343f f7e6c4 101a3a 2f86c9 f4f0df 14361f 4fae62 f5c84a"),
        loop("Moth Wing", "17110d 6b4a35 d8b98a f8efd8 8fa3a0 3b4a57"),
        loop("Seahorse Valley", "06102b 12517d 38b6b0 e6f3b0 f09b4a 9c2f3f 2c0f33"),
        loop("Lantern Parade", "140a26 7d1f57 f0544f ffd166 fff6da 53b8a6 164a63"),
    ]),
    ("perceptual", "Perceptual", "Even steps of lightness, for shading that shows shape rather than bands", [
        path("Harbor Night", [(.14, .05, 285), (.38, .13, 280), (.55, .12, 232), (.74, .13, 185), (.92, .15, 110)]),
        path("Coalfire", [(.10, .02, 20), (.34, .13, 25), (.56, .19, 35), (.76, .16, 65), (.96, .07, 98)]),
        path("Desert Bloom", [(.14, .07, 290), (.36, .16, 315), (.56, .19, 360), (.76, .14, 405), (.95, .07, 450)]),
        path("Heather Hill", [(.14, .05, 300), (.36, .13, 300), (.58, .15, 312), (.78, .10, 325), (.96, .02, 340)]),
        path("Blueprint", [(.13, .05, 262), (.35, .13, 262), (.57, .14, 250), (.77, .10, 232), (.97, .02, 215)]),
        path("Fern Shade", [(.13, .04, 165), (.34, .09, 158), (.55, .13, 148), (.76, .15, 128), (.96, .07, 108)]),
        path("Rosewood", [(.13, .04, 10), (.34, .12, 12), (.55, .15, 18), (.76, .11, 35), (.96, .04, 70)]),
        path("Slate Roof", [(.12, .015, 260), (.33, .03, 255), (.54, .03, 240), (.75, .02, 220), (.97, .008, 100)]),
        path("Kelp Forest", [(.13, .05, 240), (.34, .08, 205), (.55, .10, 170), (.76, .13, 130), (.96, .10, 105)]),
        path("Inkwell to Gold", [(.12, .05, 275), (.34, .08, 270), (.55, .04, 200), (.76, .12, 88), (.96, .08, 98)]),
        path("Teal to Rust", [(.32, .08, 200), (.62, .10, 195), (.96, .015, 100), (.66, .14, 52), (.36, .12, 35)], straight=True),
        path("Blue to Red", [(.32, .15, 262), (.62, .13, 248), (.96, .01, 100), (.66, .15, 28), (.36, .15, 25)], straight=True),
        path("Violet to Green", [(.32, .15, 300), (.62, .13, 308), (.96, .015, 100), (.66, .13, 148), (.36, .10, 152)], straight=True),
        path("Even Hue Wheel", [(.74, .125, 20), (.74, .125, 110), (.74, .125, 200), (.74, .125, 290), (.74, .125, 380)], n=25),
        path("Day and Night", [(.16, .06, 275), (.52, .13, 250), (.95, .04, 215), (.95, .05, 95), (.56, .15, 40), (.16, .06, -85)], n=26),
    ]),
    ("nature", "Nature", "Skies, seas, woods, stone and wings", [
        loop("Aurora", "05071a 14305e@.2 1fb58f@.42 d9fbb8@.58 8e5bd6@.76 2b1149@.9"),
        loop("Deep Lagoon", "03121e 0a4a5c@.2 1fa39a@.42 c8f2d0@.6 f6c667@.78 6b2d1a@.9"),
        loop("Glacier", "061326 1d4e89@.25 7fc4e8@.5 fafdff@.68 9aa8c9@.84"),
        loop("Orchid", "1a0b2e 5b2a86@.22 c77ddb@.45 fff1e6@.62 f0a35e@.8"),
        picked("Sandstone", "3b1f14 9c5a34@.25 e3b57e@.5 fbefd9@.7 6e8c94@.88 24414b"),
        picked("Autumn Maple", "1d0f0a 5e1a12 b5361b e8812a f6c94f 8a8b3a 2f3d1f"),
        picked("Coral Reef", "052c3f 0c7c8c 5fd0c0 fbe9d0 ff9a7a e4506b 7a1f52"),
        loop("Wildflower Meadow", "1f3b1a 5e8f34 c9d66b fff3c2 f2a0b8 a25bb5 3c3a78"),
        picked("Cloud Forest", "07140c 12402a 2b7a3f 78b83e d6e67a f2f5d0"),
        loop("Desert Dusk", "2a1238 7b2d58 d85a4a f7a65a fbe0a8 7f8fb0 2c3563"),
        loop("Storm Front", "10151c 34465a 7590a6 d9e2e4 b9a77c 4c4a45"),
        picked("Morning Mist", "2c3e50 5f7f8f a3bdbf e3e6d8 f7d9b8 e9a48c"),
        loop("Volcanic Shore", "0b0b10 33303a 8a2f1f f2702c ffd9a0 6fa5a8 1c3a46"),
        loop("Lavender Field", "1e1a3c 5a4a9c a68fdc efe3f7 cfd59a 5f7a44"),
        loop("Morpho Wing", "04060f 0a2a7a 1470d8 4fd0f5 e2fbff 2a5a9a"),
        picked("Tide Pool", "0a1f2e 1c5560 4a9d8e c4d8a0 f0d9b0 c97b6a 5a2f4a"),
    ]),
    ("metals", "Metals", "Polished, rusted, heated and iridescent", [
        picked("Verdigris", "0d2b2a 1f6f63@.2 7ccba8@.45 f4ebcb@.62 c98a3c@.8 4a2411"),
        picked("Zircon", "000000 4a2006@.22 e09a1e@.38 fff4c4@.497 0b1c52@.503 2a7fd0@.7 01020c"),
        loop("Old Gold", "1c1004 6b4310@.22 c8912c@.42 fff0b8@.56 d9a441@.68 6e3f12@.86"),
        loop("Rose Gold", "2a1214 8a4a48@.22 dd9a8a@.42 ffeee6@.56 e0a593@.68 7f4346@.86"),
        loop("Polished Silver", "14161a 555c66@.2 b4bcc6@.38 ffffff@.5 8d96a1@.62 d5dbe0@.76 3b4048@.9"),
        picked("Bronze Age", "140c06 4a2c14 8f5a26 c99046 ecc98a 7f9d7f 2f5a50"),
        loop("Brushed Steel", "1b222a 4a5a68 93a7b5 e6eef2 a8b6bd 5b6a75"),
        loop("Heated Titanium", "2b2f3a c9a24a@.2 b8527a@.38 5a3fb0@.54 2f8fe0@.7 a8e6ee@.84"),
        picked("Molten Iron", "0a0606 3a0d08 961c08 ee5a10 ffb63a fff3c9 ffffff"),
        loop("Brass", "191306 5f4d14 b39a3a f4eaa6 c2a94a 6a5518"),
        loop("Oil on Steel", "15181f 3c5a8a 4fb5a8 d8d77a d8749a 6a4aa8"),
        loop("Gunmetal", "0b0d10 2a3138 5c6b75 a9b8bd 6a6f78 26262e"),
        loop("Bismuth", "2a2438 c65a8a f2b45a e8f08a 4fc8a8 4a7ad8 7a4ab0"),
        loop("Mercury", "0a0c12 7a8696@.24 f4f8fb@.36 46525f@.5 c4d0d8@.64 ffffff@.72 2d3640@.86"),
        picked("Rusted Hull", "13202a 2c4a58 6f8a8a c8b89a c76a34 8a341a 2e120c"),
    ]),
    ("pastel", "Pastel", "Soft, light and low in contrast", [
        loop("Cream Soda", "c98f6a e8bf96 fbe6c4 fffaf0 f4dcd2 dcae9c"),
        loop("Sea Glass", "6fa89c a4cfbe dcefe0 f6f8ec cfe0ea 96b8cc"),
        loop("Sorbet", "ff9fb2 ffc9a3 fff2b8 c9f0cf a6dcef d3bff0"),
        loop("Macaron", "e8b4c8 f7dcc4 f4efc8 c3dcb8 b4d2dc cbbfe0"),
        loop("Seafoam", "4f9fa0 93d4c4 d9f2dc fbf8e8 b7dde4 73b3c4"),
        loop("Peach Cream", "d98a78 f4b79a fde0c0 fff8ea f7d3cc e6a5a0"),
        loop("Lilac Haze", "7a6ab0 b0a0dc e0d4f4 fcf4fb efc8de b890c4"),
        loop("Mint Tea", "4a8a70 8cc8a0 cdeac0 fafbe4 e4d8a4 98a878"),
        loop("Watercolor", "5a86b8 a4cce0 f2f2e4 f4c8b0 d88a98 8a78ac"),
        loop("Opal", "b8d8e4 e4ecd8 fbe4d4 f0c4d4 cfc0e8 a8c4ec"),
        picked("Morning Linen", "8a7a6c b8a894 dccfba f4ecdc ffffff"),
        loop("Hydrangea", "5c74c0 98b0ec d8def8 f6e4f0 d8a4d0 9470b8"),
        loop("Almond Blossom", "6fa3b0 a9d1d2 eef4ea ffffff f8d4d6 d59aa6"),
        loop("Faded Postcard", "4f6f7c 9ab4a8 e8dcb4 f2b890 c87c74 7c5a70"),
        loop("Powder Blue", "5c7f9e 95b6cc cfe0e8 ffffff dfe6ea a2b8c8"),
    ]),
    ("neon", "Neon Lights", "Bright, saturated colours on dark", [
        loop("Synthwave", "0c0326 3d0f7a@.16 e0218a@.36 ff7a5c@.52 ffe05c@.64 2ad4e8@.82"),
        loop("Night Market", "0a0414 e8174b ffb000 0f0a2a 00c2a8 7a3cff"),
        loop("Laser Tag", "02040a 00ff85 e8ffe0 0a1440 2a6bff ff2ad4"),
        loop("Acid Rain", "0a0f02 4f8a00 c8ff1a faffd0 00d0b0 033a4a"),
        loop("Ultraviolet", "05000f 3a00a8 8a2aff f0c8ff ff3ab8 4a0050"),
        loop("Hot Wire", "080004 a0003a ff1f4f ffb08a fff6e0 ff7a00 5a1400"),
        loop("Glow Stick", "020a08 009a5a 3affa0 f0fff0 e0ff3a 4a7a00"),
        loop("Magenta Voltage", "08000a 7a0070 ff20c8 ffd8f8 40b0ff 0a2a8a"),
        loop("Plasma Tube", "04021a 2a18c0 7a5cff ffd0f0 ff6a9a a01050"),
        loop("Toxic Bloom", "080a08 2a6a10 9aff20 ffffb0 ff40a0 500a50"),
        loop("Miami Nights", "0a1030 0a7ac0 30f0e0 fff0e0 ff70b0 8020a0"),
        loop("Electric Reef", "00101c 0060a0 00e0d0 e0ffa0 ff8040 b01060"),
        picked("Neon Spectrum", "ff1060 ff8010 f0ff20 20ff80 10c0ff 5030ff d020ff"),
        loop("Radioactive", "050a00 306000 a0f000 ffffa0 60d000 103000"),
        loop("Fiber Optic", "000008 0030a0 00a0ff e8ffff 60ffc0 007050"),
    ]),
    ("duotone", "Duotone", "Two colours and the way between them", [
        loop("Midnight Gold", "04061f 1b5fb8@.16 f2fbff@.42 ffb020@.64 2a0c02@.86"),
        loop("Porcelain", "0b1e45 2d62b5@.25 dce9f7@.5 fffdf6@.7 e0a94a@.86"),
        loop("Ink and Paper", "101014 6a6a70@.25 f6f2e8@.5 6a6a70@.75"),
        loop("Teal and Orange", "06303a 1a8a94@.2 9fd4cc@.38 ffe2b8@.5 ff8a2a@.68 7a2e10@.86"),
        loop("Navy and Rose", "0c1840 4a4a80@.22 f0b0bc@.5 fff0ee@.58 a05a7a@.8"),
        loop("Plum and Lime", "2a0a30 6a2a5a@.22 b8d840@.5 f0ffb8@.6 6a7a30@.78"),
        loop("Crimson and Ice", "2a0410 b01030@.24 ff8a90@.4 eefaff@.56 7ab8d8@.72 3a3a5a@.88"),
        loop("Pine and Cream", "0c2418 2f6a48@.25 f4ecd0@.55 8aa078@.78"),
        loop("Black and Turquoise", "020808 04665e@.24 2ae0d0@.46 dcfffa@.56 0a8a84@.74"),
        loop("Sepia Print", "20140c 7a5434@.27 f0dcb4@.55 a07a50@.77"),
        loop("Cyanotype", "061c3c 1c5a94@.27 eaf4f6@.55 5a98c0@.77"),
        loop("Burgundy and Sand", "2a0812 7a1c30@.25 ecd2a4@.53 fff4dc@.6 b0705a@.78"),
        loop("Indigo and Peach", "120c3a 4038a0@.24 ffc0a0@.52 fff0e0@.6 9a609a@.78"),
        loop("Coffee and Milk", "1c100a 5c3a26@.24 b88a64@.42 fff8ec@.58 8a6448@.8"),
        loop("Violet and Gold", "1a0a34 5a2a94@.24 f0b840@.52 fff4c4@.6 8a4a60@.8"),
        loop("Red and Jade", "300808 c02a1c@.22 f8e4c0@.48 3aa080@.7 0a3a34@.88"),
    ]),
    ("dark", "Dark", "Deep shadows with a glow in them", [
        loop("Ember Night", "04040c 2b1038@.25 b32b3a@.48 ff9b3d@.66 fff0c2@.8 3a2030@.92"),
        loop("Deep Space", "02020a 0e1440@.3 3a3a9a@.52 b08ae0@.68 ffe8f0@.76 1a1038@.9"),
        loop("Abyss", "00060c 02283a@.32 067a80@.56 a0f0d0@.72 04343c@.86"),
        loop("Raven", "060709 1a2030@.3 3c4a68@.52 a0b4c8@.7 241c30@.86"),
        loop("Black Cherry", "0a0206 3a0618@.3 9a1438@.54 ff9088@.7 2a0a1c@.86"),
        loop("Midnight Garden", "020a08 0a2c24@.28 2a7048@.48 d0e080@.64 8a3a70@.78 1a0a28@.9"),
        loop("Smoldering", "050302 28100a@.3 7a2808@.52 f08018@.68 ffe090@.76 2a1410@.9"),
        loop("Nightshade", "06020c 240a3c@.3 5c2080@.52 d080e0@.68 a0e080@.78 14141c@.9"),
        loop("Volcanic Glass", "050508 1c1c28@.3 4a4858@.5 d8d0c8@.66 584038@.8"),
        loop("Dark Amethyst", "07030f 281050@.3 6838b0@.54 e0c0ff@.7 301848@.86"),
        loop("Bog Light", "050804 1c2810@.3 566820@.52 e0e870@.68 285038@.84"),
        loop("Blood Moon", "060204 300808@.28 901810@.5 f06830@.66 f8d8b0@.74 281420@.9"),
        loop("Petrol", "02060a 0a2838@.28 185868@.48 58a898@.62 e0c878@.74 382848@.88"),
        loop("Coal Seam", "040404 181614@.3 3c3630@.5 c08848@.68 fff0d0@.76 201814@.9"),
        loop("Lighthouse", "03060e 0c1c38@.3 1c4878@.5 fff4c8@.68 e0a040@.76 141828@.9"),
    ]),
]


def compact(v):
    s = f"{v:.4f}".rstrip("0")
    return s + "0" if s.endswith(".") else s


def pack_text(name, description, palettes):
    lines = ["{", f'  "pack_name": {json.dumps(name)},', f'  "description": {json.dumps(description)},',
             '  "enabled_by_default": true,', f'  "source": {json.dumps(SOURCE)},', '  "palettes": [']
    rows = []
    for pname, stops in palettes:
        s = ",\n".join('        { "position": %s, "color": [%s] }' % (compact(p), ", ".join(compact(round(c * 255) / 255) for c in rgb))
                       for p, rgb in stops)
        rows.append('    {\n      "name": %s,\n      "stops": [\n%s\n      ]\n    }' % (json.dumps(pname), s))
    lines.append(",\n".join(rows))
    lines += ["  ]", "}", ""]
    return "\n".join(lines)


def others():
    """The names of every palette in a pack this script does not write."""
    mine = {f"{stem}.json" for stem, *_ in PACK_LIST}
    names = {}
    for f in sorted(PACKS.glob("*.json")):
        if f.name not in mine:
            for p in json.loads(f.read_text(encoding="utf-8"))["palettes"]:
                names.setdefault(p["name"].lower(), f.name)
    return names


def check_names():
    key = lambda n: re.sub(r"[^a-z0-9]", "", n.lower())
    taken = {key(n): f for n, f in others().items()}
    clashes = []
    for stem, _, _, palettes in PACK_LIST:
        for name, _ in palettes:
            k = key(name)
            if k in taken:
                clashes.append(f"{stem}: the name '{name}' is taken ({taken[k]})")
            taken[k] = stem
    if clashes:
        sys.exit("\n".join(clashes))


# ---------------------------------------------------------- contact sheets

def sheets(out, packs):
    import numpy as np
    from PIL import Image, ImageDraw

    def table(stops, n=1024):
        x = np.linspace(0, 1, n)
        pos = np.array([p for p, _ in stops])
        return np.stack([np.interp(x, pos, [c[k] for _, c in stops]) for k in range(3)], 1)

    # An escape-time picture (smooth iteration count, a seahorse valley)
    # and a flame's (a chaos game's density and colour coordinate).
    w, h = 260, 170
    y, x = np.mgrid[0:h, 0:w]
    c = (-0.7453 + (x - w / 2) * 0.012 / w) + 1j * (0.1127 + (y - h / 2) * 0.012 / w)
    z, nu = np.zeros_like(c), np.full(c.shape, np.nan)
    for i in range(700):
        live = np.isnan(nu)
        z[live] = z[live] ** 2 + c[live]
        out_now = live & (np.abs(z) > 64)
        nu[out_now] = i + 1 - np.log2(np.log(np.abs(z[out_now])))
    rng = np.random.default_rng(4)
    n = 60000
    p, col = rng.uniform(-1, 1, n) + 1j * rng.uniform(-1, 1, n), rng.uniform(0, 1, n)
    dens, acc = np.zeros(w * h), np.zeros(w * h)
    maps = [(0.62 * np.exp(0.9j), 0.35, 0.0), (0.55 * np.exp(-0.5j), -0.7 + 0.2j, 0.5), (0.5, 0.2 - 0.8j, 1.0)]
    for i in range(140):
        k = rng.integers(0, 3, n)
        q = np.choose(k, [m[0] for m in maps]) * p + np.choose(k, [m[1] for m in maps])
        r2 = np.abs(q) ** 2
        p = np.where(k == 1, q * np.exp(1j * r2 * 1.4), np.where(k == 2, np.sin(q.real) + 1j * np.sin(q.imag), q / (0.35 + r2)))
        col = (col + np.choose(k, [m[2] for m in maps])) / 2
        if i > 15:
            px, py = ((p.real / 4.4 + 0.5) * w).astype(int), ((p.imag / 2.9 + 0.5) * h).astype(int)
            ok = (px >= 0) & (px < w) & (py >= 0) & (py < h)
            np.add.at(dens, py[ok] * w + px[ok], 1)
            np.add.at(acc, py[ok] * w + px[ok], col[ok])
    fcol = (acc / np.maximum(dens, 1)).reshape(h, w)
    lum = (np.log1p(dens) / np.log1p(dens.max())).reshape(h, w) ** 0.7

    out.mkdir(parents=True, exist_ok=True)
    cw, ch, cols = 2 * w + 8, 24 + h + 30, 3
    for stem, title, _, palettes in packs:
        rows = -(-len(palettes) // cols)
        im = Image.new("RGB", (cols * (cw + 12) + 12, rows * (ch + 10) + 10), (32, 32, 34))
        d = ImageDraw.Draw(im)
        for i, (name, stops) in enumerate(palettes):
            X, Y = 12 + (i % cols) * (cw + 12), 8 + (i // cols) * (ch + 10)
            t = table(stops)
            d.text((X, Y), name, fill=(235, 235, 235))
            strip = t[(np.linspace(0, 2, cw, endpoint=False) % 1 * 1023).astype(int)]
            im.paste(Image.fromarray((np.repeat(strip[None], 26, 0) * 255).astype("uint8")), (X, Y + 16))
            esc = np.where(np.isnan(nu)[..., None], 0, t[((np.nan_to_num(nu) / 60) % 1 * 1023).astype(int)])
            im.paste(Image.fromarray((esc * 255).astype("uint8")), (X, Y + 46))
            fl = t[(np.clip(fcol, 0, 1) * 1023).astype(int)] * lum[..., None] * 1.5
            im.paste(Image.fromarray((np.clip(fl, 0, 1) * 255).astype("uint8")), (X + w + 8, Y + 46))
        im.save(out / f"{stem}.png")


def main():
    a = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    a.add_argument("--check", action="store_true")
    a.add_argument("--sheet", type=Path, metavar="DIR")
    args = a.parse_args()
    check_names()
    if args.sheet:
        sheets(args.sheet, PACK_LIST)
        return
    stale = []
    for stem, name, description, palettes in PACK_LIST:
        f, text = PACKS / f"{stem}.json", pack_text(name, description, palettes)
        if args.check:
            if not f.exists() or f.read_text(encoding="utf-8") != text:
                stale.append(f.name)
        else:
            f.write_text(text, encoding="utf-8", newline="\n")
    if stale:
        sys.exit(f"stale: {', '.join(stale)} -- run scripts/make_palettes.py")
    print(f"{sum(len(p[3]) for p in PACK_LIST)} palettes in {len(PACK_LIST)} packs")


if __name__ == "__main__":
    main()
