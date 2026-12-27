"""Times Remotion on the 12 clips, each at its fastest setting from a sweep.

Timer: process start to finished 1080p30 H.264 file. The project is bundled
before timing. Results are saved after every clip, so it can be restarted.
"""
import re

from common import ROOT, WORK, cool, machine, save, load, summary, timed

HOME = ROOT / "suites/2d/remotion"
CLI = ["node", "node_modules/@remotion/cli/remotion-cli.js"]
BUNDLE = "node_modules/.bundle"
FILE = "remotion-a.json"
CLIPS = re.findall(r'\["(\d\d-[\w-]+)", \w+, \d+\]', (HOME / "src/clips.tsx").read_text(encoding="utf-8"))
X264 = ["--x264-preset=ultrafast", "--hardware-acceleration=disable"]
NVENC = ["--hardware-acceleration=required"]


def render(clip, gl, workers, encoder, out=WORK / "remotion.mp4"):
    out.unlink(missing_ok=True)
    graphics = [f"--gl={gl}"] if gl != "default" else []
    command = [*CLI, "render", BUNDLE, f"clip-{clip}", str(out), f"--concurrency={workers}", "--video-bitrate=12M", "--muted", "--overwrite", "--log=error", *graphics, *encoder]
    return timed(command, HOME)


def main():
    results = load(FILE) or {"tool": "Remotion 4.0.551", "timer": __doc__.split("Timer: ")[1].split("\n\n")[0], **machine(), "clips": {}}
    seconds, note = timed([*CLI, "bundle", "src/index.tsx", "--public-dir=../../assets", f"--out-dir={BUNDLE}"], HOME)
    assert seconds, note
    for clip in CLIPS:
        if clip in results["clips"]:
            continue
        sweep = []

        def attempt(gl, workers, name, encoder):
            seconds, note = render(clip, gl, workers, encoder)
            sweep.append({"gl": gl, "workers": workers, "encoder": name, "seconds": seconds and round(seconds, 3), **({} if seconds else {"error": note})})

        # The long clip repeats what the short ones do, so it gets the two likeliest settings.
        options = [("angle", 8), ("angle", 12)] if clip.startswith("12") else [(g, w) for g in ("default", "angle") for w in (6, 12)]
        for gl, workers in options:
            attempt(gl, workers, "x264 ultrafast", X264)
        best = min((s for s in sweep if s["seconds"]), key=lambda s: s["seconds"])
        attempt(best["gl"], best["workers"], "nvenc", NVENC)
        best = min((s for s in sweep if s["seconds"]), key=lambda s: s["seconds"])
        runs = []
        for _ in range(5):
            cool()
            seconds, note = render(clip, best["gl"], best["workers"], NVENC if best["encoder"] == "nvenc" else X264)
            assert seconds, note
            runs.append(seconds)
        results["clips"][clip] = {**summary(runs), "setting": {k: best[k] for k in ("gl", "workers", "encoder")}, "sweep": sweep}
        save(FILE, results)
        print(clip, results["clips"][clip]["median"], best["gl"], best["workers"], best["encoder"], flush=True)


if __name__ == "__main__":
    main()
