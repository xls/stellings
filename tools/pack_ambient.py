"""Slices the generated ambient critter sheets and packs assets/ambient/ambient.png + ambient.json.

usage: python tools/pack_ambient.py SHEET_DIR
SHEET_DIR holds worm.png, bird.png, snail.png, beetle.png and extras.png (1536x1024, transparent).
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

PX_PER_UNIT = 16.0
ALPHA_CUT = 110
# name, sheet, slice indices or None for all, target cell height in pixels, anchor ("bottom" or "center")
CRITTERS = [
    ("worm", "worm", None, 88, "bottom"),
    ("bird", "bird", None, 64, "bottom"),
    ("snail", "snail", None, 52, "bottom"),
    ("beetle", "beetle", None, 52, "bottom"),
    ("firefly", "extras", [0, 1], 40, "center"),
    ("heart", "extras", [2], 30, "center"),
    ("star", "extras", [3], 30, "center"),
]


def slices(rgba):
    a = rgba[..., 3] > ALPHA_CUT
    cols = a.any(axis=0)
    runs, x, w = [], 0, len(cols)
    while x < w:
        if cols[x]:
            s = x
            while x < w and cols[x]:
                x += 1
            runs.append([s, x])
        x += 1
    merged = []
    for r in runs:
        if merged and r[0] - merged[-1][1] < 40:
            merged[-1][1] = r[1]
        else:
            merged.append(r)
    out = []
    for x0, x1 in merged:
        if x1 - x0 < 12:
            continue
        rows = a[:, x0:x1].any(axis=1)
        ys = np.nonzero(rows)[0]
        out.append((x0, int(ys[0]), x1, int(ys[-1]) + 1))
    return out


def main():
    src = Path(sys.argv[1])
    root = Path(__file__).resolve().parent.parent / "assets" / "ambient"
    sheets = {}
    cells = []  # (anim, [images], anchor)
    for name, sheet, pick, cell_h, anchor in CRITTERS:
        if sheet not in sheets:
            im = np.array(Image.open(src / f"{sheet}.png").convert("RGBA"))
            im[..., 3] = np.where(im[..., 3] > ALPHA_CUT, im[..., 3], 0)
            sheets[sheet] = (im, slices(im))
        im, boxes = sheets[sheet]
        chosen = [boxes[i] for i in pick] if pick else boxes
        bw = max(b[2] - b[0] for b in chosen)
        bh = max(b[3] - b[1] for b in chosen)
        k = cell_h / bh
        cw = int(round(bw * k)) + 2 + (40 if name == "worm" else 0)
        frames = []
        for x0, y0, x1, y1 in chosen:
            crop = Image.fromarray(im[y0:y1, x0:x1])
            fw, fh = max(1, round((x1 - x0) * k)), max(1, round((y1 - y0) * k))
            crop = crop.resize((fw, fh), Image.LANCZOS)
            cell = Image.new("RGBA", (cw, cell_h + 2), (0, 0, 0, 0))
            if anchor == "bottom":
                # centre the base (the bottom rows) on the anchor, so poses with extras do not jump
                base = np.array(crop)[-max(2, fh // 10):, :, 3].any(axis=0).nonzero()[0]
                bx = (base[0] + base[-1]) / 2 if name == "worm" and len(base) else fw / 2
                cell.alpha_composite(crop, (int(round(cw / 2 - bx)), cell_h + 1 - fh))
            else:
                cell.alpha_composite(crop, ((cw - fw) // 2, (cell_h + 2 - fh) // 2))
            frames.append(cell)
        cells.append((name, frames, anchor))
    # soft round glow for fireflies and star motes, tinted in the game
    g = 32
    yy, xx = np.mgrid[0:g, 0:g]
    r = np.hypot(xx - (g - 1) / 2, yy - (g - 1) / 2) / (g / 2)
    glow = np.zeros((g, g, 4), np.uint8)
    glow[..., :3] = 255
    glow[..., 3] = (np.clip(1 - r, 0, 1) ** 2 * 255).astype(np.uint8)
    cells.append(("glow", [Image.fromarray(glow)], "center"))
    # shelf pack
    page_w, pad = 512, 2
    x = y = shelf = 0
    places = []
    for name, frames, anchor in cells:
        for i, f in enumerate(frames):
            if x + f.width + pad > page_w:
                x, y, shelf = 0, y + shelf + pad, 0
            places.append((name, i, f, anchor, x + pad, y + pad))
            x += f.width + pad
            shelf = max(shelf, f.height)
    page_h = 1
    while page_h < y + shelf + 2 * pad:
        page_h *= 2
    page = Image.new("RGBA", (page_w, page_h), (0, 0, 0, 0))
    meta_frames, anims, playback = {}, {}, {}
    for name, i, f, anchor, px, py in places:
        page.alpha_composite(f, (px, py))
        key = f"{name}/{i:02}.png"
        ax, ay = f.width / 2, (f.height - 1 if anchor == "bottom" else f.height / 2)
        meta_frames[key] = {
            "frame": {"x": px, "y": py, "w": f.width, "h": f.height},
            "rotated": False,
            "trimmed": False,
            "spriteSourceSize": {"x": 0, "y": 0, "w": f.width, "h": f.height},
            "sourceSize": {"w": f.width, "h": f.height},
            "anchor": {"x": ax, "y": ay},
        }
        anims.setdefault(name, []).append(key)
        playback[name] = {"fps": 0, "loop": False, "world_size": {"w": f.width / PX_PER_UNIT, "h": f.height / PX_PER_UNIT}}
    page.save(root / "ambient.png", optimize=True)
    doc = {
        "frames": meta_frames,
        "animations": anims,
        "playback": playback,
        "meta": {
            "image": "ambient.png",
            "size": {"w": page_w, "h": page_h},
            "bodyHeight": 64,
            "unitsPerBody": 10,
            "tickRate": 30,
        },
    }
    (root / "ambient.json").write_text(json.dumps(doc, indent=1) + "\n", encoding="ascii", newline="\n")
    print("page", page_w, page_h, {n: len(f) for n, f, _ in cells})


main()
