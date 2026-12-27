"""Builds the interior scene, a columned hall of our own design, as hall.glb.

It replaces Crytek Sponza, whose licence is not an open one. Textures: Poly
Haven, CC0. Run: blender -b --factory-startup -P suites/3d/make_hall.py
"""
import math
import pathlib

import bmesh
import bpy

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "assets"
BAYS, BAY, HALF, THICK = 7, 3.0, 3.0, 0.5  # metres; Blender axes, Z up
SPRING, RADIUS, TOP = 3.2, 1.2, 5.2


def material(name, texture, scale):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nodes, links = m.node_tree.nodes, m.node_tree.links
    shader = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")

    def image(kind, colour):
        n = nodes.new("ShaderNodeTexImage")
        n.image = bpy.data.images.load(str(ASSETS / "textures" / f"{texture}_{kind}_1k.jpg"))
        n.image.colorspace_settings.name = "sRGB" if colour else "Non-Color"
        return n.outputs["Color"]

    links.new(image("diff", True), shader.inputs["Base Color"])
    links.new(image("rough", False), shader.inputs["Roughness"])
    bump = nodes.new("ShaderNodeNormalMap")
    links.new(image("nor_gl", False), bump.inputs["Color"])
    links.new(bump.outputs["Normal"], shader.inputs["Normal"])
    m["scale"] = scale
    return m


def add(name, build, mat, smooth=False):
    bm = bmesh.new()
    build(bm)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    uv = bm.loops.layers.uv.new("UVMap")
    for f in bm.faces:
        f.smooth = smooth
        axis = max(range(3), key=lambda i: abs(f.normal[i]))
        a, b = [(1, 2), (0, 2), (0, 1)][axis]
        for loop in f.loops:
            loop[uv].uv = (loop.vert.co[a] / mat["scale"], loop.vert.co[b] / mat["scale"])
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    mesh.materials.append(mat)
    ob = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(ob)
    return ob


def box(bm, lo, hi):
    v = [bm.verts.new((x, y, z)) for x in (lo[0], hi[0]) for y in (lo[1], hi[1]) for z in (lo[2], hi[2])]
    for q in ((0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)):
        bm.faces.new([v[i] for i in q])


def lathe(bm, x, y, profile, sides=48):
    rings = [
        [bm.verts.new((x + r * math.cos(k * math.tau / sides), y + r * math.sin(k * math.tau / sides), z)) for k in range(sides)]
        for r, z in profile
    ]
    for a, b in zip(rings, rings[1:]):
        for k in range(sides):
            bm.faces.new((a[k], a[(k + 1) % sides], b[(k + 1) % sides], b[k]))


def arcade(bm, x):
    """The wall above the columns, with one round arch per bay."""
    for bay in range(BAYS):
        y0, mid = bay * BAY, (bay + 0.5) * BAY
        curve = [(mid - RADIUS * math.cos(math.pi * k / 32), SPRING + RADIUS * math.sin(math.pi * k / 32)) for k in range(33)]
        low = [(y0, SPRING)] + curve + [(y0 + BAY, SPRING)]
        high = [(y0, TOP)] + [(y, TOP) for y, _ in curve] + [(y0 + BAY, TOP)]
        sides = []
        for dx in (-THICK / 2, THICK / 2):
            sides.append([[bm.verts.new((x + dx, *p)) for p in line] for line in (low, high)])
        for lo, hi in sides:
            for k in range(len(lo) - 1):
                bm.faces.new((lo[k], lo[k + 1], hi[k + 1], hi[k]))
        for k in range(len(low) - 1):
            a, b = sides[0][0], sides[1][0]
            bm.faces.new((a[k], a[k + 1], b[k + 1], b[k]))


def vault(bm):
    length, rows = BAYS * BAY, 48
    lines = []
    for k in range(rows + 1):
        a = math.pi * k / rows
        lines.append([bm.verts.new((-HALF * math.cos(a), y, TOP + 1.6 * math.sin(a))) for y in (0, length)])
    for a, b in zip(lines, lines[1:]):
        bm.faces.new((a[0], a[1], b[1], b[0]))


bpy.ops.wm.read_factory_settings(use_empty=True)
marble, brick, plaster = material("floor", "marble_01", 2.0), material("brick", "castle_brick_07", 2.0), material("plaster", "plastered_wall_02", 2.5)
length = BAYS * BAY
add("floor", lambda bm: box(bm, (-6, -1, -0.2), (6, length + 1, 0)), marble)
for side in (-1, 1):
    add("arcade", lambda bm: arcade(bm, side * HALF), plaster)

    def columns(bm):
        for n in range(BAYS + 1):
            lathe(bm, side * HALF, n * BAY, [(0.0, 0), (0.36, 0), (0.36, 0.18), (0.3, 0.26), (0.24, 0.34), (0.2, 2.8), (0.24, 2.9), (0.32, 3.05), (0.34, SPRING), (0, SPRING)])

    add("columns", columns, marble, smooth=True)
add("wall", lambda bm: box(bm, (5.6, -1, 0), (6, length + 1, TOP)), brick)
add("aisle roof", lambda bm: [box(bm, (HALF, -1, TOP), (6, length + 1, TOP + 0.2)), box(bm, (-6, -1, TOP), (-HALF, length + 1, TOP + 0.2))], plaster)
add("end wall", lambda bm: box(bm, (-6, length + 0.6, 0), (6, length + 1, TOP + 2)), brick)
add("vault", vault, plaster, smooth=True)
for m in bpy.data.materials:
    del m["scale"]
bpy.ops.export_scene.gltf(filepath=str(ASSETS / "models" / "hall.glb"), export_format="GLB", export_image_format="AUTO", export_yup=True)
print("hall.glb:", sum(len(o.data.polygons) for o in bpy.data.objects), "faces")
