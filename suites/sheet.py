"""Puts pictures on one labelled sheet: python sheet.py OUT.jpg COLUMNS WIDTH FILES..."""
import pathlib
import sys

from PIL import Image, ImageDraw

out, columns, width = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
files = [pathlib.Path(f) for f in sys.argv[4:]]
cells = []
for f in files:
    p = Image.open(f).convert("RGBA")
    p = p.resize((width, round(width * p.height / p.width)), Image.LANCZOS)
    back = Image.new("RGBA", p.size, "#7a7f85")
    cells.append(Image.alpha_composite(back, p).convert("RGB"))
high = max(c.height for c in cells) + 22
sheet = Image.new("RGB", (columns * (width + 8), -(-len(cells) // columns) * high), "#ffffff")
draw = ImageDraw.Draw(sheet)
for n, (f, c) in enumerate(zip(files, cells)):
    x, y = n % columns * (width + 8), n // columns * high
    draw.text((x + 4, y + 4), f.stem, fill="#000000")
    sheet.paste(c, (x, y + 20))
sheet.save(out, quality=88)
