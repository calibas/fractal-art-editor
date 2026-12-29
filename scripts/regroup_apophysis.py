#!/usr/bin/env python3
"""One-shot (2026-12-29): the four Apophysis palette packs, grouped by the
colour that leads in them instead of by where the list was cut.

    python scripts/regroup_apophysis.py

Reads apophysis1.json ... apophysis4.json, writes one pack a colour and
removes the four. Every palette keeps its colours and its name, but for a
name used again (`gogh`, four times): the second is `gogh-2`, as the online
library already has it, since the app's lists hold one palette a name. A
palette's colour is the mean of its 256 entries in
OKLab, each weighted by how colourful it is; one with little colour
anywhere is a gray, one whose colours pull apart is of many colours.
Within a pack the palettes with a name come before those with a number.
"""
import json
import math
import re
from pathlib import Path

PACKS = Path(__file__).resolve().parent.parent / "assets" / "palettes" / "packs"

GROUPS = {
    "reds": "Reds",
    "oranges": "Oranges and Browns",
    "golds": "Yellows and Golds",
    "greens": "Greens",
    "blues": "Blues",
    "purples": "Purples and Pinks",
    "grays": "Grays",
    "mixed": "Many Colors",
}
# Hue angles (OKLab, degrees) each group ends at.
HUES = [(40, "reds"), (75, "oranges"), (115, "golds"), (165, "greens"), (285, "blues"), (345, "purples"), (360, "reds")]


def oklab_ab(h):
    r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    r, g, b = (v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in (r, g, b))
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s


def group(palette):
    ab = [oklab_ab(h.strip()) for h in palette["indexed_colors"].split(",")]
    chroma = sum(math.hypot(a, b) for a, b in ab)
    a, b = sum(a for a, _ in ab), sum(b for _, b in ab)
    if chroma / len(ab) < 0.03:
        return "grays"
    if math.hypot(a, b) / chroma < 0.6:
        return "mixed"
    hue = math.degrees(math.atan2(b, a)) % 360
    return next(name for end, name in HUES if hue < end)


def named(palette):
    return bool(re.search(r"[A-Za-z]{3}", palette["name"].replace("Apophysis-", "")))


def main():
    old = [PACKS / f"apophysis{i}.json" for i in range(1, 5)]
    palettes = [p for f in old for p in json.loads(f.read_text(encoding="utf-8"))["palettes"]]
    used = {}
    for p in palettes:
        n = used[p["name"].lower()] = used.get(p["name"].lower(), 0) + 1
        if n > 1:
            p["name"] += f"-{n}"
    packs = {g: [] for g in GROUPS}
    for p in palettes:
        packs[group(p)].append(p)
    for i, (g, label) in enumerate(GROUPS.items(), 1):
        packs[g].sort(key=lambda p: not named(p))
        pack = {
            "pack_name": f"Apophysis: {label}",
            "description": f"Palettes that came with Apophysis: {label.lower()}",
            "enabled_by_default": False,
            "palettes": packs[g],
        }
        text = json.dumps(pack, indent=2, ensure_ascii=False) + "\n"
        (PACKS / f"apophysis-{i}-{g}.json").write_text(text, encoding="utf-8", newline="\n")
        print(f"{len(packs[g]):4} {pack['pack_name']}")
    for f in old:
        f.unlink()
    assert sum(map(len, packs.values())) == len(palettes)


if __name__ == "__main__":
    main()
