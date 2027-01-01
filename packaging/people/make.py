"""Makes everything for the people test (G9) in out/people-test. Sends nothing.

python packaging/people/make.py    (needs out/release, the sample models, and Edge)

chitrak-people-test.zip: for the five people. ready/: the same, unpacked, for tests on
this PC, which next-person.cmd starts. Notes for you.pdf: the sheet for whoever watches.
"""
import re
import shutil
import subprocess
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
OUT = ROOT / "out/people-test"
EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
MODELS = {"Avocado": "Microsoft", "Radio": "Microsoft", "Lantern": "sbtron and Frank Galligan"}


def sheet(name, target):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
        subprocess.run([EDGE, "--headless=new", "--disable-gpu", "--no-first-run", f"--user-data-dir={temp}",
                        "--no-pdf-header-footer", f"--print-to-pdf={target}", (HERE / name).as_uri()],
                       check=True, capture_output=True, timeout=60)
    pages = len(re.findall(rb"/Type\s*/Page\b", target.read_bytes()))
    assert pages == 1, f"{name} has {pages} pages"


def main():
    if (OUT / "results").exists():
        raise SystemExit(f"{OUT / 'results'} holds results of the test. Move them away first.")
    shutil.rmtree(OUT, ignore_errors=True)
    ready = OUT / "ready"
    (ready / "Models").mkdir(parents=True)
    newest = max((ROOT / "out/release").glob("chitrak-*-windows-x64.zip"), key=lambda p: p.stat().st_mtime)
    with zipfile.ZipFile(newest) as z:
        z.extractall(ready / "chitrak")
    for name in MODELS:
        source = {"Radio": "BoomBox"}.get(name, name)
        shutil.copyfile(ROOT / f"suites/assets/models/{source}.glb", ready / f"Models/{name}.glb")
    (ready / "Models/ABOUT.txt").write_text(
        "3D models from the glTF Sample Assets of the Khronos Group, free for any use (CC0 1.0).\n"
        + "".join(f"{n}.glb: by {who}\n" for n, who in MODELS.items()), "utf8")
    sheet("task.html", ready / "TASK - read this first.pdf")
    sheet("notes.html", OUT / "Notes for you.pdf")
    # A folder of its own for everyone, so that nobody sees the videos of others.
    (OUT / "next-person.cmd").write_text(
        "@echo off\r\nset n=1\r\n:next\r\nif exist \"%~dp0results\\person-%n%\" (set /a n+=1 & goto next)\r\n"
        "mkdir \"%~dp0results\\person-%n%\"\r\necho Person %n%. Close this window when this person is done.\r\n"
        "\"%~dp0ready\\chitrak\\chitrak.exe\" start --folder \"%~dp0results\\person-%n%\" %*\r\n", "ascii", newline="")
    target = OUT / "chitrak-people-test.zip"
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for f in sorted(ready.rglob("*")):
            if f.is_file():
                z.write(f, "chitrak-people-test/" + f.relative_to(ready).as_posix())
    print(f"{target.name}: {target.stat().st_size / 1e6:.1f} MB, with {newest.name}")


main()
