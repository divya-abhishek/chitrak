"""How far each EEVEE sample count is from the 1,024-sample reference.

Uses the references that blender.py left in out/bench/EEVEE/1024. Stills of
frames 1, 100 and 200; the value is the mean FLIP of the three.
"""
import json
import subprocess

from common import ROOT, WORK, cool, save, timed

BLENDER = "C:/dev/rivals/blender-5.3.1/blender.exe"
SCENES = [s["name"] for s in json.loads((ROOT / "suites/3d/scenes.json").read_text(encoding="utf-8"))["scenes"]]
table = {}
for scene in SCENES:
    cool()
    table[scene] = {}
    for n in (1, 2, 4, 8, 16, 32, 64, 128):
        out = WORK / "EEVEE" / str(n)
        out.mkdir(exist_ok=True)
        seconds, text = timed([BLENDER, "-b", "--factory-startup", "-P", str(ROOT / "suites/3d/blender_scene.py"), "--python-exit-code", "1", "--", scene, str(out), "--engine", "EEVEE", "--samples", str(n), "--frames", "1,100,200"])
        assert seconds, text
        pairs = [str(WORK / "EEVEE" / d / f"{scene}-{f:03}.png") for f in (1, 100, 200) for d in ("1024", str(n))]
        flips = subprocess.run([str(ROOT / "target/release/suite-tools.exe"), *pairs], capture_output=True, text=True, check=True).stdout.split()
        table[scene][n] = round(sum(map(float, flips)) / 3, 5)
    print(scene, table[scene], flush=True)
save("eevee-errors-a.json", {"tool": "Blender 5.3.1 EEVEE", "about": __doc__, "mean_flip": table})
