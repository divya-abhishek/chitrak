"""Draws the picture of every template that the start page shows. Usage: python bench/template_pictures.py"""
import pathlib, shutil, subprocess, tempfile
ROOT = pathlib.Path(__file__).resolve().parent.parent
TEMPLATES = ROOT / "crates/chitrak/templates"
MOMENT = {"title-card": 75, "name-tag": 75, "logo-reveal": 75, "photo-story": 60, "product-spin": 50, "phone-offer": 100}
for name, frame in MOMENT.items():
    with tempfile.TemporaryDirectory() as d:
        shutil.copytree(TEMPLATES / "shared", d, dirs_exist_ok=True)
        shutil.copy(TEMPLATES / name / "project.scene", d)
        size = "480x853" if name == "phone-offer" else "480x270"
        subprocess.run([ROOT / "target/release/chitrak.exe", "render", f"{d}/project.scene", "--frame", str(frame),
                        "--size", size, "-o", TEMPLATES / name / "picture.png"], check=True)
