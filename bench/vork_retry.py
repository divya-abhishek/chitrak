"""Second try at vork, after setup and first render crashed on 2026-12-27.

Only NVIDIA's Vulkan driver is shown to vork (VK_DRIVER_FILES), except in the
"both drivers" runs. The first render was timed by vork itself and was not fully
cold: the crashed setups had already left some compiled shaders behind.
Adds a "retry" entry to vork-a.json and keeps the original failure.
"""
import os
import subprocess

from common import cool, load, save, shell, summary, timed

VORK, SHOT = "C:/dev/rivals/vork-0.9.6/vork.exe", "C:/dev/rivals/my-shot"
DRIVER = shell(r"(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue | Where-Object { $_.DriverDesc -match 'NVIDIA' } | Select-Object -First 1).VulkanDriverName | Select-Object -First 1")
assert os.path.exists(DRIVER), DRIVER
render = [VORK, "render", "scene.json", "--set", "resolution=1920x1080", "--out"]


def runs(count, only_nvidia, out):
    for name in ("VK_DRIVER_FILES", "VK_ICD_FILENAMES"):
        os.environ.pop(name, None)
        if only_nvidia:
            os.environ[name] = DRIVER
    good, bad = [], []
    for _ in range(count):
        cool()
        seconds, note = timed([*render, out], SHOT, 120)
        good.append(seconds) if seconds else bad.append(note[-250:])
        print(only_nvidia, seconds, "" if seconds else note[-250:], flush=True)
    return {"finished": summary(good) if good else None, "failed": bad}


data = load("vork-a.json")
data["retry"] = {"about": __doc__, "setup": "still crashed with 0xc0000005 during shader warmup, NVIDIA driver only",
                 "first_render_reported_by_vork": 26.55,
                 "warm_nvidia_only": runs(5, True, "warm.png"), "both_drivers": runs(3, False, "both.png")}
save("vork-a.json", data)
