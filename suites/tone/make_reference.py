"""Asks Blender what AgX makes of 512 colours, for crates/chitrak-world/tests.

blender --background --factory-startup --python suites/tone/make_reference.py

Writes reference.json next to this file: linear sRGB in, and sRGB from 0 to 1 out.
"""
import json
import random
import tempfile
from pathlib import Path

import bpy

HERE = Path(__file__).parent
N = 512
draw = random.Random(1)
colours = [[0.18 * 2 ** (i / 8 - 10)] * 3 for i in range(128)]
while len(colours) < N:
    light = 0.18 * 2 ** draw.uniform(-6, 5)
    colours.append([light * draw.random() ** 2 * 3 for _ in range(3)])

scene = bpy.context.scene
scene.view_settings.view_transform = "AgX"
scene.view_settings.look = "None"
scene.render.image_settings.file_format = "PNG"
scene.render.image_settings.color_mode = "RGB"
scene.render.image_settings.color_depth = "16"
picture = bpy.data.images.new("in", N, 1, float_buffer=True, is_data=False)
picture.colorspace_settings.name = "Linear Rec.709"
picture.pixels = [v for c in colours for v in (*c, 1.0)]
path = Path(tempfile.gettempdir()) / "chitrak-agx.png"
picture.save_render(str(path), scene=scene)
back = bpy.data.images.load(str(path))
back.colorspace_settings.name = "Non-Color"
p = list(back.pixels)
pairs = [[[round(v, 7) for v in c], [round(v, 5) for v in p[i * 4 : i * 4 + 3]]] for i, c in enumerate(colours)]
(HERE / "reference.json").write_text(json.dumps({"blender": bpy.app.version_string, "agx": pairs}, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n")
print("REFERENCE", len(pairs), pairs[64], pairs[80], pairs[127])
