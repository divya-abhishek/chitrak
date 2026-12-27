"""Times Blender on the six 3D scenes at equal error (rule 7.4 of the brief).

python bench/blender.py EEVEE    video of 240 frames, five runs
python bench/blender.py CYCLES   still of frame 100, five runs, OptiX

For each scene: render the engine's own 1,024-sample reference, find the lowest
sample count whose mean FLIP is at most 0.03, then time that count. EEVEE uses
the mean of frames 1, 100 and 200; Cycles uses frame 100. No denoiser.
"""
import json
import re
import subprocess
import sys

from common import ROOT, WORK, cool, load, machine, save, summary, timed

BLENDER = "C:/dev/rivals/blender-5.3.1/blender.exe"
FLIP = ROOT / "target/release/suite-tools.exe"
ENGINE = sys.argv[1]
FILE = f"{ENGINE.lower()}-a.json"
FRAMES = "1,100,200" if ENGINE == "EEVEE" else "100"
SCENES = [s["name"] for s in json.loads((ROOT / "suites/3d/scenes.json").read_text(encoding="utf-8"))["scenes"]]


def render(scene, samples, *more):
    out = WORK / ENGINE / str(samples)
    out.mkdir(parents=True, exist_ok=True)
    seconds, text = timed([BLENDER, "-b", "--factory-startup", "-P", str(ROOT / "suites/3d/blender_scene.py"), "--python-exit-code", "1", "--", scene, str(out), "--engine", ENGINE, "--samples", str(samples), *more])
    assert seconds, text
    return seconds, text, [out / f"{scene}-{int(f):03}.png" for f in FRAMES.split(",")]


def main():
    results = load(FILE) or {"tool": f"Blender 5.3.1 {ENGINE}", "timer": "process start to finished file; render_only leaves out starting Blender and loading the scene", **machine(), "scenes": {}}
    for scene in SCENES:
        if scene in results["scenes"]:
            continue
        cool()
        _, _, reference = render(scene, 1024, "--frames", FRAMES)
        errors, samples = {}, None
        for n in (1, 2, 4, 8, 16, 32, 64, 128, 256, 512):
            cool()
            _, _, pictures = render(scene, n, "--frames", FRAMES)
            pairs = [str(p) for a, b in zip(reference, pictures) for p in (a, b)]
            out = subprocess.run([str(FLIP), *pairs], capture_output=True, text=True, check=True).stdout.split()
            errors[n] = round(sum(map(float, out)) / len(out), 5)
            if samples is None and errors[n] <= 0.03:
                samples = n
            if samples and ENGINE == "EEVEE":
                break  # bench/errors.py records the rest
        assert samples, f"{scene}: 512 samples are not enough: {errors}"
        runs, inner = [], []
        for _ in range(5):
            cool()
            seconds, text, _ = render(scene, samples, *(["--video"] if ENGINE == "EEVEE" else ["--frames", FRAMES]))
            runs.append(seconds)
            inner.append(float(re.search(r"render seconds ([\d.]+)" if ENGINE == "EEVEE" else r"FRAME \d+ ([\d.]+)", text)[1]))
        results["scenes"][scene] = {"samples": samples, "flip_by_samples": errors, "total": summary(runs), "render_only": summary(inner)}
        save(FILE, results)
        print(scene, samples, "samples", errors[samples], "total", results["scenes"][scene]["total"]["median"], "render", results["scenes"][scene]["render_only"]["median"], flush=True)


main()
