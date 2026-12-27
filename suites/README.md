# Test suites

Scenes that every speed and picture comparison uses. They were written before
the renderer, so they cannot be chosen to suit it. **Changes need the owner's
approval.**

| Suite | Scenes | Exact description |
|---|---|---|
| 2D speed (G3) | 12 clips, 1080p, 30 fps | `2d/remotion/src/clips.tsx`, `kit.tsx` and `2d/data.json` |
| 3D speed (G4, G5) | 6 scenes, 1080p, 240 frames | `3d/scenes.json`, built in Blender by `3d/blender_scene.py` |
| Same picture everywhere (G6) | 14 scenes, 960x540 | `parity/scenes.json` |

The scene language does not exist until M1. Each scene is then translated into
it, without changing its content.

## Prepare and preview

    python suites/fetch.py                 (downloads assets, checks checksums)
    python suites/2d/make_data.py          (photos, logo, moving items)
    blender -b --factory-startup -P suites/3d/make_hall.py
    python suites/check.py

Python needs `numpy`, `opencv-python` and `Pillow`. Previews: `node stills.mjs`
in `2d/remotion` after `npm ci`, and `3d/blender_scene.py` (see its first lines).

## Decisions in these suites

- **The interior is our own hall, not Crytek Sponza.** Sponza's licence is
  Crytek's own agreement, not an open one. The hall has 16,836 triangles, far
  fewer than Sponza. The chess set, with 1.5 million, covers heavy geometry.
- **The overlay clip is used twice.** H.264 cannot store transparency, so the
  speed test renders it over black. Transparency is tested with PNG files.
- **3D effects both engines must have on or off** are listed in
  `3d/scenes.json`. Reflections and bounced light are off in Blender EEVEE too.
- **"Photos" are generated**, so that no picture licence is involved.
- Remotion is a measuring reference only. It has its own licence and is never
  part of the product.

## Credits

`assets.json` lists the source, author, licence and checksum of every file.
Pictures of these two models need a credit when published (CC-BY 4.0):
A Beautiful Game by the MaterialX Project, glTF by Ed Mackey; Fox animation by
tomkranis, glTF by AsoboStudio and scurest.
