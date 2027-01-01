"""Checks the guide as a reader follows it: runs its commands, opens its links, compares its pictures and numbers.

python docs/build.py            checks everything, changes nothing
python docs/build.py --write    also renews the pictures and the tables of numbers
python docs/build.py help.md    only some pages

Marks in the pages, as comments before a block:
  file: NAME            the block is saved under this name
  not tested here: WHY  the block is left out
  stays open            the command runs until it is closed
  fails                 the command must fail
  says                  the last command must have said this
  picture: NAME from SCENE, frame N[, 640x360][, name=value ...]    a comma in a value is written \\,
  numbers: TABLE ... end    made from bench/results
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image

DOCS = Path(__file__).resolve().parent
ROOT = DOCS.parent
EXE = ROOT / "target/package/release/chitrak.exe"
WRITE = "--write" in sys.argv
wrong = []


def say(page, line, what):
    wrong.append(f"{page.name}:{line}: {what}")
    print("WRONG", wrong[-1])


def table(which):
    d = json.loads((ROOT / "bench/results/versus-remotion-a.json").read_text("utf8"))
    clips, out = d["clips"], []
    title = lambda c: c[3:].replace("-", " ").capitalize()
    mb = lambda t: f"{t['bytes'] / 1e6:.1f}"
    time = lambda t: f"{t['median']:.1f} s ({t['min']:.1f} to {t['max']:.1f})" if which == "speed" else f"{t['median']:.1f} s"
    ours, theirs = [[c[n] for c in clips.values()] for n in ("chitrak", "remotion")]
    where = (f"{d['tools'][1]}, chitrak at commit {d['tools'][0].split()[1]}; {d['date']}; Windows 11, "
             f"{d['cpu'].split(' CPU')[0].replace('(R)', '').replace('(TM)', '')}, {d['gpu']}, driver {d['driver']}, plugged in.")
    if which == "quality":
        out += ["| Video | chitrak PSNR | Remotion PSNR | chitrak FLIP | Remotion FLIP |", "|---|---|---|---|---|"]
        for name, c in clips.items():
            a, b = c["chitrak"], c["remotion"]
            out.append(f"| {title(name)} | {a['psnr_db']} | {b['psnr_db']} | {a['flip']:.3f} | {b['flip']:.3f} |")
        better = [sum(f(a, b) for a, b in zip(ours, theirs)) for f in
                  (lambda a, b: a["psnr_db"] > b["psnr_db"], lambda a, b: a["flip"] < b["flip"])]
        return out + ["", f"chitrak is better by PSNR in {better[0]} of {len(clips)} videos, and by FLIP in {better[1]}."]
    larger = [title(n).lower() for n, c in clips.items() if c["chitrak"]["bytes"] > c["remotion"]["bytes"]]
    factor = [c["times_faster"] for c in clips.values()]
    out += [f"**chitrak was {d['median_times_faster']:.1f} times faster** in the middle of the {len(clips)} videos, "
            f"from {min(factor):.1f} to {max(factor):.1f} times. Its file was larger for: {', '.join(larger)}.", "",
            "| Video | chitrak | Remotion | Times faster | chitrak file | Remotion file |", "|---|---|---|---|---|---|"]
    for name, c in clips.items():
        a, b = c["chitrak"], c["remotion"]
        out.append(f"| {title(name)} | {time(a)} | {time(b)} | {c['times_faster']:.1f} | {mb(a)} MB | {mb(b)} MB |")
    return out + ["", where]


def anchors(page):
    heads = re.findall(r"(?m)^#+ (.+)$", re.sub(r"(?s)```.*?```", "", page.read_text("utf8")))
    return {re.sub(r"[^\w\- ]", "", h.lower()).replace(" ", "-") for h in heads}


def links(page, text):
    for n, line in enumerate(text.splitlines(), 1):
        for picture, words, to in re.findall(r"(!?)\[(.*?)\]\((.+?)\)", line):
            if picture and len(words) < 15:
                say(page, n, f"{to} needs a description")
            if to.startswith("http"):
                continue
            name, _, part = to.partition("#")
            file = page.parent / name if name else page
            if not file.exists():
                say(page, n, f"{to} does not exist")
            elif part and part not in anchors(file):
                say(page, n, f"{to} has no such heading")


def picture(page, n, what, folder, env):
    what, *options = [w.strip().replace("\0", ",") for w in what.replace("\\,", "\0").split(",")]
    name, scene = what.split(" from ")
    command = [str(EXE), "render", scene, "-o", f"{name}.png", "--quality", "final"]
    for o in options:
        command += ["--frame", o.split()[1]] if o.startswith("frame ") else ["--set", o] if "=" in o else ["--size", o]
    r = subprocess.run(command, cwd=folder, env=env, capture_output=True, text=True, encoding="utf8")
    if r.returncode:
        return say(page, n, r.stderr)
    new, kept = folder / f"{name}.png", DOCS / f"pictures/{name}.png"
    if WRITE:
        shutil.copy(new, kept)
    if not kept.exists():
        return say(page, n, f"{kept.name} is missing: run with --write")
    a, b = [np.asarray(Image.open(f).convert("RGB"), int) for f in (new, kept)]
    # Another graphics card may differ a little.
    if a.shape != b.shape or np.abs(a - b).mean() > 0.5:
        say(page, n, f"{kept.name} is out of date: run with --write")


def follow(page, text, folder):
    """Does what the page says, in an empty folder."""
    env = os.environ | {"PATH": f"{EXE.parent};{os.environ['PATH']}"}
    marks, said, runs = [], "", 0
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i]
        i += 1
        if m := re.fullmatch(r"<!-- (.+?) -->", line):
            if m[1].startswith("picture: "):
                picture(page, i, m[1][9:], folder, env)
            else:
                marks.append(m[1])
            continue
        if not line.startswith("```"):
            if line.strip():
                marks = []
            continue
        start, block = i, []
        while lines[i] != "```":
            block.append(lines[i])
            i += 1
        i += 1
        mark, marks = marks[-1] if marks else "", []
        if mark.startswith("not tested here: "):
            continue
        if mark.startswith("file: "):
            (folder / mark[6:]).write_text("\n".join(block) + "\n", "utf8")
        elif mark == "says":
            for b in block:
                if b.strip() not in said:
                    say(page, start, f"the program does not say: {b.strip()}")
        elif line != "```powershell":
            say(page, start, "this block has no mark")
        elif mark == "stays open":
            p = subprocess.Popen([str(EXE), *block[0].split()[1:], "--no-open"], cwd=folder, stdout=subprocess.PIPE, text=True)
            heard = p.stdout.readline() + p.stdout.readline()
            p.kill()
            runs += 1
            if "http://127.0.0.1" not in heard:
                say(page, start, f"does not open: {heard}")
        else:
            script = "$ErrorActionPreference = 'Stop'\n" + "".join(f"{b}\nif ($LASTEXITCODE) {{ exit 9 }}\n" for b in block)
            script += "'at:' + (Get-Location).Path"
            r = subprocess.run(["powershell", "-NoProfile", "-Command", script], cwd=folder, env=env, capture_output=True, text=True, encoding="utf8")
            said = r.stdout + r.stderr
            runs += len(block)
            if (r.returncode != 0) != (mark == "fails"):
                say(page, start, f"{block}: {said}")
            if m := re.search(r"(?m)^at:(.+)$", said):
                folder = Path(m[1].strip())
    return runs


def main():
    chosen = [a for a in sys.argv[1:] if a.endswith(".md")]
    pages = [p for p in [*(ROOT / f"{n}.md" for n in ("README", "CONTRIBUTING", "SECURITY", "CODE_OF_CONDUCT", "CHANGELOG", "THIRD_PARTY")),
                         *sorted(DOCS.glob("*.md"))] if not chosen or p.name in chosen]
    for page in pages:
        text = page.read_text("utf8")
        new = re.sub(r"(?s)(<!-- numbers: (\w+) -->\n).*?(<!-- end -->)",
                     lambda m: m[1] + "\n" + "\n".join(table(m[2])) + "\n\n" + m[3], text)
        if new != text:
            if WRITE:
                page.write_text(new, "utf8", newline="\n")
                text = new
            else:
                say(page, 1, "the numbers differ from bench/results: run with --write")
        runs = 0
        if not page.name.startswith("language"):  # Tested by crates/chitrak-scene.
            with tempfile.TemporaryDirectory(prefix="chitrak guide ", ignore_cleanup_errors=True) as folder:
                runs = follow(page, text, Path(folder))
        links(page, text)
        print(f"{page.name}: {runs} commands, {len(text.split())} words")
    print("The guide is right." if not wrong else f"{len(wrong)} mistakes")
    sys.exit(bool(wrong))


main()
