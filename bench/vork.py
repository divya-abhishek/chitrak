"""Times vork from install to its first 1080p picture (target G2).

Cold: `vork setup`, which its documentation asks for, then the first render of
its own starter scene, on a machine that never ran vork. A cold run cannot be
repeated honestly, because the graphics driver keeps its own cache, so there is
one. Warm: five later renders.
"""
import sys

from common import cool, machine, save, summary, timed

VORK, SHOT = "C:/dev/rivals/vork-0.9.6/vork.exe", "C:/dev/rivals/my-shot"
render = [VORK, "render", "scene.json", "--out", "shot.png", *sys.argv[1:]]
setup, text = timed([VORK, "setup"], SHOT, 2400)
print("setup", setup, text[-900:], flush=True)
first, note = timed(render, SHOT)
print("first", first, note[-500:], flush=True)
warm = []
for _ in range(5 if first else 0):
    cool()
    seconds, note = timed(render, SHOT)
    assert seconds, note
    warm.append(seconds)
save("vork-a.json", {"tool": "vork 0.9.6", "about": __doc__, **machine(), "arguments": sys.argv[1:], "setup": setup and round(setup, 1), "setup_note": text[-900:],
                     "first_render": first and round(first, 1), "first_render_note": None if first else note, "warm": summary(warm) if warm else None})
print(warm)
