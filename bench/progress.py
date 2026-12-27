"""Live progress of the benchmark queue on http://127.0.0.1:8765

python bench/progress.py QUEUE_LOG    the log holds lines like "== remotion 15:23"
It only reads files, so it does not disturb the measurements.
"""
import datetime
import http.server
import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).parent
LOG = pathlib.Path(sys.argv[1])
LONG = 6  # the 60-second clip counts as about six short ones
TOOLS = [("eevee", "Blender EEVEE", "scenes", 6, "scene"), ("cycles", "Blender Cycles", "scenes", 6, "scene"), ("remotion", "Remotion, second time", "clips", 12, "clip")]


def status():
    now = datetime.datetime.now()
    log = LOG.read_text(encoding="utf-8", errors="replace")
    began = {}
    for name, clock in re.findall(r"^== (\w+) (\d\d:\d\d)", log, re.M):
        t = datetime.datetime.combine(now.date(), datetime.time.fromisoformat(clock))
        began[name] = t if t <= now else t - datetime.timedelta(days=1)
    order = [t[0] for t in TOOLS] + ["finished"]
    rows = []
    for i, (key, label, group, total, unit) in enumerate(TOOLS):
        path = HERE / "results" / f"{key}-a.json"
        try:
            done = json.loads(path.read_text(encoding="utf-8"))[group] if path.exists() else {}
        except (json.JSONDecodeError, KeyError):
            done = {}  # caught in the middle of a save
        weight = lambda names: sum(LONG if key == "remotion" and n.startswith("12") else 1 for n in names)
        whole = total + (LONG - 1 if key == "remotion" else 0)
        passed = any(n in began for n in order[i + 1 :])
        state = "done" if len(done) == total else "waiting" if key not in began else "stopped" if passed else "running"
        left = None
        if state == "running" and done:
            saved = datetime.datetime.fromtimestamp(path.stat().st_mtime)
            each = (saved - began[key]).total_seconds() / weight(done)
            left = max(0, each * (whole - weight(done)) - (now - saved).total_seconds())
        last = [(n, (v.get("total") or v)["median"]) for n, v in done.items()][-1:] 
        rows.append({"label": label, "unit": unit, "done": len(done), "total": total, "share": weight(done) / whole, "state": state, "left": left,
                     "running_for": (now - began[key]).total_seconds() if state == "running" else None, "last": last[0] if last else None})
    return {"rows": rows, "finished": "finished" in began, "time": now.strftime("%H:%M:%S")}


PAGE = """<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>chitrak measurements</title>
<style>
:root{color-scheme:light dark;--bg:light-dark(#fbfaf8,#15181c);--ink:light-dark(#1b1f24,#eceae6);--dim:light-dark(#626a73,#9aa3ad);--track:light-dark(#e4e1db,#2b3037);--bar:#ff5a00;--ok:light-dark(#0f7d73,#2cc0b2);--bad:light-dark(#b3261e,#ff8a80)}
body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.45 system-ui,sans-serif}main{max-width:640px;margin:0 auto;padding:28px 20px}
h1{font-size:20px;margin:0 0 4px}p{margin:0;color:var(--dim)}section{margin-top:26px}
.top{display:flex;justify-content:space-between;gap:12px;font-weight:600}.top span:last-child{font-variant-numeric:tabular-nums}
.track{height:14px;border-radius:7px;background:var(--track);overflow:hidden;margin:8px 0 6px}.fill{height:100%;background:var(--bar)}
.done .fill{background:var(--ok)}.stopped .fill{background:var(--bad)}.stopped p{color:var(--bad)}small{color:var(--dim)}footer{margin-top:30px}
</style><main><h1 id="head">Loading…</h1><p id="sub"></p><div id="rows"></div><footer><small id="foot"></small></footer></main>
<script>
const mins=s=>s<90?"about 1 minute":s<5400?`about ${Math.round(s/60)} minutes`:`about ${(s/3600).toFixed(1)} hours`;
const add=(p,t,c,x)=>{const e=document.createElement(t);if(c)e.className=c;if(x!=null)e.textContent=x;p.append(e);return e};
async function tick(){try{
 const d=await(await fetch("status")).json(),now=d.rows.find(r=>r.state=="running"),box=document.getElementById("rows");
 const bad=d.rows.some(r=>r.state=="stopped");
 document.getElementById("head").textContent=d.finished?(bad?"Finished, with a problem":"All measurements finished"):now?`Measuring ${now.label}`:"Starting the next tool";
 document.getElementById("sub").textContent=d.finished?"Go back to the chat for the results.":"Keep the laptop plugged in and awake, and please do not play games.";
 box.replaceChildren();
 for(const r of d.rows){const s=add(box,"section",r.state),t=add(s,"div","top");add(t,"span","",r.label);add(t,"span","",`${r.done} of ${r.total}`);
  const b=add(s,"div","track");b.setAttribute("role","progressbar");b.setAttribute("aria-label",r.label);b.setAttribute("aria-valuenow",Math.round(r.share*100));add(b,"div","fill").style.width=r.share*100+"%";
  let m={waiting:"Waiting for its turn",done:"Done",stopped:"Stopped early: tell Claude in the chat"}[r.state];
  if(r.state=="running")m=r.left==null?`Working on the first ${r.unit}, no time estimate yet`:r.left<20?`Taking longer than the average ${r.unit}`:`${mins(r.left)} left (estimate)`;
  if(r.last)m+=` · last: ${r.last[0]}, ${r.last[1].toFixed(1)} s`;add(s,"p","",m)}
 document.getElementById("foot").textContent=`Updated ${d.time}, refreshes every 5 seconds. vork does not run reliably here and is left out.`;
}catch{document.getElementById("foot").textContent="The progress page lost its connection. The measurements themselves may still be running."}}
tick();setInterval(tick,5000);
</script></html>"""


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.headers.get("Host") not in {"127.0.0.1:8765", "localhost:8765"}:
            return self.send_error(403)
        body, kind = (json.dumps(status()), "application/json") if self.path == "/status" else (PAGE, "text/html; charset=utf-8")
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


http.server.ThreadingHTTPServer(("127.0.0.1", 8765), Handler).serve_forever()
