"""Asks Blender where the vertices of animated models are, for crates/chitrak-model/tests.

blender --background --factory-startup --python suites/models/make_reference.py

Writes reference.json next to this file. Places are in metres, as in glTF: x right, y up, z towards you.
Every STEP-th vertex is kept, in the order of the file.
"""
import json
from pathlib import Path

import bpy

HERE = Path(__file__).parent
FPS = 60
CLIPS = [
    ("Fox", "Survey", 8),
    ("Fox", "Walk", 8),
    ("Fox", "Run", 8),
    ("AnimatedMorphCube", "Square", 1),
]
PARTS = (0.0, 0.17, 0.39, 0.68, 0.93)

out = {"blender": bpy.app.version_string, "clips": []}
for file, clip, step in CLIPS:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.fps = FPS
    bpy.ops.import_scene.gltf(filepath=str(HERE.parent / "assets" / "models" / f"{file}.glb"))
    end = 0
    owners = list(bpy.data.objects) + [
        o.data.shape_keys for o in bpy.data.objects if o.type == "MESH" and o.data.shape_keys
    ]
    for owner in owners:
        data = owner.animation_data
        if not data:
            continue
        data.action = None
        for track in data.nla_tracks:
            track.mute = not track.name.startswith(clip)
            if not track.mute:
                end = max(end, *(s.frame_end for s in track.strips))
    assert end, f"{file} has no animation called {clip}"
    # The bone shapes that the importer adds are meshes too, but no part of the model.
    mesh = next(o for o in bpy.data.objects if o.type == "MESH" and not o.name.startswith("Icosphere"))
    poses = []
    for part in PARTS:
        # The importer starts every animation at frame 1.
        frame = 1 + round((end - 1) * part, 2)
        scene.frame_set(int(frame), subframe=frame % 1)
        shown = mesh.evaluated_get(bpy.context.evaluated_depsgraph_get())
        points = [shown.matrix_world @ v.co for v in shown.data.vertices]
        poses.append({
            "seconds": (frame - 1) / FPS,
            "points": [[round(n, 6) for n in (p.x, p.z, -p.y)] for p in points[::step]],
        })
    out["clips"].append({"file": file, "clip": clip, "vertices": len(points), "step": step, "poses": poses})
    print("REFERENCE", file, clip, mesh.name, len(points), "vertices, lasts", (end - 1) / FPS)
(HERE / "reference.json").write_text(json.dumps(out, separators=(",", ":")) + "\n", encoding="utf-8")
