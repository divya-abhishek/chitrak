"""Packs everything another Windows PC needs to run the M2 checks. Nothing gets installed there.

cargo build --release
python bench/pack.py          makes out/pack/chitrak-check
python bench/pack.py --zip    also makes out/pack/chitrak-check.zip, with the results so far

Results that are already in the folder are kept.
"""
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "out/pack/chitrak-check"
CMD = r"""@echo off
setlocal
cd /d "%~dp0"
echo This checks how chitrak works on this PC. It takes a few minutes.
echo Close games and other heavy programs first. Nothing is installed or sent anywhere.
echo.
set "NAME=%~1"
if "%NAME%"=="" set /p "NAME=Give this PC a short name, such as B: "
programs\suite-tools.exe check "%NAME%" "%CD%" "%CD%\programs\chitrak.exe"
echo.
echo The results are in the folder results. Copy the whole folder back.
if "%~1"=="" pause
"""
README = """How to check another Windows PC

1. Copy this whole folder to the PC, for example with a USB stick.
2. Close games and other heavy programs. Plug a laptop in.
3. Double-click "Check this PC.cmd" and type a short name, such as B.
   If Windows shows a blue warning, it is because the programs are not signed.
4. When it says ALL CHECKS PASSED or CHECKS FAILED, copy the folder "results" back.

It compares its pictures with those of the PCs that are already in "results".
It installs nothing and sends nothing. The results name the graphics cards and
drivers of the PC, but no person and no computer name.

The sample models have their own authors and licences: see suites/assets.json
and suites/models.json.
"""


def copy(folder, pattern="*"):
    to = PACK / folder
    shutil.rmtree(to, ignore_errors=True)
    to.mkdir(parents=True)
    for file in (ROOT / folder).glob(pattern):
        if file.is_file():
            shutil.copy2(file, to)


(PACK / "programs").mkdir(parents=True, exist_ok=True)
(PACK / "results").mkdir(exist_ok=True)
for name in ("chitrak.exe", "suite-tools.exe"):
    shutil.copy2(ROOT / "target/release" / name, PACK / "programs")
for folder in ("fonts", "images", "light", "models"):
    copy(f"suites/assets/{folder}")
for suite in ("2d", "3d", "parity"):
    copy(f"suites/{suite}/scenes", "*.scene")
for file in ("suites/parity/scenes.json", "suites/assets.json", "suites/models.json"):
    shutil.copy2(ROOT / file, PACK / file)
(PACK / "Check this PC.cmd").write_text(CMD, encoding="ascii", newline="\r\n")
(PACK / "READ ME.txt").write_text(README, encoding="ascii", newline="\r\n")
if "--zip" in sys.argv:
    shutil.make_archive(str(PACK), "zip", PACK.parent, PACK.name)
size = sum(f.stat().st_size for f in PACK.rglob("*") if f.is_file())
print(f"{PACK}: {size / 1e6:.0f} MB")
