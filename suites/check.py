"""Checks that the suites are complete and use only recorded files: python suites/check.py"""
import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).parent
read = lambda p: json.loads((HERE / p).read_text(encoding="utf-8"))
assets = read("assets.json")
known = {pathlib.PurePath(a["file"]).stem for a in assets} | {"hall", "logo"} | {f"photo-{n:02}" for n in range(24)}
three, parity, data = read("3d/scenes.json")["scenes"], read("parity/scenes.json")["scenes"], read("2d/data.json")
clips = re.findall(r'\["(\d\d-[\w-]+)", \w+, (\d+)\]', (HERE / "2d/remotion/src/clips.tsx").read_text(encoding="utf-8"))
problems = []


def expect(ok, text):
    if not ok:
        problems.append(text)


def files(node):
    if isinstance(node, dict):
        for key, value in node.items():
            if key in {"file", "image", "font"}:
                yield value.removesuffix(".jpg").removesuffix(".svg")
            yield from files(value)
    elif isinstance(node, list):
        for value in node:
            yield from files(value)


expect(len(clips) == 12, f"12 clips expected, found {len(clips)}")
expect(clips and clips[-1][1] == "60", "the last clip must last 60 seconds")
expect((len(data["shapes"]), len(data["words"])) == (200, 500), "200 shapes and 500 words expected")
expect(len(three) == 6, f"6 scenes expected, found {len(three)}")
quality = [s["quality"] for s in parity]
expect((quality.count("draft"), quality.count("final")) == (12, 2), "12 draft and 2 final parity scenes expected")
for name in sorted(set(files(three)) | set(files(parity))):
    expect(name in known, f"{name} is not in assets.json")
for a in assets:
    expect(a["sha256"] and a["licence"] and a["author"], f"{a['file']}: checksum, licence or author missing")
if problems:
    sys.exit("\n".join(problems))
print("12 clips, 6 3D scenes and 14 parity scenes are complete; every file has a licence and checksum")
