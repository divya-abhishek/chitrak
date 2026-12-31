"""Like make_reference.py, for models of many parts: InterpolationTest, MorphStressTest and RecursiveSkeletons.

blender --background --factory-startup --python suites/models/make_reference_2.py

In two cases the file is followed where Blender's importer does not follow it:
- Blender starts an animation at its first key, also when that key comes later than 0 s.
- Blender leaves out the handles of a smooth turn (CUBICSPLINE), so the turn is worked out here.

Writes reference_2.json: for every clip and moment about 200 places, spread over all parts in no given order.
"""
import json
import struct
from pathlib import Path

import bpy
from mathutils import Quaternion

HERE = Path(__file__).parent
FPS = 60
FILES = ["InterpolationTest", "MorphStressTest", "RecursiveSkeletons"]
PARTS = (0.0, 0.17, 0.39, 0.68, 0.93)


def numbers(gltf, data, index):
    a = gltf["accessors"][index]
    view = gltf["bufferViews"][a["bufferView"]]
    assert a["componentType"] == 5126 and "byteStride" not in view
    size = {"SCALAR": 1, "VEC4": 4}[a["type"]]
    start = 28 + struct.unpack("<I", data[12:16])[0] + view.get("byteOffset", 0) + a.get("byteOffset", 0)
    flat = struct.unpack_from(f"<{a['count'] * size}f", data, start)
    return [flat[i : i + size] for i in range(0, len(flat), size)]


def smooth_turns(gltf, data, clip):
    """The objects with a smooth turn, their key times and their values with handles."""
    out = []
    a = next(a for a in gltf["animations"] if a["name"] == clip)
    for c in a["channels"]:
        s = a["samplers"][c["sampler"]]
        if c["target"]["path"] == "rotation" and s.get("interpolation") == "CUBICSPLINE":
            name = gltf["nodes"][c["target"]["node"]]["name"]
            times = [t[0] for t in numbers(gltf, data, s["input"])]
            out.append((bpy.data.objects[name], times, numbers(gltf, data, s["output"])))
    return out


def smooth(times, values, t):
    """The formula of the glTF standard, appendix C."""
    k = max([i for i in range(len(times) - 1) if times[i] <= t], default=0)
    long = times[k + 1] - times[k]
    u = min(max((t - times[k]) / long, 0), 1)
    a, leave, arrive, b = values[3 * k + 1], values[3 * k + 2], values[3 * k + 3], values[3 * k + 4]
    return [
        (2 * u**3 - 3 * u**2 + 1) * a[i] + long * (u**3 - 2 * u**2 + u) * leave[i]
        + (3 * u**2 - 2 * u**3) * b[i] + long * (u**3 - u**2) * arrive[i]
        for i in range(4)
    ]


out = {"blender": bpy.app.version_string, "clips": []}
for file in FILES:
    path = HERE.parent / "assets" / "models" / f"{file}.glb"
    data = path.read_bytes()
    gltf = json.loads(data[20 : 20 + struct.unpack("<I", data[12:16])[0]])
    names = [a["name"] for a in gltf["animations"]]
    for clip in names:
        # A new start for every clip: Blender keeps what the last one moved.
        bpy.ops.wm.read_factory_settings(use_empty=True)
        scene = bpy.context.scene
        scene.render.fps = FPS
        bpy.ops.import_scene.gltf(filepath=str(path))
        meshes = [o for o in bpy.data.objects if o.type == "MESH" and not o.name.startswith("Icosphere")]
        owners = list(bpy.data.objects) + [o.data.shape_keys for o in meshes if o.data.shape_keys]
        owners = [o.animation_data for o in owners if o.animation_data]
        end, first = 0, 0
        turns = smooth_turns(gltf, data, clip)
        for owner in owners:
            owner.action = None
            for track in owner.nla_tracks:
                track.mute = track.name != clip
                if not track.mute:
                    end = max(end, *(s.frame_end for s in track.strips))
                    first = min(s.action_frame_start for s in track.strips) / FPS
        assert end, f"{file} has no animation called {clip}"
        poses = []
        for part in PARTS:
            frame = 1 + round((end - 1) * part, 2)
            scene.frame_set(int(frame), subframe=frame % 1)
            seconds = (frame - 1) / FPS + first
            for o, times, values in turns:
                o.animation_data_clear()
                x, y, z, w = smooth(times, values, seconds)
                o.rotation_mode = "QUATERNION"
                o.rotation_quaternion = Quaternion((w, x, -z, y)).normalized()
            graph = bpy.context.evaluated_depsgraph_get()
            points = []
            for o in meshes:
                shown = o.evaluated_get(graph)
                points += [shown.matrix_world @ v.co for v in shown.data.vertices]
            # Few models are small enough to keep every place.
            step = 1 if len(points) < 300 else len(points) // 200 + 1
            poses.append({
                "seconds": seconds,
                "points": [[round(n, 5) for n in (p.x, p.z, -p.y)] for p in points[::step]],
            })
        out["clips"].append({"file": file, "clip": clip, "vertices": len(points), "poses": poses})
        print("REFERENCE", file, clip, len(points), "vertices, from", first, "lasts", (end - 1) / FPS)
(HERE / "reference_2.json").write_text(json.dumps(out, separators=(",", ":")) + "\n", encoding="utf-8")
