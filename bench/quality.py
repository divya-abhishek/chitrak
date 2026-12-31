"""How much picture quality the videos of versus.py lose, for both tools.

python bench/quality.py   after versus.py and `cargo test -p chitrak-draw --test clips`

Takes 2 frames of each of the 12 clips and compares them with the same tool's own
picture before video compression: PSNR in dB (higher is better) and mean FLIP (0 is
identical). Adds the numbers to bench/results/versus-remotion-a.json.
"""
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from PIL import Image

from common import ROOT, WORK, load, save

FILE = "versus-remotion-a.json"
FFMPEG = ROOT / "suites/2d/remotion/node_modules/@remotion/compositor-win32-x64-msvc/ffmpeg.exe"
EXACT = {"chitrak": ROOT / "out/clips", "remotion": ROOT / "suites/previews/2d"}
MATRIX = {"chitrak": "bt709:in_range=tv", "remotion": None}  # remotion: as its files say
SECONDS = {"08-mask-wipe": (1.7, 3.8), "12-sixty-seconds": (15, 42), "09-shadows-blur": (0.9, 3)}
out = WORK / "quality"
out.mkdir(exist_ok=True)


def one(job):
    clip, tool, i = job
    n = round(SECONDS.get(clip, (1, 2.9))[i] * 30)
    seen, exact = out / f"{clip}-{tool}-{i}.png", out / f"{clip}-{tool}-{i}-exact.png"
    how = f"scale=in_color_matrix={MATRIX[tool]}:" if MATRIX[tool] else "scale="
    run = [str(FFMPEG), "-y", "-loglevel", "error", "-i", str(WORK / f"versus/{clip}-{tool}.mp4"),
           "-vf", f"trim=start_frame={n}:end_frame={n + 1},{how}flags=accurate_rnd+full_chroma_int+full_chroma_inp,format=rgb24", "-frames:v", "1", str(seen)]
    subprocess.run(run, check=True, capture_output=True)
    a = Image.open(EXACT[tool] / f"{clip}-{i}.png").convert("RGBA")
    a = Image.alpha_composite(Image.new("RGBA", a.size, "black"), a).convert("RGB")
    a.save(exact)
    d = np.asarray(a, float) - np.asarray(Image.open(seen).convert("RGB"), float)
    psnr = 10 * np.log10(255**2 / max((d**2).mean(), 1e-9))
    flip = subprocess.run([str(ROOT / "target/release/suite-tools.exe"), str(exact), str(seen)], check=True, capture_output=True, text=True)
    return job, psnr, float(flip.stdout)


results = load(FILE)
jobs = [(c, t, i) for c in results["clips"] for t in EXACT for i in (0, 1)]
with ThreadPoolExecutor(6) as pool:
    done = {j: (p, f) for j, p, f in pool.map(one, jobs)}
for clip, r in results["clips"].items():
    for t in EXACT:
        pair = [done[clip, t, i] for i in (0, 1)]
        r[t]["psnr_db"], r[t]["flip"] = (round(sum(v[k] for v in pair) / 2, d) for k, d in ((0, 1), (1, 4)))
    print(f"{clip:18}", *(f"{t} {r[t]['psnr_db']:.1f} dB, FLIP {r[t]['flip']:.4f}, {r[t]['bytes'] / 1e6:.2f} MB" for t in EXACT), sep="  ")
save(FILE, results)
