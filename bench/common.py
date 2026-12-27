"""Shared by the benchmark scripts: timing, cooling down, and saving results."""
import datetime
import json
import pathlib
import platform
import statistics
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
RESULTS = ROOT / "bench" / "results"
WORK = ROOT / "out" / "bench"
WORK.mkdir(parents=True, exist_ok=True)


def gpu(field):
    out = subprocess.run(["nvidia-smi", f"--query-gpu={field}", "--format=csv,noheader,nounits"], capture_output=True, text=True)
    return out.stdout.strip()


def shell(command):
    return subprocess.run(["powershell", "-NoProfile", "-Command", command], capture_output=True, text=True).stdout.strip()


def machine():
    return {
        "machine": "A", "date": datetime.date.today().isoformat(), "os": platform.platform(),
        "cpu": shell("(Get-CimInstance Win32_Processor).Name"), "gpu": gpu("name"), "driver": gpu("driver_version"),
        "power_plan": shell("powercfg /getactivescheme").split("(")[-1].rstrip(")"),
        "plugged_in": shell("(Get-CimInstance -Namespace root/wmi BatteryStatus).PowerOnline") == "True",
    }


START = float(gpu("temperature.gpu"))


def cool():
    """Waits until the GPU is within 5 C of where the session began, for up to 3 minutes."""
    end = time.time() + 180
    while float(gpu("temperature.gpu")) > START + 5 and time.time() < end:
        time.sleep(3)
    quiet()
    return float(gpu("temperature.gpu"))


def quiet():
    """Refuses to measure while another program, such as a game, uses the GPU."""
    end = time.time() + 180
    while True:
        busy = []
        for _ in range(5):
            busy.append(int(gpu("utilization.gpu")))
            time.sleep(0.3)
        if min(busy) < 15:
            return
        if time.time() > end:
            raise SystemExit(f"stopped: another program keeps the GPU at least {min(busy)}% busy")
        time.sleep(5)


def timed(command, cwd=None, limit=1800):
    """Seconds from process start to exit, or an error text."""
    begin = time.perf_counter()
    try:
        done = subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=limit)
    except subprocess.TimeoutExpired:
        return None, f"no result within {limit} s"
    seconds = time.perf_counter() - begin
    if done.returncode:
        return None, (done.stderr or done.stdout)[-600:]
    return seconds, done.stdout


def summary(runs):
    return {"median": round(statistics.median(runs), 3), "min": round(min(runs), 3), "max": round(max(runs), 3), "runs": [round(r, 3) for r in runs]}


def load(name):
    path = RESULTS / name
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}


def save(name, data):
    RESULTS.mkdir(parents=True, exist_ok=True)
    (RESULTS / name).write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8", newline="\n")
