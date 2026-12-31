# Write a scene

A scene is a text file that says what is in the video, where, and when. Here you build one step by step. Type the commands in **Terminal** or **PowerShell**.

## 1. Start a project

```powershell
chitrak new title-card my-video
cd my-video
```

This makes the folder `my-video` with a ready scene, `project.scene`, and a font, `Inter.ttf`. You write your own scene next to them. Open a new file:

<!-- not tested here: opens a window -->
```powershell
notepad first.scene
```

## 2. One word

Type this and save it:

<!-- file: first.scene -->
```
size 1280x720  fps 30  length 4s
background #101418
font "Inter.ttf"

text "Good morning" size 130 weight 700 fill #F4EFE6 at 640,360 anchor center
```

Each line starts with what it is. After it come its properties, in any order. `at 640,360` is the middle of a picture of 1280 x 720: x goes right, y goes down.

Now watch it:

<!-- stays open -->
```powershell
chitrak preview first.scene
```

Leave this open. The picture changes every time you save the file. For more commands, open a second terminal in the same folder.

<!-- picture: scene-1 from first.scene, frame 60 -->
![The words Good morning, in cream on black](pictures/scene-1.png)

## 3. Make it move

A property with a colon moves. `y: 0.2s 420, 1s 360` means: 420 at 0.2 seconds, 360 at 1 second, and smoothly between them.

<!-- file: first.scene -->
```
size 1280x720  fps 30  length 4s
background #101418
font "Inter.ttf"

text "Good morning" size 130 weight 700 fill #F4EFE6 at 640,360 anchor center
  y: 0.2s 420, 1s 360
  opacity: 0.2s 0, 1s 1
box size 400x8 fill #FF5A00 at 640,460 anchor center
  width: 0.8s 0, 1.6s 400
```

<!-- picture: scene-2 from first.scene, frame 27 -->
![The words, with an orange line that is still growing below them](pictures/scene-2.png)

The line grows from its middle, because its `anchor` is `center`.

## 4. Add a photo

Copy a photo into the folder. This one comes from a template:

```powershell
chitrak new photo-story ../photos
copy ../photos/photo-2.jpg .
```

Later lines are drawn in front, so the photo comes first. The dark box keeps the words readable, and the `group` lets everything in it fade out together.

<!-- file: first.scene -->
```
size 1280x720  fps 30  length 4s
font "Inter.ttf"
let words = "Good morning"

group
  opacity: 3.5s 1, 4s 0
  image "photo-2.jpg" size 1280x720
    scale: 0s 1, 4s 1.1 ease linear
  box size 1280x720 fill linear 180deg #10141800, #101418CC
  text words size 130 weight 700 fill #F4EFE6 at 640,520 anchor center
    y: 0.2s 580, 1s 520
    opacity: 0.2s 0, 1s 1
```

<!-- picture: scene-3 from first.scene, frame 75 -->
![Good morning in front of purple hills at sunrise](pictures/scene-3.png)

`let` gives a value a name. You can then change it without touching the file, or [once for every row of a table](batch.md).

## 5. Make the video

```powershell
chitrak render first.scene -o first.mp4
chitrak render first.scene -o evening.mp4 --set "words=Good evening"
```

| `-o` | Makes |
|---|---|
| `name.mp4` | a video |
| `name.png` | one picture; `--frame 45` chooses which |
| `name` | a folder of numbered pictures. With `background transparent` they are see-through |

`--size 1920x1080` makes it larger without blurring the words.

## When something is wrong

`chitrak check` finds mistakes and says how to fix them. This scene has a typing mistake:

<!-- file: wrong.scene -->
```
size 1280x720  fps 30  length 4s
font "Inter.ttf"
text "Hello" size 160 wieght 700 fill #F4EFE6 at 640,360
```

<!-- fails -->
```powershell
chitrak check wrong.scene
```

<!-- says -->
```
wrong.scene:3: text has no property called wieght
    fix: Did you mean weight?
```

The number after the name is the line.

## Next

- [Every word of the language](language.md), on one page. Also in the terminal: `chitrak reference`
- [3D models](3d.md)
- The templates are scenes too. Open their `project.scene` to see how they work.
