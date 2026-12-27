"""Shrinks the large stills to 1920x1080: node stills.mjs large, then python suites/2d/shrink.py"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

Image.MAX_IMAGE_PIXELS = None
previews = Path(__file__).resolve().parents[1] / "previews"
(previews / "2d-exact").mkdir(exist_ok=True)


def shrink(path):
    # Averaging has to happen on premultiplied colour, or see-through edges go dark.
    small = Image.open(path).convert("RGBA").convert("RGBa").reduce(4).convert("RGBA")
    small.save(previews / "2d-exact" / path.name)


with ThreadPoolExecutor(4) as pool:
    print(len(list(pool.map(shrink, sorted((previews / "2d-large").glob("*.png"))))), "stills shrunk")
