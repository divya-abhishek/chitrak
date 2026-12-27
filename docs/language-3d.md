# Scene language, version 0: 3D

The second page of [the scene language](language.md). `world` adds 3D to a scene.

```
size 1920x1080  fps 30  length 8s
background #C9C3B8
font "fonts/Inter.ttf"

world
  camera at 0,0.75,4.2 look bottle lens 70 fstop 2.8
  sky studio power 0.7
  light area at 2.2,2.6,1.8 look bottle size 1.4 power 130
  ground fill #C9C3B8 rough 0.45
  bottle = model "bottle.glb" fit 1 anchor bottom
    turn: 0s 0deg, 8s 360deg ease linear
  text "Fresh" size 0.4 depth 0.1 fill #FF5A00 at 1.2,0.2,0

text "Cold brew" size 96 fill #101418 at 50%,900 anchor center
```

**World:** `world` holds the 3D objects indented below it, once in a scene. 2D objects before it are drawn behind the 3D picture, those after it in front, and `background` shows where the world is empty. It can have `opacity`, `start` and `end`.

**Inside a world**
- Positions are `x,y,z` in metres: x right, y up, z towards you. `at`, or `x` `y` `z` alone. Nearer things cover farther ones, whatever the order of lines.
- `turn` spins around the upright axis, `tilt` nods forward, `roll` leans sideways, in degrees. `scale` is one number.
- `anchor` `center` (default) or `bottom`: which part sits at `at`. A model without `anchor` uses its own zero point.
- Animation, names, `let`, `start` and `end` work as in 2D.

| Object | Own properties |
|---|---|
| `model "file.glb"` | `fit 1` (longest side in metres, instead of `scale`), `clip "Run"` (its animation, repeated; default the first, or `none`) |
| `box` `sphere` | `size` 1x0.5x1, or one number |
| `ground` | a flat floor. `size` (default 60x60) |
| `text "words"` | as in 2D, with sizes in metres. `depth` makes it solid, with a plain `fill` and no `stroke`, `shadow`, `blur` or `opacity` |
| `image "file"` | a flat picture. `size` 2x1 |
| `group` | as in 2D |
| `camera` | `at` `look` `lens` in mm (50), or `ortho 3` (height of the view in metres, without perspective). `fstop` (lower is more blur, 0 is all sharp) `focus` in metres (default: where it looks). `shutter` 0 to 1 (motion blur, 0.5) `exposure` (1) `tone` agx/neutral/none |
| `sky studio` or `sky "file.hdr"` | light from all around. `power` (1) `turn` `show` yes/no (default no) |
| `light sun` | `azimuth` (0 front, 90 right) `elevation` `power` in W/m² `size` in degrees (0.5) |
| `light area` | `at` `look` `size` `power` in watts |
| `light point` `light spot` | `at` `size` (how wide the lamp is) `power` in watts; spot also `look` `cone` in degrees `soft` 0 to 1 |

- `look` and `focus` take a place or the name of an object, and follow it.
- Surfaces (box, sphere, ground, solid text): `fill` colour, `rough` 0 mirror to 1 matt (0.6), `metal` 0 or 1. Lights use `fill` for their colour.
- Flat text and images keep their own brightness; everything else is lit.
- Without a `camera`, or without its `at`, the whole world is in view. Without `look`, the camera looks at the middle. Without `sky` and `light`, `sky studio` is used.
- 3D colours pass through `tone`, so they are not exact. 2D colours and `background` are.
