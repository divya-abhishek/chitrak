"""Guards the approved scenes. The owner approved them on 2026-12-27.

python suites/lock.py           fails if an approved file has changed
python suites/lock.py --write   records new checksums: only after the owner approves a change
"""
import hashlib
import json
import pathlib
import sys

HERE = pathlib.Path(__file__).parent
FILES = [
    "assets.json", "2d/data.json", "2d/make_data.py", "2d/remotion/src/clips.tsx", "2d/remotion/src/kit.tsx",
    "2d/remotion/src/index.tsx", "3d/scenes.json", "3d/make_hall.py", "parity/scenes.json",
]
# Line endings are ignored, because Git may change them.
now = {f: hashlib.sha256((HERE / f).read_bytes().replace(b"\r\n", b"\n")).hexdigest() for f in FILES}
made = sorted((HERE / "assets/images").glob("*")) + [HERE / "assets/models/hall.glb"]
now |= {f"assets/{p.parent.name}/{p.name}": hashlib.sha256(p.read_bytes()).hexdigest() for p in made if p.exists()}
path = HERE / "lock.json"
if "--write" in sys.argv:
    path.write_text(json.dumps(now, indent=1) + "\n", encoding="utf-8", newline="\n")
old = json.loads(path.read_text(encoding="utf-8"))
changed = [f for f in old if old[f] != now.get(f)]
if changed:
    sys.exit(f"approved test scenes changed or missing: {changed}")
print(f"{len(old)} approved files are unchanged")
