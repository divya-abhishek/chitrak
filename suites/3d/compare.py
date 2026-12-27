"""How far chitrak's 3D pictures are from Blender's.

python suites/3d/compare.py [--quality final]

Draws the 6 approved scenes at the moments of the approved EEVEE previews
(suites/previews/3d) and of the exact Cycles pictures made in M0
(out/bench/CYCLES/1024, 1024 samples). Blender counts frames from 1, chitrak from 0. Prints the
mean FLIP difference twice: as the pictures are, and with Blender's background
colour behind chitrak's 3D, because Blender changes that colour and chitrak
keeps it exact. Writes the pictures and sheet.jpg to out/3d/compare.
"""
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "out/3d/compare"
RELEASE = ROOT / "target/release"
QUALITY = sys.argv[sys.argv.index("--quality") + 1] if "--quality" in sys.argv else "final"


def render(scene, frame, size, clear):
    text = scene.read_text(encoding="utf-8").replace("../../assets", "../../../suites/assets")
    if clear:
        text = "\n".join("background transparent" if l.startswith("background") else l for l in text.split("\n"))
    kind = "clear" if clear else "full"
    file = OUT / f"{scene.stem}-{kind}.scene"
    file.write_text(text, encoding="utf-8")
    out = OUT / f"{scene.stem}-{frame:03}-{size[0]}-{kind}.png"
    run = [RELEASE / "chitrak.exe", "render", file, "--allow-dir", ROOT / "suites", "--frame", str(frame)]
    run += ["--size", f"{size[0]}x{size[1]}", "--quality", QUALITY, "-o", out]
    done = subprocess.run(run, capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return out


def flip(pairs):
    run = [RELEASE / "suite-tools.exe", *(str(p) for pair in pairs for p in pair)]
    done = subprocess.run(run, capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return [float(v) for v in done.stdout.split()]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    jobs = []
    for scene in sorted((ROOT / "suites/3d/scenes").glob("*.scene")):
        previews = [(ROOT / f"suites/previews/3d/{scene.stem}-{f:03}.png", f) for f in (20, 200)]
        exact = ROOT / f"out/bench/CYCLES/1024/{scene.stem}-100.png"
        for blender, frame in previews + [(exact, 100)] * exact.exists():
            theirs = Image.open(blender).convert("RGB")
            full = render(scene, frame - 1, theirs.size, False)
            clear = np.asarray(Image.open(render(scene, frame - 1, theirs.size, True)).convert("RGBA")).astype(float)
            a, t = clear[..., 3:] / 255, np.asarray(theirs).astype(float)
            empty = a[..., 0] == 0
            behind = np.median(t[empty], axis=0) if empty.sum() > 100 else np.zeros(3)
            same = OUT / f"{scene.stem}-{frame:03}-{theirs.size[0]}-same.png"
            Image.fromarray((clear[..., :3] * a + behind * (1 - a)).round().astype(np.uint8)).save(same)
            plain = OUT / f"{scene.stem}-{frame:03}-{theirs.size[0]}-blender.png"
            theirs.save(plain)
            solid = a[..., 0] == 1
            light = [float(np.asarray(Image.open(same)).astype(float)[solid].mean()), float(t[solid].mean())]
            jobs.append((scene.stem, "Cycles" if blender == exact else "preview", frame, full, same, plain, light))
    strict = flip([(j[5], j[3]) for j in jobs])
    equal = flip([(j[5], j[4]) for j in jobs])
    rows = []
    for j, s, e in zip(jobs, strict, equal):
        rows.append({"scene": j[0], "against": j[1], "frame": j[2], "flip": round(s, 4), "flip_same_background": round(e, 4), "brightness": [round(v, 1) for v in j[6]]})
        print(f"{j[0]:24}{j[1]:8}{j[2]:4}  as is {s:.4f}  same background {e:.4f}  brightness {j[6][0]:.1f} / {j[6][1]:.1f}")
    for kind in ("preview", "Cycles"):
        found = [r["flip_same_background"] for r in rows if r["against"] == kind]
        if found:
            print(f"mean against {kind}: {np.mean(found):.4f}")
    # The yardstick: how far Blender's own fast renderer is from its exact one.
    both = [(j[0], j[5], ROOT / f"out/bench/EEVEE/64/{j[0]}-{j[2]:03}.png") for j in jobs if j[1] == "Cycles"]
    both = [b for b in both if b[2].exists()]
    if both:
        found = flip([(b[1], b[2]) for b in both])
        for b, v in zip(both, found):
            rows.append({"scene": b[0], "against": "EEVEE to Cycles", "flip": round(v, 4)})
            print(f"{b[0]:24}EEVEE to Cycles {v:.4f}")
        print(f"mean EEVEE to Cycles: {np.mean(found):.4f}")
    (OUT / "result.json").write_text(json.dumps(rows, indent=1), encoding="utf-8")
    w, h = 640, 360
    for kind in ("preview", "Cycles"):
        found = [j for j in jobs if j[1] == kind]
        sheet = Image.new("RGB", (w * 3 + 8, (h + 4) * len(found)))
        for y, j in enumerate(found):
            a, b = (Image.open(p).convert("RGB").resize((w, h), Image.LANCZOS) for p in (j[5], j[4]))
            gap = np.abs(np.asarray(a).astype(int) - np.asarray(b).astype(int)) * 4
            for x, p in enumerate((a, b, Image.fromarray(gap.clip(0, 255).astype(np.uint8)))):
                sheet.paste(p, (x * (w + 4), y * (h + 4)))
        sheet.save(OUT / f"sheet-{kind}.jpg", quality=92)


main()
