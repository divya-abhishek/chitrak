"""Finds out how far Cycles can go on this computer without trouble.

Renders one still with 4, 16, 64 ... 1,024 samples, and lets the GPU cool down
between steps. Each step is written to disk before it starts, so that after a
freeze out/bench/gentle.log shows which one was running.
"""
import os
import time

from common import ROOT, WORK, cool, timed

BLENDER = "C:/dev/rivals/blender-5.3.1/blender.exe"
OUT = WORK / "gentle"
OUT.mkdir(exist_ok=True)


def note(text):
    with open(WORK / "gentle.log", "a", encoding="utf-8") as log:
        log.write(f"{time.strftime('%F %T')} {text}\n")
        log.flush()
        os.fsync(log.fileno())
    print(text, flush=True)


for samples in (4, 16, 64, 128, 256, 512, 1024):
    note(f"starting {samples} samples at {cool():.0f} C")
    seconds, text = timed([BLENDER, "-b", "--factory-startup", "-P", str(ROOT / "suites/3d/blender_scene.py"), "--python-exit-code", "1", "--", "1-product-turntable", str(OUT), "--engine", "CYCLES", "--samples", str(samples), "--frames", "100"], limit=300)
    if seconds is None:
        note(f"stopped at {samples} samples: {text}")
        raise SystemExit(1)
    note(f"finished {samples} samples in {seconds:.1f} s")
    time.sleep(10)
note("all steps finished")
