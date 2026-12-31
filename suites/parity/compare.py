"""How alike the devices of this computer draw the parity scenes (target G6).

python suites/parity/compare.py [DEVICE...]

Draws all 14 scenes on every device, 960x540, at the quality and moment in
scenes.json, and prints the mean FLIP difference of every pair. The 6 flat scenes (p01 to
p06) are drawn by the processor whatever the device. Pictures go to out/m2/parity.
"""
import itertools
import json
import subprocess
import sys
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "out/m2/parity"
RELEASE = ROOT / "target/release"
DEVICES = sys.argv[1:] or ["NVIDIA", "Intel", "cpu"]
LIMIT = 0.02

OUT.mkdir(parents=True, exist_ok=True)
scenes = [s for s in json.loads((ROOT / "suites/parity/scenes.json").read_text(encoding="utf-8"))["scenes"]
          if (ROOT / f"suites/parity/scenes/{s['name']}.scene").exists()]


def draw(scene, device):
    out = OUT / f"{scene['name']}-{device}.png"
    run = [RELEASE / "chitrak.exe", "render", ROOT / f"suites/parity/scenes/{scene['name']}.scene",
           "--allow-dir", ROOT / "suites", "--device", device, "--quality", scene["quality"],
           "--frame", str(round(Fraction(scene["time"]) * 30)), "-o", out]
    done = subprocess.run(run, capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return out


# One device after another, so that none of them is busy twice.
pictures = {(s["name"], d): draw(s, d) for d in DEVICES for s in scenes}
pairs = [(s["name"], a, b) for s in scenes for a, b in itertools.combinations(DEVICES, 2)]
run = [RELEASE / "suite-tools.exe", *(str(pictures[n, d]) for n, a, b in pairs for d in (a, b))]
done = subprocess.run(run, capture_output=True, text=True)
assert done.returncode == 0, done.stderr
worst = 0
for (name, a, b), flip in zip(pairs, map(float, done.stdout.split())):
    worst = max(worst, flip)
    print(f"{name:24}{a:>8} {b:8}{flip:.4f}{'' if flip <= LIMIT else '  over the limit'}")
print(f"worst {worst:.4f}, limit {LIMIT}")
sys.exit(worst > LIMIT)
