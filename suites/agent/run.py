"""Lets Claude make the 20 scenes of tasks.py with chitrak's tools only, and judges them (G8).

python suites/agent/run.py --samples           judges the sample solutions, and an empty scene: no Claude
python suites/agent/run.py [TASK ...]          runs tasks that have no result yet; without names, all
   --model claude-sonnet-5-6   --at-once 4     Needs a signed-in Claude Code: `claude auth login`

An attempt is one scene that the assistant saves with the tool `check`. What it learns in between comes only from
chitrak's tools, never from our assertions. "By attempt 3" judges the third scene, or the last one if there were
fewer. Each task runs once; nothing is repeated until it passes. Results: out/g8/MODEL.
"""
import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
from PIL import Image

from tasks import BROKEN, TASKS

ROOT = Path(__file__).resolve().parents[2]
EXE = ROOT / "target/package/release/chitrak.exe"
SHARED = ROOT / "crates/chitrak/templates/shared"
ASSETS = ROOT / "suites/assets"
SAMPLES = Path(__file__).resolve().parent / "samples"
FILES = {"NotoSansDevanagari.ttf": ASSETS / "fonts", "Fox.glb": ASSETS / "models"}
TITLE = ROOT / "crates/chitrak/templates/title-card/project.scene"
TOOLS = [f"mcp__chitrak__{t}" for t in ("reference", "check", "render", "inspect")]


def fill(folder, name):
    folder.mkdir(parents=True, exist_ok=True)
    for f in TASKS[name][1]:
        shutil.copy(FILES.get(f, SHARED) / f, folder)
    if name == "repair":
        (folder / "repair.scene").write_text(BROKEN, "utf8", newline="\n")
    if name == "change":
        shutil.copy(TITLE, folder / "change.scene")


class Scene:
    def __init__(self, folder, name, text):
        self.folder, self.text, self.original, self.seen = folder, text, TITLE.read_text("utf8"), {}
        self.file = folder / f"{name}.scene"
        self.file.write_text(text, "utf8", newline="\n")
        said = self.run("check", self.file)
        assert said["ok"], "check: " + "; ".join(f"line {e['line']}: {e['message']}" for e in said["errors"])
        self.info = self.run("inspect", self.file)
        self.fps = self.info["fps"][0] / self.info["fps"][1]
        self.seconds = self.info["frames"] / self.fps

    def run(self, *args):
        r = subprocess.run([EXE, *args, "--json"], cwd=self.folder, capture_output=True, encoding="utf8")
        return json.loads(r.stdout)

    def words(self):
        strings = re.findall(r'"((?:[^"\\]|\\.)*)"', re.sub(r"(?m)^\s*//.*$", "", self.text))
        return " ".join(s.replace("\\n", " ").replace("\\", "") for s in strings)

    def has(self, words):
        return words.lower() in " ".join(self.words().split()).lower()

    def at(self, seconds, file=None, **values):
        frame = min(round(seconds * self.fps), self.info["frames"] - 1)
        file = file or self.file
        key = (file.name, frame, *values.items())
        if key not in self.seen:
            w, h = self.info["size"]
            k = 960 / max(w, h)
            out = self.folder / "judge"  # A folder keeps the opacity.
            more = [x for n, v in values.items() for x in ("--set", f"{n}={v}")]
            said = self.run("render", file, "-o", out, "--frames", f"{frame}-{frame}", "--quality", "draft",
                            "--size", f"{round(w * k)}x{round(h * k)}", *more)
            assert said.get("output"), said
            self.seen[key] = np.asarray(Image.open(out / f"frame-{frame:05}.png").convert("RGBA"))
            shutil.rmtree(out)
        return self.seen[key]

    def letters(self, seconds, **values):
        """Where the texts are: what changes when they are left out."""
        kept, skip = [], None
        for line in self.text.splitlines():
            deep = len(line) - len(line.lstrip())
            if skip is not None and line.strip() and deep > skip:
                continue
            skip = deep if re.match(r'\s*([\w-]+\s*=\s*)?text\s', line) else None
            # Something has to stay in a group.
            kept.append(line if skip is None else " " * deep + "box size 1x1 fill #000000 opacity 0")
        file = self.folder / "without.scene"
        file.write_text("\n".join(kept) + "\n", "utf8")
        a, b = self.at(seconds, **values), self.at(seconds, file, **values)
        return np.abs(a.astype(int) - b.astype(int)).max(-1) > 24

    def photo(self, name):
        return np.asarray(Image.open(self.folder / name).convert("RGB").resize((960, 540)))


def judge(name, text):
    """None when the scene is valid, otherwise why not."""
    with tempfile.TemporaryDirectory(prefix="chitrak g8 ", ignore_cleanup_errors=True) as folder:
        fill(Path(folder), name)
        try:
            TASKS[name][2](Scene(Path(folder), name, text))
        except AssertionError as e:
            return str(e) or "an assertion failed"


def ask(name, model, home):
    words, files, _ = TASKS[name]
    folder = home / name
    shutil.rmtree(folder, ignore_errors=True)
    work = folder / "work"
    fill(work, name)
    there = f"Files in the folder that you can use: {', '.join(files)}. " if files else ""
    prompt = (f"{words}\n\n{there}Save the scene as {name}.scene, look at the result, and correct it until it fits the description. "
              "Do not make the final video, I will do that.")
    config = {"mcpServers": {"chitrak": {"command": str(EXE), "args": ["mcp", "--root", str(work)]}}}
    (folder / "mcp.json").write_text(json.dumps(config), "utf8")
    claude = os.environ.get("CLAUDE_CODE_EXECPATH") or shutil.which("claude")
    # Not as a part of the session that starts this test.
    env = {k: v for k, v in os.environ.items() if not k.startswith("CLAUDE")}
    command = [claude, "-p", prompt, "--model", model, "--output-format", "stream-json", "--verbose", "--tools", "",
               "--strict-mcp-config", "--mcp-config", str(folder / "mcp.json"), "--allowedTools", ",".join(TOOLS),
               "--setting-sources", "", "--no-session-persistence", "--disable-slash-commands"]
    start = time.time()
    try:
        r = subprocess.run(command, cwd=folder, env=env, stdin=subprocess.DEVNULL, capture_output=True, encoding="utf8", timeout=900)
        log = r.stdout
    except subprocess.TimeoutExpired as e:
        log = (e.stdout or b"").decode("utf8", "replace")
    (folder / "log.jsonl").write_text(log, "utf8")
    events = [json.loads(line) for line in log.splitlines() if line.startswith("{")]
    end = next((e for e in events if e["type"] == "result"), {})
    if end.get("is_error"):
        # Not the assistant's fault, so it is no result: a limit of the plan, or not signed in.
        return {"task": name, "stopped": end.get("result") or end.get("subtype")}
    uses = [c for e in events if e["type"] == "assistant" for c in e["message"]["content"] if c["type"] == "tool_use"]
    scenes = [u["input"]["text"] for u in uses if u["name"] == "mcp__chitrak__check" and u["input"].get("text")]
    for i, s in enumerate(scenes, 1):
        (folder / f"attempt-{i}.scene").write_text(s, "utf8", newline="\n")
    faults = [judge(name, s) for s in scenes[:3]]
    done = {"task": name, "attempts": len(scenes), "faults": faults,
            "first": bool(faults) and faults[0] is None, "third": bool(faults) and faults[-1] is None,
            "last": bool(scenes) and judge(name, scenes[-1]) is None,
            "calls": [u["name"].split("__")[-1] for u in uses], "seconds": round(time.time() - start),
            "turns": end.get("num_turns"), "usage": {k: v for k, v in end.get("usage", {}).items() if k.endswith("tokens")},
            "worth_usd": end.get("total_cost_usd"), "finished": bool(end), "says": end.get("result")}
    (folder / "result.json").write_text(json.dumps(done, indent=1, ensure_ascii=False), "utf8")
    return done


def samples():
    wrong = 0
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        good = {n: pool.submit(judge, n, (SAMPLES / f"{n}.scene").read_text("utf8")) for n in TASKS}
        empty = 'size 1920x1080  fps 30  length 5s\nbackground #101418\nbox size 9x9 fill #FF5A00\n'
        bad = {n: pool.submit(judge, n, empty) for n in TASKS}
    for n in TASKS:
        ok = good[n].result() is None and bad[n].result() is not None
        wrong += not ok
        print(f"{'ok   ' if ok else 'WRONG'} {n}: {good[n].result() or 'sample accepted'}; empty scene {'refused' if bad[n].result() else 'ACCEPTED'}")
    sys.exit(bool(wrong))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("tasks", nargs="*")
    p.add_argument("--samples", action="store_true")
    p.add_argument("--model", default="claude-sonnet-5-6")
    p.add_argument("--out", help="another name for the results, such as after-a-fix")
    p.add_argument("--at-once", type=int, default=4)
    a = p.parse_args()
    if a.samples:
        samples()
    home = ROOT / "out/g8" / (a.out or a.model)
    todo = [n for n in a.tasks or TASKS if not (home / n / "result.json").exists()]
    with concurrent.futures.ThreadPoolExecutor(a.at_once) as pool:
        for job in concurrent.futures.as_completed([pool.submit(ask, n, a.model, home) for n in todo]):
            d = job.result()
            if "stopped" in d:
                print(f"{d['task']}: STOPPED, no result: {d['stopped']}", flush=True)
                continue
            print(f"{d['task']}: attempt 1 {'valid' if d['first'] else 'no'}, by 3 {'valid' if d['third'] else 'no'}, {d['attempts']} scenes, "
                  f"{d['seconds']} s, {d['faults']}", flush=True)
    done = [json.loads((home / n / "result.json").read_text("utf8")) for n in TASKS if (home / n / "result.json").exists()]
    if done:
        print(f"{a.model}: {len(done)} of {len(TASKS)} tasks; valid on attempt 1: {sum(d['first'] for d in done)}; "
              f"by attempt 3: {sum(d['third'] for d in done)}; worth {sum(d['worth_usd'] or 0 for d in done):.2f} USD at API prices")


main()
