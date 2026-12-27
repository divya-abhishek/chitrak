"""Runs a command while recording the GPU, and stops it if the GPU gets too hot.

python bench/watch.py COMMAND...
Writes out/bench/gpu.csv every 2 seconds, straight to disk, so the last lines
survive if the computer freezes. Stops the command at 84 C.
"""
import os
import subprocess
import sys
import time

from common import WORK, gpu

LIMIT = 84
work = subprocess.Popen(sys.argv[1:])
with open(WORK / "gpu.csv", "a", encoding="utf-8") as log:
    log.write(f"# {time.strftime('%F %T')} {' '.join(sys.argv[1:])}\n")
    while work.poll() is None:
        reading = gpu("temperature.gpu,power.draw,clocks.gr,memory.used,utilization.gpu")
        log.write(f"{time.strftime('%T')}, {reading}\n")
        log.flush()
        os.fsync(log.fileno())
        if reading.split(",")[0].strip().isdigit() and int(reading.split(",")[0]) >= LIMIT:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(work.pid)], capture_output=True)
            sys.exit(f"stopped: the GPU reached {LIMIT} C")
        time.sleep(2)
sys.exit(work.returncode)
