"""Draws the 20 Khronos sample models in Blender, to compare chitrak with.

blender -b --factory-startup -P suites/models/look.py -- OUT

Also writes OUT/NAME.scene, the same picture for chitrak.
"""
import json
import pathlib
import sys

import bpy

HERE = pathlib.Path(__file__).resolve().parent
OUT = pathlib.Path(sys.argv[-1]).resolve()
MODELS = HERE.parent / "assets" / "models"
TEXT = (HERE.parent / "3d" / "blender_scene.py").read_text(encoding="utf-8")
READ = '(HERE / "scenes.json").read_text(encoding="utf-8")'
assert READ in TEXT
SCENE = """size 640x360  fps 30  length 8s
background #808080

world
  camera at 0.9,1.1,4.6 look 0,0.45,0 lens 70
  sky "{light}" power 1
  light sun azimuth 40 elevation 40 power 2 size 3
  model "{model}" scale {scale} at {at}
"""
OUT.mkdir(parents=True, exist_ok=True)
for path in sorted(MODELS.glob("*.glb")):
    if path.stem == "hall":
        continue
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = 30
    bpy.ops.import_scene.gltf(filepath=str(path))
    bpy.context.scene.frame_set(1)
    graph = bpy.context.evaluated_depsgraph_get()
    points = []
    for o in bpy.data.objects:
        if o.type == "MESH" and not o.name.startswith("Icosphere"):
            shown = o.evaluated_get(graph)
            points += [shown.matrix_world @ v.co for v in shown.data.vertices]
    low, high = ([f(p[i] for p in points) for i in range(3)] for f in (min, max))
    scale = round(1.4 / max(h - l for l, h in zip(low, high)), 6)
    middle = [(l + h) / 2 for l, h in zip(low, high)]
    # Blender's z is up; glTF's y is up.
    at = [round(v, 6) for v in (-middle[0] * scale, -low[2] * scale, middle[1] * scale)]
    spec = {
        "shared": {"camera_sensor_mm": 36, "tone_map": "AgX", "shutter": 0.5},
        "curves": {"linear": None},
        "scenes": [{
            "name": path.stem,
            "models": [{"file": path.stem, "scale": scale, "at": at}],
            "environment": {"file": "studio_small_08_1k", "strength": 1, "visible": False, "background": "#808080"},
            "lights": [{"type": "sun", "azimuth": 40, "elevation": 40, "angle": 3, "strength": 2}],
            "camera": {"at": [0.9, 1.1, 4.6], "look": [0, 0.45, 0], "lens": 70, "fstop": 0, "focus": 4},
        }],
    }
    (OUT / f"{path.stem}.scene").write_text(SCENE.format(
        light="../../../../suites/assets/light/studio_small_08_1k.hdr",
        model=f"../../../../suites/assets/models/{path.name}",
        scale=scale, at=",".join(map(str, at)),
    ), encoding="utf-8")
    sys.argv = ["", "--", path.stem, str(OUT), "--engine", "CYCLES", "--samples", "256", "--size", "640x360", "--frames", "1"]
    exec(compile(TEXT.replace(READ, "SPEC"), "blender_scene.py", "exec"), {
        "__name__": "look", "__file__": str(HERE.parent / "3d" / "blender_scene.py"), "SPEC": json.dumps(spec),
    })
