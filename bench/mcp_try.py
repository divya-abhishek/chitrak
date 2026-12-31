"""Uses `chitrak mcp` as an AI assistant does: all six templates, or the scenes given.

python bench/mcp_try.py WORK_FOLDER [[--root FOLDER] scene ...]    (paths of scenes below that folder)
Saves the previews as WORK_FOLDER/preview-*.png and prints times, sizes and what the report found.
"""
import base64, json, os, subprocess, sys, time
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(HERE, "target", "release", "chitrak.exe")
work = os.path.abspath(sys.argv[1]); os.makedirs(work, exist_ok=True)
scenes = sys.argv[2:]
root = work
if scenes[:1] == ["--root"]: root, scenes = os.path.abspath(scenes[1]), scenes[2:]
if not scenes:
    for t in "title-card name-tag logo-reveal photo-story product-spin phone-offer".split():
        if not os.path.exists(os.path.join(work, t)):
            subprocess.run([EXE, "new", t, t], cwd=work, check=True, stdout=subprocess.DEVNULL)
        scenes.append(t + "/project.scene")
p = subprocess.Popen([EXE, "mcp", "--root", root], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
n = 0
def ask(method, params):
    global n; n += 1
    p.stdin.write((json.dumps(dict(jsonrpc="2.0", id=n, method=method, params=params)) + "\n").encode()); p.stdin.flush()
    return json.loads(p.stdout.readline())["result"]
ask("initialize", dict(protocolVersion="2025-06-18", capabilities={}, clientInfo=dict(name="try", version="1")))
p.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n'); p.stdin.flush()
for s in scenes:
    t = time.time(); r = ask("tools/call", dict(name="render", arguments=dict(file=s))); t = time.time() - t
    said = json.loads(r["content"][0]["text"])
    print(f"== {s}: {t:.1f} s")
    for e in said.get("errors", []): print("  ERROR", e)
    if "report" not in said: continue
    png = base64.b64decode(r["content"][1]["data"])
    name = "preview-" + s.replace("/project.scene", "").replace("/", "-").replace(".", "-") + ".png"
    open(os.path.join(work, name), "wb").write(png)
    rep = said["report"]
    print(f"  preview {len(png) // 1000} KB, black {rep['black_percent']}%, white {rep['white_percent']}%, at {rep['shown_seconds']}")
    for e in rep["problems"]: print(f"  line {e['line']}: {e['message']}. {e['fix']}")
p.stdin.close(); p.wait(10)
