"""Times chitrak and Remotion side by side on the 12 clips (target G3).

Timer: process start to finished 1080p30 H.264 file, for both. The two take
turns, five runs each after one untimed run each, so anything else the computer
does affects both. Remotion uses its fastest setting for each clip, found by
the sweep in remotion.py, and its project is bundled before timing.
Results are saved after every clip, so it can be restarted.
"""
import statistics
import subprocess

from common import ROOT, WORK, cool, load, machine, save, summary, timed
from remotion import BUNDLE, CLI, CLIPS, HOME, NVENC, X264, render

FILE = "versus-remotion-a.json"
CHITRAK = ROOT / "target/release/chitrak.exe"
SUITES = ROOT / "suites"


def main():
    commit = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    results = load(FILE) or {"tools": ["chitrak " + commit, "Remotion 4.0.551"], "timer": " ".join(__doc__.split("Timer: ")[1].split()), **machine(), "clips": {}}
    settings = load("remotion-a.json")["clips"]
    folder = WORK / "versus"
    folder.mkdir(exist_ok=True)
    seconds, note = timed([*CLI, "bundle", "src/index.tsx", "--public-dir=../../assets", f"--out-dir={BUNDLE}"], HOME)
    assert seconds, note
    for clip in CLIPS:
        if clip in results["clips"]:
            continue
        best = settings[clip]["setting"]
        ours, theirs = folder / f"{clip}-chitrak.mp4", folder / f"{clip}-remotion.mp4"

        def chitrak():
            ours.unlink(missing_ok=True)
            return timed([str(CHITRAK), "render", str(SUITES / f"2d/scenes/{clip}.scene"), "--allow-dir", str(SUITES), "-o", str(ours)])

        def remotion():
            return render(clip, best["gl"], best["workers"], NVENC if best["encoder"] == "nvenc" else X264, theirs)

        runs = {chitrak: [], remotion: []}
        for i in range(6):
            for tool in runs:
                cool()
                seconds, note = tool()
                assert seconds, note
                if i:
                    runs[tool].append(seconds)
        a, b = summary(runs[chitrak]), summary(runs[remotion])
        results["clips"][clip] = {
            "chitrak": {**a, "bytes": ours.stat().st_size},
            "remotion": {**b, "bytes": theirs.stat().st_size, "setting": best},
            "times_faster": round(b["median"] / a["median"], 2),
        }
        results["median_times_faster"] = round(statistics.median(c["times_faster"] for c in results["clips"].values()), 2)
        save(FILE, results)
        print(clip, a["median"], b["median"], results["clips"][clip]["times_faster"], flush=True)


main()
