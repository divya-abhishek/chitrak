"""Builds one scene of scenes.json in Blender and renders it.

blender -b --factory-startup -P suites/3d/blender_scene.py -- NAME OUT [options]
  --engine EEVEE|CYCLES  --samples 64  --size 1920x1080  --frames 1,120  (or: all)
  --video  all 240 frames to one H.264 file
"""
import argparse
import json
import math
import pathlib
import sys
import time

import bpy
from mathutils import Vector

HERE = pathlib.Path(__file__).resolve().parent
ASSETS = HERE.parent / "assets"
FPS, FRAMES = 30, 240


def bezier(x, c):
    """The y of a CSS cubic-bezier curve at x."""
    if c is None or x <= 0 or x >= 1:
        return min(max(x, 0), 1)
    point = lambda s, a, b: 3 * a * s * (1 - s) ** 2 + 3 * b * s * s * (1 - s) + s**3
    lo, hi = 0.0, 1.0
    for _ in range(40):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if point(mid, c[0], c[2]) < x else (lo, mid)
    return point(lo, c[1], c[3])


def animated(v):
    return isinstance(v, list) and isinstance(v[0], list)


def at_time(v, t, curve):
    if not animated(v):
        return v
    for (t0, a), (t1, b) in zip(v, v[1:]):
        if t <= t1:
            k = bezier((t - t0) / (t1 - t0), curve)
            mix = lambda p, q: p + (q - p) * k
            return [mix(p, q) for p, q in zip(a, b)] if isinstance(a, list) else mix(a, b)
    return v[-1][1]


def zup(p):
    """glTF axes (Y up) to Blender axes (Z up)."""
    return Vector((p[0], -p[2], p[1]))


def colour(text):
    c = [int(text[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    return [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c] + [1]


def aim(ob, at, look):
    ob.location = at
    ob.rotation_mode = "QUATERNION"
    ob.rotation_quaternion = (look - at).to_track_quat("-Z", "Y")


def every_frame(change, *targets):
    """Stores the exact value on each frame, so Blender's own easing is unused."""
    for f in range(FRAMES + 2):
        change(f / FPS)
        for ob, path in targets:
            ob.keyframe_insert(path, frame=f + 1)


def add_model(m, curves):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(ASSETS / "models" / f"{m['file']}.glb"))
    new = [o for o in bpy.data.objects if o not in before]
    root = bpy.data.objects.new(m["file"], None)
    bpy.context.collection.objects.link(root)
    for o in new:
        if o.type in {"CAMERA", "LIGHT"}:
            bpy.data.objects.remove(o)
        elif o.parent is None:
            o.parent = root
    root.scale = [m["scale"]] * 3
    root.location = zup(m["at"])
    turn = m.get("turn_y", 0)

    def spin(t):
        root.rotation_euler.z = math.radians(at_time(turn, t, curves[m.get("ease", "linear")]))

    spin(0)
    if animated(turn):
        every_frame(spin, (root, "rotation_euler"))
    if "animation" in m:
        for o in (o for o in new if o.name in bpy.data.objects and o.animation_data):
            o.animation_data.action = None
            for track in o.animation_data.nla_tracks:
                track.mute = not track.name.startswith(m["animation"])
                for strip in track.strips:
                    strip.frame_start = 1
                    strip.repeat = 40


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("name")
    ap.add_argument("out")
    ap.add_argument("--engine", default="EEVEE")
    ap.add_argument("--samples", type=int, default=64)
    ap.add_argument("--size", default="1920x1080")
    ap.add_argument("--frames", default="1,120")
    ap.add_argument("--video", action="store_true")
    a = ap.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    spec = json.loads((HERE / "scenes.json").read_text(encoding="utf-8"))
    shared, curves = spec["shared"], spec["curves"]
    s = next(s for s in spec["scenes"] if s["name"] == a.name)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.fps, sc.frame_start, sc.frame_end = FPS, 1, FRAMES
    for m in s["models"]:
        add_model(m, curves)

    if "ground" in s:
        bpy.ops.mesh.primitive_plane_add(size=60)
        mat = bpy.data.materials.new("ground")
        mat.use_nodes = True
        shader = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        shader.inputs["Base Color"].default_value = colour(s["ground"]["colour"])
        shader.inputs["Roughness"].default_value = s["ground"]["roughness"]
        bpy.context.object.data.materials.append(mat)

    env = s["environment"]
    world = sc.world = bpy.data.worlds.new("world")
    world.use_nodes = True
    n, link = world.node_tree.nodes, world.node_tree.links.new
    n.clear()
    out, light, picture = n.new("ShaderNodeOutputWorld"), n.new("ShaderNodeBackground"), n.new("ShaderNodeTexEnvironment")
    picture.image = bpy.data.images.load(str(ASSETS / "light" / f"{env['file']}.hdr"))
    light.inputs["Strength"].default_value = env["strength"]
    link(picture.outputs["Color"], light.inputs["Color"])
    if env["visible"]:
        link(light.outputs[0], out.inputs["Surface"])
    else:
        plain, mix, path = n.new("ShaderNodeBackground"), n.new("ShaderNodeMixShader"), n.new("ShaderNodeLightPath")
        plain.inputs["Color"].default_value = colour(env["background"])
        link(path.outputs["Is Camera Ray"], mix.inputs[0])
        link(light.outputs[0], mix.inputs[1])
        link(plain.outputs[0], mix.inputs[2])
        link(mix.outputs[0], out.inputs["Surface"])

    for spot in s["lights"]:
        sun = spot["type"] == "sun"
        data = bpy.data.lights.new("light", "SUN" if sun else "AREA")
        ob = bpy.data.objects.new("light", data)
        bpy.context.collection.objects.link(ob)
        data.color = colour(spot.get("colour", "#FFFFFF"))[:3]
        if sun:
            az, el = math.radians(spot["azimuth"]), math.radians(spot["elevation"])
            data.energy, data.angle = spot["strength"], math.radians(spot["angle"])
            aim(ob, zup([math.sin(az) * math.cos(el), math.sin(el), math.cos(az) * math.cos(el)]) * 20, Vector())
        else:
            data.energy, data.size = spot["watts"], spot["size"]
            aim(ob, zup(spot["at"]), zup(spot["look"]))

    c = s["camera"]
    lens = bpy.data.cameras.new("camera")
    cam = sc.camera = bpy.data.objects.new("camera", lens)
    bpy.context.collection.objects.link(cam)
    lens.sensor_width, lens.lens, lens.clip_start = shared["camera_sensor_mm"], c["lens"], 0.02
    lens.dof.use_dof = c["fstop"] > 0
    lens.dof.focus_distance = c["focus"]
    lens.dof.aperture_fstop = c["fstop"] or 1
    curve = curves[c.get("ease", "linear")]
    move = lambda t: aim(cam, zup(at_time(c["at"], t, curve)), zup(at_time(c["look"], t, curve)))
    move(0)
    if animated(c["at"]) or animated(c["look"]):
        every_frame(move, (cam, "location"), (cam, "rotation_quaternion"))

    sc.view_settings.view_transform = shared["tone_map"]
    sc.view_settings.look = "None"
    sc.render.use_motion_blur, sc.render.motion_blur_shutter = True, shared["shutter"]
    if a.engine == "CYCLES":
        sc.render.engine = "CYCLES"
        sc.cycles.samples = a.samples
        prefs = bpy.context.preferences.addons["cycles"].preferences
        prefs.compute_device_type = "OPTIX"
        prefs.get_devices()
        for d in prefs.devices:
            d.use = d.type == "OPTIX"
        assert any(d.use for d in prefs.devices), "no OptiX device"
        sc.cycles.device = "GPU"
        sc.cycles.use_adaptive_sampling = sc.cycles.use_denoising = False
    else:
        sc.render.engine = "BLENDER_EEVEE"
        sc.eevee.taa_render_samples = a.samples
        sc.eevee.use_raytracing = False
        sc.eevee.use_shadows = True
    sc.render.resolution_x, sc.render.resolution_y = map(int, a.size.split("x"))
    if a.video:
        sc.render.image_settings.media_type = "VIDEO"
        sc.render.image_settings.file_format = "FFMPEG"
        sc.render.ffmpeg.format, sc.render.ffmpeg.codec = "MPEG4", "H264"
        sc.render.ffmpeg.constant_rate_factor = "NONE"
        sc.render.ffmpeg.video_bitrate = 12000
        sc.render.ffmpeg.ffmpeg_preset = "REALTIME"
        sc.render.filepath = str(pathlib.Path(a.out).resolve() / f"{s['name']}.mp4")
        begin = time.perf_counter()
        bpy.ops.render.render(animation=True)
        print("DONE", s["name"], "render seconds", round(time.perf_counter() - begin, 3))
        return
    sc.render.image_settings.file_format = "PNG"
    frames = range(1, FRAMES + 1) if a.frames == "all" else map(int, a.frames.split(","))
    for f in frames:
        sc.frame_set(f)
        sc.render.filepath = str(pathlib.Path(a.out).resolve() / f"{s['name']}-{f:03}.png")
        begin = time.perf_counter()
        bpy.ops.render.render(write_still=True)
        print("FRAME", f, round(time.perf_counter() - begin, 3))
    print("DONE", s["name"], bpy.app.version_string)


main()
