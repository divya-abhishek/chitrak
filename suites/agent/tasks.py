"""The 20 tasks for AI assistants (G8), and how each is judged. Fixed before the first run.

A scene is valid when `chitrak check` finds no mistake and every assertion of its task holds.
`s` is the scene: s.info (chitrak inspect), s.text, s.at(seconds) a picture whose longer side has 960 pixels
(numbers 0 to 255: red, green, blue, opacity), s.has(words).
"""
import re

import numpy as np

TASKS = {}


def task(name, words, files=""):
    def add(judge):
        TASKS[name] = (words, files.split(), judge)
    return add


def near(picture, colour, far=60):
    c = [int(colour[i:i + 2], 16) for i in (1, 3, 5)]
    return (np.abs(picture[..., :3].astype(int) - c).max(-1) < far) & (picture[..., 3] > 128)


def changed(a, b, far=24):
    return np.abs(a.astype(int) - b.astype(int)).max(-1) > far


def box(mask):
    """Left, top, right, bottom as shares of the picture."""
    y, x = np.nonzero(mask)
    assert len(x), "nothing to see"
    h, w = mask.shape
    return x.min() / w, y.min() / h, (x.max() + 1) / w, (y.max() + 1) / h


def form(s, w, h, seconds, fps=30):
    assert s.info["size"] == [w, h], f"size is {s.info['size']}"
    assert abs(s.seconds - seconds) < 0.05, f"length is {s.seconds}"
    assert abs(s.fps - fps) < 0.01, f"fps is {s.fps}"


@task("title", "A title video: 1920x1080, 30 fps, 5 seconds, near-black background. The words Morning Market in large "
      "light letters in the middle. They fade in during the first second and stay until the end.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 5)
    assert s.has("Morning Market")
    first, last = s.at(0), s.at(4.9)
    assert first[..., :3].max() < 90, "words are visible at 0 s"
    light = last[..., :3].min(-1) > 130
    l, t, r, b = box(light)
    assert abs((l + r) / 2 - 0.5) < 0.05 and abs((t + b) / 2 - 0.5) < 0.12 and r - l > 0.25, (l, t, r, b)
    assert int(s.at(0.1)[..., :3].max()) < int(last[..., :3].max()) - 25, "no fade"


@task("name-tag", "A name tag to lay over another video: 1920x1080, 30 fps, 4 seconds, transparent background. In the lower "
      "left, a dark box with the name Asha Rao and below it, smaller, the job Head brewer. The tag slides in from the left.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 4)
    assert s.has("Asha Rao") and s.has("Head brewer")
    p = s.at(2.5)
    l, t, r, b = box(p[..., 3] > 100)
    assert p[5, -5, 3] == 0, "background is not transparent"
    assert l < 0.25 and r < 0.75 and t > 0.5, (l, t, r, b)
    first = s.at(0)[..., 3] > 100
    assert not first.any() or box(first)[2] < r - 0.05, "it does not slide in"


@task("countdown", "A countdown from 5 to 1: 1080x1080, 30 fps, 5 seconds. Each number fills most of the height, is in the middle, "
      "and is shown for exactly one second.", "Inter.ttf")
def _(s):
    form(s, 1080, 1080, 5)
    for n in "54321":
        assert re.search(rf'"{n}"', s.text), f"no {n}"
    shown = [s.at(i + 0.6) for i in range(5)]
    for i, p in enumerate(shown):
        l, t, r, b = box(changed(p, np.broadcast_to(p[2, 2], p.shape)))
        assert b - t > 0.4 and abs((l + r) / 2 - 0.5) < 0.12, (i, l, t, r, b)
        assert all(changed(p, q).mean() > 0.02 for q in shown[i + 1:]), "two numbers look the same"


@task("bar-chart", "An animated bar chart: 1920x1080, 30 fps, 4 seconds, light background. Three bars in the colour #1FB5A8 for "
      "Jan 40, Feb 65 and Mar 90, with their months below. The bars grow up from a common base line, and their final heights "
      "are in the right proportion.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 4)
    assert all(s.has(m) for m in ("Jan", "Feb", "Mar"))
    last, early = near(s.at(3.9), "#1FB5A8", 30), near(s.at(0.1), "#1FB5A8", 30)
    high = last.sum(0)
    edges = np.flatnonzero(np.diff(np.r_[0, high > 4, 0]))
    bars = [np.median(high[a:b]) for a, b in zip(edges[::2], edges[1::2]) if b - a > 6]
    assert len(bars) == 3, f"{len(bars)} bars"
    assert abs(bars[0] / bars[2] - 40 / 90) < 0.05 and abs(bars[1] / bars[2] - 65 / 90) < 0.05, bars
    assert early.sum() < 0.5 * last.sum(), "they do not grow"


@task("photo-story", "A photo story: 1920x1080, 30 fps, 9 seconds. photo-1.jpg, photo-2.jpg and photo-3.jpg fill the whole picture, "
      "about 3 seconds each in this order, and blend softly into each other.", "photo-1.jpg photo-2.jpg photo-3.jpg")
def _(s):
    form(s, 1920, 1080, 9)
    photos = [s.photo(f"photo-{i}.jpg") for i in (1, 2, 3)]
    for i, t in enumerate((1.3, 4.5, 7.7)):
        far = [np.abs(s.at(t)[..., :3].mean((0, 1)) - p[..., :3].mean((0, 1))).sum() for p in photos]
        assert int(np.argmin(far)) == i, f"at {t} s: photo {np.argmin(far) + 1}"
    steps = [changed(s.at(t), s.at(t + 0.1), 60).mean() for t in np.arange(2, 7, 0.1)]
    assert max(steps) < 0.5, "a hard cut"


@task("logo", "A logo reveal: 1920x1080, 30 fps, 3 seconds, white background. logo.svg starts small and invisible in the middle and "
      "grows to about 500 pixels.", "logo.svg")
def _(s):
    form(s, 1920, 1080, 3)
    white = lambda p: changed(p, np.full_like(p, 255))
    l, t, r, b = box(white(s.at(2.9)))
    assert 0.18 < r - l < 0.33 and abs((l + r) / 2 - 0.5) < 0.04 and abs((t + b) / 2 - 0.5) < 0.06, (l, t, r, b)
    assert white(s.at(0)).sum() < 0.1 * white(s.at(2.9)).sum(), "visible at 0 s"


@task("phone-offer", "An upright video for phones: 1080x1920, 30 fps, 6 seconds. photo-2.jpg covers the top half. Below it on a dark "
      "background, in large letters, 50% off, and smaller, Only today. Both lines appear one after the other.", "Inter.ttf photo-2.jpg")
def _(s):
    form(s, 1080, 1920, 6)
    assert s.has("50% off") and s.has("Only today")
    p = s.at(5)
    h = p.shape[0]
    top, low = p[: h // 2 - 10], p[h // 2 + 40:]
    assert top[..., :3].std() > 15, "no photo in the top half"
    assert np.median(low[..., :3].max(-1)) < 90, "not dark below"
    words = [changed(s.at(t)[h // 2 + 40:], s.at(0)[h // 2 + 40:]).sum() for t in np.arange(0, 5.1, 0.25)]
    rises = [i for i in range(1, len(words)) if words[i] > words[i - 1] + 0.02 * max(words)]
    assert max(words) > 200 and len(rises) >= 2, "nothing appears below"


@task("hindi", "A greeting: 1920x1080, 30 fps, 3 seconds, dark blue background, the Hindi words नमस्ते दुनिया large and light in "
      "the middle.", "NotoSansDevanagari.ttf Inter.ttf")
def _(s):
    form(s, 1920, 1080, 3)
    assert s.has("नमस्ते दुनिया")
    p = s.at(2)
    assert p[3, 3, 2] > p[3, 3, 0] and p[3, 3, :3].max() < 140, "background is not dark blue"
    l, t, r, b = box(p[..., :3].min(-1) > 120)
    assert r - l > 0.2 and abs((l + r) / 2 - 0.5) < 0.05, (l, t, r, b)


@task("circle-reveal", "photo-1.jpg shown through a circle: 1920x1080, 30 fps, 3 seconds, black background. The circle sits in the middle "
      "and grows from nothing to a diameter of 900 pixels at 2 seconds. Outside the circle everything stays black.", "photo-1.jpg")
def _(s):
    form(s, 1920, 1080, 3)
    seen = lambda t: s.at(t)[..., :3].max(-1) > 24
    assert seen(0).mean() < 0.005, "visible at 0 s"
    l, t, r, b = box(seen(2.8))
    assert abs(r - l - 900 / 1920) < 0.03 and abs(b - t - 900 / 1080) < 0.04, (l, t, r, b)
    assert abs((l + r) / 2 - 0.5) < 0.02
    assert seen(1).sum() < 0.95 * seen(2.8).sum()
    assert s.at(2.8)[..., :3][seen(2.8)].std() > 8, "no photo"


@task("moving-ball", "A circle with the colour #FF5A00 and a diameter of 120 pixels crosses the picture in a straight line at constant speed, "
      "from x 200 at the start to x 1720 at 4 seconds, at half height. 1920x1080, 30 fps, 4 seconds, dark background.")
def _(s):
    form(s, 1920, 1080, 4)
    for t in (0, 1, 2, 3):
        l, top, r, b = box(near(s.at(t), "#FF5A00"))
        assert abs((l + r) / 2 * 1920 - (200 + 380 * t)) < 16, (t, (l + r) / 2 * 1920)
        assert abs((top + b) / 2 - 0.5) < 0.02 and abs((r - l) * 1920 - 120) < 14


@task("turntable", "toy-car.glb stands on a floor in soft studio light and turns once around in 6 seconds at constant speed, so that the "
      "video can repeat. 1280x720, 30 fps. The whole model stays in view.", "toy-car.glb")
def _(s):
    form(s, 1280, 720, 6)
    assert "toy-car.glb" in s.text
    turn = [s.at(t) for t in (0, 1.5, 3, 4.5)]
    assert all(changed(a, b).mean() > 0.01 for a, b in zip(turn, turn[1:])), "it does not turn"
    assert changed(s.at(0), s.at(5.9667)).mean() < 0.3 * changed(turn[0], turn[2]).mean() + 0.02, "start and end do not fit"
    red = [near(p, "#A02018", 70) for p in turn]
    assert all(m.any() for m in red), "the model is not in view"
    assert all(not (m[:, 0].any() or m[:, -1].any() or m[0].any() or m[-1].any()) for m in red), "the model is cut off"


@task("product", "A product video: 1920x1080, 30 fps, 5 seconds. toy-car.glb on the right half, slowly turning, on a light background. On the "
      "left half, flat dark words in front: Little Racer, and below it smaller $24.", "Inter.ttf toy-car.glb")
def _(s):
    form(s, 1920, 1080, 5)
    assert s.has("Little Racer") and s.has("$24")
    p = s.at(4.5)
    w = p.shape[1]
    assert changed(s.at(2.5), p)[:, w // 2:].mean() > 0.005, "the model does not turn"
    assert (p[:, : w // 2, :3].max(-1) < 90).sum() > 300, "no dark words on the left"
    assert near(p, "#A02018", 70)[:, w // 2:].sum() > near(p, "#A02018", 70)[:, : w // 2].sum(), "the model is not on the right"
    assert p[4, 4, :3].min() > 130, "the background is not light"


@task("solid-letters", "The word HELLO as solid 3D letters, 0.2 m deep, standing on a floor, lit by a low sun that throws shadows. The camera "
      "moves slowly sideways. 1920x1080, 30 fps, 4 seconds.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 4)
    assert s.has("HELLO") and re.search(r"depth\s+0?\.20?\b", s.text) and re.search(r"light\s+sun", s.text)
    assert changed(s.at(0), s.at(3.9)).mean() > 0.02, "the camera does not move"
    assert s.at(2)[..., :3].std() > 12, "hardly anything to see"


@task("fox", "Fox.glb runs: use its animation called Run. The camera looks at it from the side. Blue sky colour behind it. 1280x720, 30 fps, "
      "3 seconds. The fox is at least a third of the picture's width.", "Fox.glb")
def _(s):
    form(s, 1280, 720, 3)
    assert re.search(r'clip\s+"Run"', s.text), "not the clip Run"
    p, q = s.at(1), s.at(1.2)
    assert changed(p, q).mean() > 0.003, "it does not move"
    assert p[3, 3, 2] > p[3, 3, 0] + 15, "no blue behind it"
    fox = (p[..., 0].astype(int) > p[..., 2].astype(int) + 25)
    l, t, r, b = box(fox)
    assert r - l > 0.3, (l, t, r, b)


BROKEN = """size 1920x1080  fps 30  length 4s
background #1014
font "Inter.tff"

text "Open late" sise 180 weight 700 fill #F4EFE6 at 960,500 anchor center
  y: 0.2s 560, 1s 500 ease slow
box size 600x10 fill #FF5A00 at 960,640 anchor middle
"""


@task("repair", "repair.scene has mistakes. Repair it without changing what it is meant to show: the words Open late, 180 pixels, moving up "
      "to the middle, and an orange line of 600x10 below them.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 4)
    assert s.has("Open late") and re.search(r"(?<!\w)size 180", s.text) and "600x10" in s.text and "#FF5A00" in s.text.upper()
    l, t, r, b = box(near(s.at(3.5), "#FF5A00"))
    assert abs(r - l - 600 / 1920) < 0.02 and abs((l + r) / 2 - 0.5) < 0.02, (l, t, r, b)
    assert changed(s.at(0.2), s.at(2)).any(), "the words do not move"


@task("change", "change.scene is a finished title. Change only two things: the headline becomes Winter Roast, and the line below the words "
      "becomes #1FB5A8. Leave everything else as it is.", "Inter.ttf")
def _(s):
    old = s.original.splitlines()
    new = [line for line in s.text.splitlines()]
    assert len(old) == len(new), "lines were added or removed"
    other = [(a, b) for a, b in zip(old, new) if a.strip() != b.strip()]
    assert len(other) == 2, other
    assert s.has("Winter Roast") and near(s.at(3), "#1FB5A8", 30).any()


@task("for-a-table", "A title for speakers that will be filled from a table. Its columns are called name and city. Shown with the example Ben Cole "
      "from Lagos: the name large, the city small below it. 1920x1080, 30 fps, 4 seconds. Long names of up to 40 letters must still fit "
      "in the picture.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 4)
    assert s.has("Ben Cole") and s.has("Lagos")
    plain, other = s.at(3), s.at(3, name="Maximiliana Oluwaseun Featherstonehaugh", city="Kyoto")
    assert changed(plain, other).mean() > 0.005, "the values are not used"
    l, t, r, b = box(s.letters(3, name="Maximiliana Oluwaseun Featherstonehaugh"))
    assert l > 0 and r < 1 and t > 0 and b < 1, "a long name is cut off"


@task("quote", "A quotation: 1920x1080, 30 fps, 8 seconds, calm colours. The text \"Good coffee is mostly patience. You wait for the water, you wait "
      "for the bloom, and then you wait for the cup to cool.\" in several lines, with at least 100 pixels of free space on every side. "
      "Below it: Ines Duarte.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 8)
    words = " ".join(s.words().split())
    for w in ("Good coffee is mostly patience", "wait for the cup to cool", "Ines Duarte"):
        assert w in words, w
    p = s.at(6)
    l, t, r, b = box(s.letters(6))
    assert l > 95 / 1920 and r < 1 - 95 / 1920 and t > 95 / 1080 and b < 1 - 95 / 1080, (l, t, r, b)
    assert b - t > 0.2, "not several lines"


@task("card", "A card in the middle: white, 900x500 pixels, rounded corners, a soft shadow, on a background that changes from #1FB5A8 on the left to "
      "#5B7DB1 on the right. On the card, dark: Team lunch, and below it Friday, 12:30. 1920x1080, 30 fps, 3 seconds.", "Inter.ttf")
def _(s):
    form(s, 1920, 1080, 3)
    assert s.has("Team lunch") and s.has("Friday, 12:30")
    p = s.at(2.9)
    l, t, r, b = box(p[..., :3].min(-1) > 245)
    assert abs(r - l - 900 / 1920) < 0.02 and abs(b - t - 500 / 1080) < 0.03 and abs((l + r) / 2 - 0.5) < 0.02, (l, t, r, b)
    assert near(p, "#1FB5A8", 24)[:, :6].mean() > 0.8 and near(p, "#5B7DB1", 24)[:, -6:].mean() > 0.8, "background"
    assert "shadow" in s.text and "radius" in s.text


@task("three-parts", "A short video in three parts: 1920x1080, 30 fps, 9 seconds. From 0 to 3 s the words Fresh Press on a dark background; from 3 to 6 s "
      "photo-3.jpg over the whole picture; from 6 to 9 s the words See you soon on the same dark background.", "Inter.ttf photo-3.jpg")
def _(s):
    form(s, 1920, 1080, 9)
    assert s.has("Fresh Press") and s.has("See you soon")
    a, b, c = s.at(1.5), s.at(4.5), s.at(7.5)
    assert changed(b, a).mean() > 0.5 and changed(b, c).mean() > 0.5, "the photo does not cover the picture"
    assert np.abs(a[3, 3, :3].astype(int) - c[3, 3, :3]).max() < 12 and a[3, 3, :3].max() < 100, "not the same dark background"
    assert changed(a, c).any(), "the words do not change"
