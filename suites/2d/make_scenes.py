"""Writes the 12 approved clips in chitrak's own scene language.

python suites/2d/make_scenes.py    writes suites/2d/scenes/*.scene
The approved source stays suites/2d/remotion/src/clips.tsx; these are translations of it.
"""
import json
import pathlib

HERE = pathlib.Path(__file__).parent
INK, ORANGE, CREAM, TEAL, GOLD, BLUE, ROSE = "#101418", "#FF5A00", "#F4EFE6", "#1FB5A8", "#F2C14E", "#5B7DB1", "#D64570"
IMG = "../../assets/images"
FONT = 'font "../../assets/fonts/{}.ttf"'


def n(v):
    return f"{round(v, 3):g}" if abs(v) < 1000 else f"{round(v, 2)}".removesuffix(".0")


def photo(i):
    return f'image "{IMG}/photo-{i % 24:02}.jpg"'


def head(seconds, back=INK, fonts=("Inter",)):
    return f"size 1920x1080  fps 30  length {seconds}s\nbackground {back}\n" + "".join(FONT.format(f) + "\n" for f in fonts[:1]) + "\n"


clips = {}

clips["01-title-card"] = head(5) + f"""group
  opacity: 4.5s 1, 5s 0 ease in-out

  text "Fresh Press" size 160 weight 700 fill {CREAM} at 960,480 anchor center
    y: 0.2s 540, 1s 480
    opacity: 0.2s 0, 1s 1

  box size 480x8 fill {ORANGE} at 960,596 anchor top
    width: 0.7s 0, 1.6s 480 ease in-out

  text "Cold brew, made slowly" size 48 fill {CREAM} at 960,670 anchor center
    opacity: 1.2s 0, 2s 1
"""

clips["02-lower-third"] = head(4) + f"""{photo(3)} size 1920x1080

let name = "Amara Okafor"
let role = "Head roaster, Lagos"

group at -900,800
  x: 0.3s -900, 1.1s 120 ease in-out, 3.2s 120, 3.8s -900 ease in-out
  box size 760x150 radius 12 fill #101418E0
  box size 14x150 fill {ORANGE}
  text name size 54 weight 700 fill {CREAM} at 50,52
  text role size 32 fill {GOLD} at 50,110
"""

s = head(4, CREAM) + f'text "Cups sold per month" size 64 weight 700 fill {INK} at 200,130\n\n'
for v in (0, 25, 50, 75, 100):
    s += f'box size 1520x2 fill #10141826 at 200,{n(920 - v * 6.4)}\ntext "{v}" size 26 fill {INK} at 180,{n(920 - v * 6.4)} anchor right\n'
for i, (month, v) in enumerate([("Jan", 42), ("Feb", 55), ("Mar", 48), ("Apr", 67), ("May", 74), ("Jun", 91), ("Jul", 86), ("Aug", 100)]):
    t, x = 0.3 + i * 0.12, 250 + i * 185
    s += f"""
box size 120x{n(v * 6.4)} fill {ORANGE if i == 7 else TEAL} at {x},920 anchor bottom-left
  height: {n(t)}s 0, {n(t + 0.9)}s {n(v * 6.4)}
text "{month}" size 30 fill {INK} at {x + 60},960 anchor center
text "{v}" size 34 weight 700 fill {INK} at {x + 60},{n(892 - v * 6.4)} anchor center
  opacity: {n(t + 0.8)}s 0, {n(t + 1.1)}s 1
"""
clips["03-bar-chart"] = s

data = json.loads((HERE / "data.json").read_text(encoding="utf-8"))
s = head(5)
for d in data["shapes"]:
    size, h = d["size"], d["size"] / 2
    what = {"circle": f"circle size {size}", "box": f"box size {size}x{size} radius {n(size / 8)} anchor center",
            "triangle": f'path "M0 {n(-h)}L{n(h)} {n(h)}H{n(-h)}Z" pivot 0,0'}[d["kind"]]
    s += f"""{what} fill {d['fill']} opacity {d['opacity']}
  at: 0s {d['from'][0]},{d['from'][1]}, 5s {d['to'][0]},{d['to'][1]} ease in-out
  rotate: 0s 0, 5s {d['turn']} ease in-out
"""
clips["04-moving-shapes"] = s

s = head(5)
for d in data["words"]:
    (x, y), (dx, dy) = d["from"], d["move"]
    s += f"""text "{d['text']}" size {d['size']} weight {d['weight']} fill {d['fill']} anchor center
  at: 0s {x},{y}, 5s {n(x + dx)},{n(y + dy)} ease linear
"""
clips["05-moving-words"] = s

clips["06-logo-reveal"] = head(4, CREAM) + f"""group at 960,430
  scale: 0.2s 0.6, 1.4s 1
  rotate: 0.2s -30, 1.4s 0
  mask circle size 600
    size: 0.2s 0, 1.4s 600 ease in-out
  image "{IMG}/logo.svg" size 600x600 anchor center

text "Fresh Press" size 96 weight 700 fill {INK} at 960,860 anchor center
  y: 1.3s 900, 2.1s 860
  opacity: 1.3s 0, 2.1s 1
"""

s = head(5) + """group pivot 960,540
  at: 0s 420,240, 5s 0,0 ease in-out
  scale: 0s 1.7, 5s 1 ease in-out
"""
for i in range(24):
    s += f"""  {photo(i)} size 304x208 radius 14 at {12 + i % 6 * 317},{102 + i // 6 * 220}
    opacity: {n(i * 0.04)}s 0, {n(i * 0.04 + 0.5)}s 1
"""
clips["07-image-wall"] = s

clips["08-mask-wipe"] = head(4) + f"""{photo(7)} size 1920x1080

group
  mask box size 2520x1080 fill linear 90deg #FFFFFF, #FFFFFF 88.0952%, #FFFFFF00
    x: 0.5s -2520, 3s -300 ease in-out
  box size 1920x1080 fill linear 135deg {ORANGE}, {ROSE}, {BLUE}
  text "New season" size 220 weight 800 fill linear 90deg {CREAM}, {GOLD} at 960,540 anchor center
"""

s = head(5)
for i, (x, y, d, fill) in enumerate([(380, 300, 420, ORANGE), (1500, 260, 500, TEAL), (1000, 880, 460, ROSE)]):
    k = -1 if i % 2 else 1
    s += f"circle size {d} fill {fill} blur 80 at {x},{y}\n  x: 0s {x - 120 * k}, 5s {x + 120 * k} ease in-out\n"
for i, word in enumerate(["Bloom", "Pour", "Steep", "Press", "Chill", "Serve"]):
    x, y, a, b = 210 + i % 3 * 520, 190 + i // 3 * 370, n(0.2 + i * 0.12), n(1.2 + i * 0.12)
    s += f"""
group at {x},{y}
  y: {a}s {y + 80}, {b}s {y}
  opacity: {a}s 0, {b}s 1
""" + ("  blur: 2s 0, 3s 16 ease in-out, 4s 0 ease in-out\n" if i == 4 else "") + f"""  box size 460x310 radius 24 fill {CREAM} shadow 0,24 48 #00000073
  box size 396x170 radius 14 fill {[ORANGE, TEAL, GOLD, BLUE, ROSE, INK][i]} at 32,32
  text "{word}" size 40 weight 700 fill {INK} at 32,252
"""
clips["09-shadows-blur"] = s

clips["10-two-scripts"] = head(5, "#1B1330") + f"""text "ताज़ी कॉफ़ी, हर सुबह" {FONT.format("NotoSansDevanagari")} size 130 weight 700 fill {CREAM} at 960,370 anchor center
  y: 0.2s 420, 1.1s 370
  opacity: 0.2s 0, 1.1s 1

box size 600x6 fill {ORANGE} at 960,522 anchor top
  width: 0.8s 0, 1.6s 600 ease in-out

text "قهوة طازجة كل صباح" {FONT.format("NotoSansArabic")} size 130 weight 700 fill {GOLD} at 960,690 anchor center
  y: 1.2s 740, 2.1s 690
  opacity: 1.2s 0, 2.1s 1

text "Fresh coffee, every morning" size 36 fill {CREAM} at 960,900 anchor center
  opacity: 2.2s 0, 3s 0.8
"""

clips["11-overlay"] = head(4, "transparent") + f"""group
  opacity: 0.2s 0, 0.7s 1
  box size 250x92 radius 46 fill {ORANGE} shadow 0,12 32 #00000080 at 1590,70
  text "ON AIR" size 40 weight 700 fill #FFFFFF at 1664,116

circle size 24 fill #FFFFFF at 1636,116
  opacity: 0.5s 1, 1s 0.2 ease in-out, 1.5s 1 ease in-out, 2s 0.2 ease in-out, 2.5s 1 ease in-out, 3s 0.2 ease in-out, 3.5s 1 ease in-out

box size 1680x200 radius 28 fill #1014188C at 120,790
  y: 0.4s 1100, 1.2s 790
text "Drop this over any footage" size 60 weight 700 fill {CREAM} at 170,890
  y: 0.4s 1200, 1.2s 890
"""

s = head(60)
for i, (title, body, fill) in enumerate([("Pick", "Ripe cherries, chosen by hand", ORANGE), ("Wash", "Clean water, twelve hours", TEAL), ("Dry", "Ten days of mountain sun", GOLD),
                                         ("Roast", "Eleven minutes, never rushed", ROSE), ("Rest", "Three quiet days", BLUE), ("Pour", "Your cup is ready", ORANGE)]):
    s += f"""group start {i * 10}s end {i * 10 + 10}s
  opacity: 0s 0, 0.6s 1 ease in-out, 9.4s 1, 10s 0 ease in-out
  {photo(i * 4)} size 960x1080 at 960,0
    scale: 0s 1, 10s 1.08 ease linear
  box size 960x1080 fill {INK}
  text "Step {i + 1} of 6" size 44 weight 700 fill {fill} at 120,300
  text "{title}" size 170 weight 700 fill {CREAM} at 120,450
    y: 0.1s 500, 0.9s 450
  text "{body}" size 46 fill {CREAM} at 120,610
    opacity: 0.5s 0, 1.2s 1

"""
s += f"box size 1920x16 fill {ORANGE} at 0,1064\n  width: 0s 0, 60s 1920 ease linear\n"
clips["12-sixty-seconds"] = s

if __name__ == "__main__":
    out = HERE / "scenes"
    out.mkdir(exist_ok=True)
    for name, text in clips.items():
        (out / f"{name}.scene").write_text(text, encoding="utf-8", newline="\n")
    print(len(clips), "scenes written")
