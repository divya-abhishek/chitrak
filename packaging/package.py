"""Builds the Windows download into out/release, then tests it. Publishes nothing.

python packaging/package.py

Makes chitrak-VERSION-windows-x64.zip, its .sha256 file and install.ps1.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = ROOT / "out/release"
TARGET = "x86_64-pc-windows-msvc"


def run(*command, **more):
    return subprocess.run(command, cwd=ROOT, check=True, text=True, encoding="utf8", **more)


def build():
    """Like `cargo build --release`, but without the names of this PC's folders in the program."""
    home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    rust = run("rustc", "--print", "sysroot", capture_output=True).stdout.strip()
    # The last that fits wins.
    folders = [(Path.home(), "home"), (home, "cargo"), (rust, "rust"), (ROOT, "chitrak")]
    folders += [(f, "libraries") for f in (home / "registry/src").iterdir()]
    flags = ["-Ctarget-feature=+crt-static"]
    flags += [f"--remap-path-prefix={folder}={name}" for folder, name in folders]
    env = os.environ | {"CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}
    folder = ROOT / "target/package"
    run("cargo", "build", "--release", "--locked", "-p", "chitrak", "--target-dir", folder, env=env)
    return folder / "release/chitrak.exe"


def libraries():
    """Every library in the program, with the licence texts its authors ask to pass on."""
    tree = run("cargo", "tree", "--locked", "-p", "chitrak", "--target", TARGET, "-e", "normal",
               "--prefix", "none", "-f", "{p}", capture_output=True).stdout
    used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    data = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1", capture_output=True).stdout)
    texts, lines, without = {}, [], []
    for p in sorted(data["packages"], key=lambda p: (p["name"], p["version"])):
        if (p["name"], "v" + p["version"]) not in used or not p["source"]:
            continue
        name = f"{p['name']} {p['version']}"
        lines.append(f"{name}: {p['license']}, {p['repository'] or 'https://crates.io/crates/' + p['name']}")
        folder = Path(p["manifest_path"]).parent
        files = [f for f in sorted(folder.iterdir()) if f.is_file()
                 and re.match(r"(?i)(licen[cs]e|copying|unlicense|notice|copyright)", f.name)]
        for f in files:
            text = "\n".join(line.rstrip() for line in f.read_text("utf8", "replace").splitlines()).strip()
            texts.setdefault(text, []).append(name)
        if not files:
            without.append(f"{name} ({p['license']})")
    print(f"{len(lines)} libraries, {len(texts)} licence texts, without a text of their own: {without}")
    out = ["LIBRARIES IN CHITRAK", "", "chitrak also contains the Rust standard library: MIT OR Apache-2.0,",
           "https://github.com/rust-lang/rust", "", *lines]
    if without:
        out += ["", "These come without a licence text of their own. Where Apache-2.0 is offered,",
                "chitrak uses them under it; its text is in LICENSE:", *without]
    for text, names in texts.items():
        out += ["", "=" * 78, "For " + ", ".join(names), "=" * 78, "", text]
    return "\n".join(out) + "\n"


def main():
    version = re.search(r'(?m)^version = "(.+?)"', (ROOT / "Cargo.toml").read_text("utf8"))[1]
    origin = run("git", "remote", "get-url", "origin", capture_output=True).stdout.strip().removesuffix(".git")
    exe = build()
    if os.environ["USERNAME"].encode() in exe.read_bytes():
        sys.exit("STOPPED: the program contains the name of this Windows account")
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    zip_name = f"chitrak-{version}-windows-x64.zip"

    def dos(file):
        return file.read_text("utf8").replace("\n", "\r\n").encode()

    files = {
        "chitrak.exe": exe.read_bytes(),
        "READ ME.txt": dos(HERE / "READ ME.txt"),
        "uninstall.ps1": dos(HERE / "uninstall.ps1"),
        "LICENSE": dos(ROOT / "LICENSE"),
        "NOTICE": dos(ROOT / "NOTICE"),
        "THIRD_PARTY.md": dos(ROOT / "THIRD_PARTY.md"),
        "LIBRARIES.txt": libraries().replace("\n", "\r\n").encode(),
    }
    with zipfile.ZipFile(OUT / zip_name, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for name, data in files.items():
            # A fixed date, so that the same contents give the same file.
            info = zipfile.ZipInfo(name, (2027, 1, 1, 0, 0, 0))
            info.external_attr = 0o644 << 16
            z.writestr(info, data, zipfile.ZIP_DEFLATED, 9)
    sha = hashlib.sha256((OUT / zip_name).read_bytes()).hexdigest()
    (OUT / f"{zip_name}.sha256").write_text(f"{sha}  {zip_name}\n", encoding="ascii", newline="\n")
    script = (HERE / "install.ps1").read_text("ascii")
    for mark, value in {"@VERSION@": version, "@ZIP@": zip_name, "@SHA256@": sha,
                        "@URL@": f"{origin}/releases/download/v{version}"}.items():
        script = script.replace(mark, value)
    (OUT / "install.ps1").write_text(script, encoding="ascii", newline="\r\n")
    size = (OUT / zip_name).stat().st_size
    print(f"{zip_name}: {size / 1e6:.1f} MB, SHA-256 {sha}")
    print(f"  the program alone: {len(files['chitrak.exe']) / 1e6:.1f} MB, licences {len(files['LIBRARIES.txt']) / 1e3:.0f} KB")


main()
sys.exit(subprocess.run([sys.executable, HERE / "test_install.py"]).returncode)
