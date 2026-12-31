"""Tests the finished download in out/release as a new user has it. Changes no settings of this PC:
the installer gets its own folder, menu and part of the registry, which are removed afterwards.

python packaging/test_install.py
"""
import functools
import http.server
import os
import shutil
import subprocess
import tempfile
import threading
import time
import unittest
import winreg
import zipfile
from pathlib import Path

RELEASE = Path(__file__).resolve().parents[1] / "out/release"
KEY = r"Software\chitrak-installer-test"
OURS = {"chitrak.exe", "uninstall.ps1", "READ ME.txt", "LICENSE", "NOTICE", "THIRD_PARTY.md", "LIBRARIES.txt"}
OLD_PATH = r"%USERPROFILE%\tools;C:\Some Folder"


def forget(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_ALL_ACCESS) as k:
            while True:
                try:
                    name = winreg.EnumKey(k, 0)
                except OSError:
                    break
                forget(key + "\\" + name)
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
    except FileNotFoundError:
        pass


class Install(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix="chitrak test "))
        self.addCleanup(shutil.rmtree, self.dir, True)
        self.addCleanup(forget, KEY)
        forget(KEY)
        self.to, self.menu = self.dir / "Programs/chitrak", self.dir / "Start Menu"
        self.menu.mkdir()
        self.home = self.dir / "home"
        (self.home / "Videos").mkdir(parents=True)
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KEY + r"\Environment") as k:
            winreg.SetValueEx(k, "Path", 0, winreg.REG_EXPAND_SZ, OLD_PATH)
        # As on a new account: no developer tools, no caches.
        system = os.environ["SystemRoot"]
        self.env = {n: os.environ[n] for n in ("SystemRoot", "SystemDrive", "ComSpec", "PATHEXT", "ProgramFiles",
                    "ProgramData", "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS", "OS") if n in os.environ}
        self.env |= {"PATH": rf"{system}\System32;{system};{system}\System32\WindowsPowerShell\v1.0",
                     "TEMP": str(self.dir / "temp"), "TMP": str(self.dir / "temp"), "USERPROFILE": str(self.home),
                     "LOCALAPPDATA": str(self.home / "Local"), "APPDATA": str(self.home / "Roaming")}
        for n in ("TEMP", "LOCALAPPDATA", "APPDATA"):
            os.makedirs(self.env[n])

    def powershell(self, *args):
        r = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", *map(str, args)],
                           env=self.env, cwd=self.dir, capture_output=True, text=True, timeout=120)
        return r.returncode, r.stdout + r.stderr

    def options(self):
        return ["-Menu", self.menu, "-Settings", "HKCU:\\" + KEY]

    def install(self, source=RELEASE, script=RELEASE / "install.ps1"):
        return self.powershell("-File", script, "-From", source, "-To", self.to, *self.options())

    def path(self):
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY + r"\Environment") as k:
            return winreg.QueryValueEx(k, "Path")

    def listed(self):
        try:
            key = KEY + r"\Software\Microsoft\Windows\CurrentVersion\Uninstall\chitrak"
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
                return {winreg.EnumValue(k, i)[0]: winreg.EnumValue(k, i)[1] for i in range(winreg.QueryInfoKey(k)[1])}
        except FileNotFoundError:
            return None

    def test_installs_works_and_leaves_nothing(self):
        code, said = self.install()
        self.assertEqual(code, 0, said)
        self.assertEqual({f.name for f in self.to.iterdir()}, OURS)
        self.assertEqual(self.path(), (OLD_PATH + ";" + str(self.to), winreg.REG_EXPAND_SZ))
        self.assertTrue((self.menu / "chitrak.lnk").is_file())
        self.assertIn(str(self.to), self.listed()["UninstallString"])
        self.assertEqual(list((self.dir / "temp").iterdir()), [])
        # The first video of a new user.
        exe = self.to / "chitrak.exe"
        for args in (["new", "title-card", "first"], ["render", "first/project.scene", "-o", "first.mp4"]):
            r = subprocess.run([exe, *args], env=self.env, cwd=self.dir, capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertGreater((self.dir / "first.mp4").stat().st_size, 10_000)
        # A second time changes nothing more.
        code, said = self.install()
        self.assertEqual(code, 0, said)
        self.assertEqual(self.path()[0], OLD_PATH + ";" + str(self.to))
        (self.to / "mine.txt").write_text("kept")
        code, said = self.powershell("-File", self.to / "uninstall.ps1", *self.options())
        self.assertEqual(code, 0, said)
        self.assertEqual([f.name for f in self.to.iterdir()], ["mine.txt"])
        self.assertEqual(self.path(), (OLD_PATH, winreg.REG_EXPAND_SZ))
        self.assertFalse((self.menu / "chitrak.lnk").exists())
        self.assertIsNone(self.listed())

    def test_one_command_from_a_web_address(self):
        class Quiet(http.server.SimpleHTTPRequestHandler):
            def log_message(self, *_):
                pass

        handler = functools.partial(Quiet, directory=RELEASE)
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        web = f"http://127.0.0.1:{server.server_port}"
        # As the README's command, but with other places.
        command = (f"& ([scriptblock]::Create((irm {web}/install.ps1))) -From {web} -To '{self.to}' "
                   f"-Menu '{self.menu}' -Settings 'HKCU:\\{KEY}'; chitrak --version; $ErrorActionPreference")
        code, said = self.powershell("-Command", command)
        self.assertEqual(code, 0, said)
        self.assertRegex(said, r"chitrak \d+\.\d+\.\d+\s+Continue\s*$")

    def test_a_changed_download_is_refused(self):
        bad = self.dir / "bad"
        bad.mkdir()
        file = next(RELEASE.glob("*.zip"))
        data = bytearray(file.read_bytes())
        data[len(data) // 2] ^= 1
        (bad / file.name).write_bytes(data)
        code, said = self.install(bad)
        self.assertNotEqual(code, 0)
        self.assertIn("damaged or changed", " ".join(said.split()))
        self.assertFalse(self.to.exists())
        self.assertEqual(self.path()[0], OLD_PATH)
        self.assertIsNone(self.listed())

    def test_a_folder_with_other_files_is_left_alone(self):
        self.to.mkdir(parents=True)
        (self.to / "LICENSE").write_text("somebody else's")
        code, said = self.install()
        self.assertNotEqual(code, 0)
        self.assertEqual((self.to / "LICENSE").read_text(), "somebody else's")

    def test_updates_while_running_but_removes_only_when_closed(self):
        self.assertEqual(self.install()[0], 0)
        running = subprocess.Popen([self.to / "chitrak.exe", "mcp", "--root", self.home], stdin=subprocess.PIPE,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            time.sleep(1)
            code, said = self.install()
            self.assertEqual(code, 0, said)
            code, said = self.powershell("-File", self.to / "uninstall.ps1", *self.options())
            self.assertNotEqual(code, 0)
            self.assertIn("still open", said)
            self.assertTrue((self.to / "chitrak.exe").exists())
            self.assertIsNotNone(self.listed())
        finally:
            running.stdin.close()
            running.wait(20)
        code, said = self.powershell("-File", self.to / "uninstall.ps1", *self.options())
        self.assertEqual(code, 0, said)
        self.assertFalse(self.to.exists())

    def test_the_download_is_small_and_private(self):
        file = next(RELEASE.glob("*.zip"))
        self.assertLessEqual(file.stat().st_size, 25_000_000)
        user = os.environ["USERNAME"].encode()
        with zipfile.ZipFile(file) as z:
            self.assertEqual(set(z.namelist()), OURS)
            for name in z.namelist():
                data = z.read(name)
                for word in (user, user.decode().encode("utf-16-le"), rb":\Users", rb":\dev"):
                    self.assertNotIn(word, data, f"{name} contains {word}")
        for file in RELEASE.glob("*.ps1"):
            self.assertTrue(file.read_bytes().isascii())


if __name__ == "__main__":
    unittest.main()
