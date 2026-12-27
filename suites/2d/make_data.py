"""Makes the fixed data for the 2D suite: moving items, 24 photos and the logo.

Everything is our own work. The same seed always gives the same files, so every
renderer receives identical input. Run: python suites/2d/make_data.py
"""
import json
import pathlib

import cv2
import numpy as np

HERE = pathlib.Path(__file__).parent
IMAGES = HERE.parent / "assets" / "images"
COLOURS = ["#FF5A00", "#1FB5A8", "#F2C14E", "#F4EFE6", "#5B7DB1", "#D64570"]
WORDS = (
    "bean roast grind pour bloom steam crema press filter kettle morning slow fresh "
    "aroma origin harvest altitude washed honey natural cup barista ratio extract"
).split()


def r(value):
    return round(float(value), 2)


def items():
    rng = np.random.default_rng(20261227)
    shapes = [
        {
            "kind": ["circle", "box", "triangle"][i % 3],
            "size": r(rng.uniform(24, 110)),
            "from": [r(rng.uniform(0, 1920)), r(rng.uniform(0, 1080))],
            "to": [r(rng.uniform(0, 1920)), r(rng.uniform(0, 1080))],
            "turn": r(rng.uniform(-360, 360)),
            "opacity": r(rng.uniform(0.45, 1)),
            "fill": COLOURS[int(rng.integers(6))],
        }
        for i in range(200)
    ]
    words = [
        {
            "text": WORDS[i % len(WORDS)],
            "size": int(rng.integers(18, 43)),
            "weight": [400, 700][int(rng.integers(2))],
            "from": [r(rng.uniform(0, 1920)), r(rng.uniform(0, 1080))],
            "move": [r(rng.uniform(-300, 300)), r(rng.uniform(-160, 160))],
            "fill": COLOURS[int(rng.integers(6))],
        }
        for i in range(500)
    ]
    return {"shapes": shapes, "words": words}


def photo(n):
    """A photo-like picture: layered hills under a sky, with film grain."""
    rng = np.random.default_rng(1000 + n)
    h, w = 540, 960
    y = np.linspace(0, 1, h)[:, None, None]
    hue = rng.uniform(0, 1, 3)
    top, low = 0.25 + 0.6 * hue, 0.55 + 0.4 * rng.uniform(0, 1, 3)
    img = np.broadcast_to(top * (1 - y) + low * y, (h, w, 3)).copy()
    cx, cy = rng.uniform(0.2, 0.8) * w, rng.uniform(0.15, 0.4) * h
    yy, xx = np.mgrid[0:h, 0:w]
    glow = np.exp(-((xx - cx) ** 2 + (yy - cy) ** 2) / 9000.0)[..., None]
    img = img * (1 - glow) + np.array([0.8, 0.95, 1.0]) * glow
    x = np.arange(w)
    for layer in range(5):
        ridge = h * (0.42 + 0.12 * layer)
        for octave in range(1, 7):
            ridge = ridge + rng.uniform(10, 46) / octave * np.sin(
                x * octave * rng.uniform(0.003, 0.011) + rng.uniform(0, 6.3)
            )
        shade = (low * (0.75 - 0.14 * layer)) * rng.uniform(0.8, 1.05, 3)
        texture = cv2.GaussianBlur(rng.normal(0, 1, (h, w)), (0, 0), 1.6)[..., None] * 0.09
        mask = (yy > ridge)[..., None]
        img = np.where(mask, shade * (1 + texture), img)
    img += rng.normal(0, 0.012, img.shape)
    data = (np.clip(img, 0, 1) * 255).round().astype(np.uint8)
    cv2.imwrite(str(IMAGES / f"photo-{n:02}.jpg"), data, [cv2.IMWRITE_JPEG_QUALITY, 92])


LOGO = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 400">
 <defs>
  <linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FF8A3D"/><stop offset="1" stop-color="#FF5A00"/></linearGradient>
  <radialGradient id="b" cx=".35" cy=".3" r=".9"><stop offset="0" stop-color="#26323C"/><stop offset="1" stop-color="#141B21"/></radialGradient>
  <clipPath id="c"><path d="M128 170h144v122a28 28 0 0 1-28 28h-88a28 28 0 0 1-28-28z"/></clipPath>
 </defs>
 <circle cx="200" cy="200" r="190" fill="url(#b)" stroke="#FF5A00" stroke-width="10"/>
 <g clip-path="url(#c)"><path d="M128 170h144v150H128z" fill="#F4EFE6"/><path d="M128 232q36-22 72 0t72 0v100H128z" fill="url(#a)"/></g>
 <path d="M128 170h144v122a28 28 0 0 1-28 28h-88a28 28 0 0 1-28-28z" fill="none" stroke="#F4EFE6" stroke-width="10" stroke-linejoin="round"/>
 <path d="M272 192h26a26 26 0 0 1 26 26v28a26 26 0 0 1-26 26h-26" fill="none" stroke="#F4EFE6" stroke-width="12" stroke-linecap="round"/>
 <path d="M200 170V104M164 100h72" stroke="#F4EFE6" stroke-width="14" stroke-linecap="round"/>
 <g fill="none" stroke="#1FB5A8" stroke-width="8" stroke-linecap="round" stroke-dasharray="14 12"><path d="M92 300q-32-100 20-180"/><path d="M308 300q32-100-20-180" opacity=".6"/></g>
</svg>
"""

if __name__ == "__main__":
    IMAGES.mkdir(parents=True, exist_ok=True)
    text = json.dumps(items(), separators=(",", ":")).replace('{"', '\n{"')
    (HERE / "data.json").write_text(text + "\n", encoding="utf-8", newline="\n")
    (IMAGES / "logo.svg").write_text(LOGO, encoding="utf-8", newline="\n")
    for n in range(24):
        photo(n)
    print("data.json, logo.svg and 24 photos written")
