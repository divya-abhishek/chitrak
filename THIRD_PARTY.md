# Parts made by others

The libraries that chitrak is built from are listed, with their full licences, in
`LIBRARIES.txt` of every download (made by `packaging/package.py`).

## Code

| Part | From | Licence | What changed |
|---|---|---|---|
| Rule that keeps bumps from glowing in grazing light, in `crates/chitrak-world/src/world.wgsl` | Cycles, `kernel/closure/bsdf.h`, https://projects.blender.org/blender/cycles | Apache-2.0, Copyright Blender Foundation | Written again in WGSL |

The AgX look in `crates/chitrak-world/src/tone.wgsl` follows AgX by Troy Sobotka. Its
numbers were fitted to pictures; no code was copied.

## Files

| File | By | Licence |
|---|---|---|
| `Inter.ttf` | The Inter Project Authors, https://github.com/rsms/inter | OFL-1.1, in `crates/chitrak/templates/shared/Inter-licence.txt` |
| `toy-car.glb` | Model by Guido Odendahl, materials edited by Eric Chadwick, from the Khronos glTF sample models, https://github.com/KhronosGroup/glTF-Sample-Assets | CC0-1.0 |
| `suites/assets/models/hall.glb` (only for tests) | Made for this project by `suites/3d/make_hall.py`, with textures of Poly Haven, https://polyhaven.com | Apache-2.0, textures CC0-1.0 |
| `logo.svg`, `photo-1.jpg` to `photo-3.jpg` | Made for this project | Apache-2.0 |
