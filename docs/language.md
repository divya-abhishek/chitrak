# Scene language, version 0

A scene is a text file ending in `.scene`. One statement per line. `//` starts a comment. This page is 2D; [3D](language-3d.md) has its own.

```
size 1920x1080  fps 30  length 5s
background #101418
font "fonts/Inter.ttf"
let headline = "Fresh Press"

image "photo.jpg" size 1920x1080

group
  opacity: 4.5s 1, 5s 0 ease in-out
  text headline size 160 weight 700 fill #F4EFE6 at 50%,480 anchor center
    y: 0.2s 540, 1s 480
  box size 480x8 fill #FF5A00 at 50%,596 anchor top
    width: 0.7s 0, 1.6s 480
```

**Rules**
- An object starts a line. Its properties follow as `word value`, on that line or on indented lines below. Order does not matter.
- Later objects are drawn in front.
- `name = text "Hi"` names an object. `let name = value` makes a value you can change with `--set name=value`, or with a table (`batch`).
- Units: `px` (may be left out), `%` of the frame, `s`, `deg`. x goes right, y goes down.
- Colours: `#RRGGBB` or `#RRGGBBAA`.
- File paths start at the scene's folder. Files elsewhere need `--allow-dir FOLDER`.

**Scene settings:** `size`, `fps` (also `30000/1001`), `length`, `background` colour or `transparent` (default `#000000`), `font` (default for all text)

**Objects**
| Object | Own properties |
|---|---|
| `text "words"` | `font` `size` `weight` `wrap` (line width) `align` left/center/right `line` (line height, 1.2) `spacing` |
| `box` | `size` 480x80 (required) `radius` |
| `circle` | `size` (diameter, required) |
| `path "M0 0L9 9"` | SVG path data; its 0,0 sits at `at` |
| `image "file"` | PNG, JPEG or SVG. `size` `radius` `fit` cover/contain/stretch |
| `group` | holds the indented objects below it; their positions start at the group's `at` |

**Properties of every object**
- `at x,y`, or `x` and `y` alone
- `anchor`: which part sits at that point. `top-left` `top` `top-right` `left` `center` `right` `bottom-left` `bottom` `bottom-right`. Default: text `left`, circle `center`, others `top-left`. Paths and groups have no anchor. Up and down, text is measured by its line height.
- `scale` `rotate` around `pivot x,y`, measured from `at` (default: the object's middle; for a group, `0,0`)
- `opacity` 0 to 1, `blur` in pixels
- `start 10s end 20s`: visible only then. Times inside count from its start.

**Paint** (text, box, circle, path)
- `fill #FF5A00`
- `fill linear 90deg #F4EFE6, #F2C14E 80%` or `fill linear 0%,0% to 100%,100% #F4EFE6, #F2C14E`; 90deg runs left to right
- `fill radial #F4EFE6, #1FB5A8` from the middle to the edge
- `stroke #101418 8` `dash 24,14` `cap` butt/round/square `join` miter/round/bevel
- `shadow 0,24 48 #00000073`: offset, softness, colour

**Animation:** `property: time value, time value ease NAME`
- Works on every property that is a number, a position, a size or a plain colour. `width` and `height` change one side of a `size`.
- `ease` describes the move that arrives at its value: `linear`, `in`, `out` (default), `in-out`, `step` (jumps at that time).
- The first value holds before the first time, the last value after the last.

**Mask:** put `mask` before an object in a group. The group shows only where that object is solid.
```
group at 960,540
  mask circle size 600
    size: 0s 0, 1s 600
  image "photo.jpg" size 960x540 anchor center
```

There are no loops, sums or code. A missing file, font or letter is an error, never a silent replacement.
