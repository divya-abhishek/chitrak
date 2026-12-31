"""Times chitrak without a graphics card (target G11 on machine D).

python bench/limits.py [RUNS]

Draws every approved 3D scene as one 1920x1080 Draft picture (limit 30 s up to
500,000 triangles, 40 s for the chess set with 1.5 million), and every 5-second flat clip at 1920x1080 (limit 60 s), with --device cpu. Every run is a new
process. Results go to bench/results/chitrak-limits.json.
"""
import json
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUNS = int(sys.argv[1]) if len(sys.argv) > 1 else 5
CLIPS = ("01", "04", "05", "07", "09", "10")

(ROOT / "out/m2").mkdir(parents=True, exist_ok=True)
jobs = [(s, 40 if s.stem == "4-chess-set" else 30, ["--quality", "draft", "--frame", "99"], "png") for s in sorted((ROOT / "suites/3d/scenes").glob("*.scene"))]
jobs += [(s, 60, [], "mp4") for s in sorted((ROOT / "suites/2d/scenes").glob("*.scene")) if s.name[:2] in CLIPS]
results = []
for scene, limit, more, kind in jobs:
    out = ROOT / f"out/m2/limit.{kind}"
    run = [ROOT / "target/release/chitrak.exe", "render", scene, "--allow-dir", ROOT / "suites",
           "--device", "cpu", "--size", "1920x1080", *more, "-o", out]
    times = []
    for _ in range(RUNS):
        start = time.perf_counter()
        done = subprocess.run(run, capture_output=True, text=True)
        times.append(round(time.perf_counter() - start, 2))
        assert done.returncode == 0, done.stderr
    middle = statistics.median(times)
    results.append({"scene": scene.stem, "limit_s": limit, "median_s": middle, "min_s": min(times), "max_s": max(times), "runs": times})
    print(f"{scene.stem:24}{middle:7.2f} s ({min(times):.2f} to {max(times):.2f}), limit {limit}{'' if middle <= limit else '  OVER'}", flush=True)
(ROOT / "bench/results/chitrak-limits.json").write_text(json.dumps({"machine": "A as D: i7-10750H, no graphics card used", "results": results}, indent=1) + "\n", encoding="utf-8")
