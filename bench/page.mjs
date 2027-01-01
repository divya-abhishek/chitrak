// Uses the start page in a separate Edge without a window, and measures it.
// Usage: node bench/page.mjs people | guide | [0-5 ...]    (which templates; needs target/release/chitrak.exe; pictures go to out/m3/shots)
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const temp = mkdtempSync(join(tmpdir(), "chitrak-page-"));
const app = spawn("target/release/chitrak.exe", ["start", "--no-open", "--folder", join(temp, "projects")]);
let ending = false;
const gone = (what) => (code) => { if (!ending) { console.log(`FAILED: ${what} ended by itself (${code})`); app.kill(); edge.kill(); process.exit(1); } };
const address = await new Promise((r) => app.stdout.on("data", (d) => { const m = /http:\S+/.exec(d); if (m) r(m[0]); }));
const PORT = 20000 + Math.floor(Math.random() * 20000);
const edge = spawn("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", ["--headless=new", "--disable-gpu", "--no-first-run",
  `--user-data-dir=${join(temp, "edge")}`, `--remote-debugging-port=${PORT}`, "--window-size=1360,900", "about:blank"]);
app.on("exit", gone("chitrak"));
let tab;
for (let i = 0; i < 50 && !tab; i++) {
  await sleep(200);
  tab = await fetch(`http://127.0.0.1:${PORT}/json`).then((r) => r.json()).then((l) => l.find((t) => t.type === "page")).catch(() => null);
}
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
ws.onclose = gone("Edge");
let id = 0; const waiting = new Map(); const faults = [];
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id) waiting.get(d.id)(d);
  if (d.method === "Runtime.exceptionThrown") faults.push(d.params.exceptionDetails.exception?.description);
  if (d.method === "Log.entryAdded") faults.push(d.params.entry.text + " " + (d.params.entry.url || "").replace(/\/[0-9a-f]{32}\//, "/…/"));
};
const send = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
const run = async (js) => (await send("Runtime.evaluate", { expression: `(async()=>{${js}})()`, awaitPromise: true, returnByValue: true })).result.result?.value;
const until = async (js, most = 60000) => { const t = Date.now(); while (!(await run(`return ${js}`))) { if (Date.now() - t > most) throw new Error("never: " + js); await sleep(50); } return Date.now() - t; };
const shot = async (name) => writeFileSync(`out/m3/shots/${name}.png`, Buffer.from((await send("Page.captureScreenshot")).result.data, "base64"));
const drop = async (field, file) => {
  const doc = await send("DOM.getDocument");
  const node = await send("DOM.querySelector", { nodeId: doc.result.root.nodeId, selector: `#field-${field}` });
  await send("DOM.setFileInputFiles", { nodeId: node.result.nodeId, files: [resolve(file)] });
};
const type = (field, words) => run(`const e=$("field-${field}"); e.value=${JSON.stringify(words)}; e.oninput();`);
const open = (n) => run(`document.querySelectorAll("#templates button")[${n}].click()`);
const say = (...a) => console.log(...a);
try {
  for (const m of ["Runtime.enable", "Page.enable", "DOM.enable", "Log.enable"]) await send(m);
  await send("Page.navigate", { url: address });
  await until(`document.querySelectorAll("#templates button").length === 6`);
  if (process.argv[2] === "guide") {
    // The two pictures of the start page in docs/pictures, without the names of folders.
    await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
    const save = async (name, height) => writeFileSync(`docs/pictures/${name}.png`, Buffer.from((await send("Page.captureScreenshot",
      { clip: { x: 0, y: 0, width: await run("return document.documentElement.clientWidth"), height, scale: 1 } })).result.data, "base64"));
    await sleep(500);
    await save("start-page", await run(`return Math.round($("templates").getBoundingClientRect().bottom + 16)`));
    await open(4);
    await until(`state?.project && player.project && player.ready(player.frame)`);
    await run(`$("time").value = 50; $("time").oninput()`);
    await until(`player.ready(50)`);
    await sleep(500);
    await save("project-page", 800);
    ending = true; await send("Browser.close"); app.kill(); await sleep(1500); rmSync(temp, { recursive: true, force: true });
    process.exit(0);
  }
  if (process.argv[2] === "people") {
    // The people test (G9) on a small laptop: is the button in sight for every template, and how long does the PC itself need?
    await send("Emulation.setDeviceMetricsOverride", { width: 1366, height: 650, deviceScaleFactor: 1, mobile: false });
    for (let i = 0; i < 6; i++) {
      await open(i);
      await until(`state?.project && player.project && player.ready(player.frame)`);
      await sleep(200);
      const end = await run(`return Math.round($("render").getBoundingClientRect().bottom)`);
      say(end <= 650 ? "ok" : "FAILED", `template ${i}: the button ends at ${end} of 650, the picture is ${await run(`return Math.round($("picture").getBoundingClientRect().height)`)} high`);
      if (i === 4) {
        const t = Date.now();
        await drop("product", "suites/assets/models/Avocado.glb");
        await until(`reading > 0`); await until(`reading === 0 && player.ready(player.frame)`);
        await type("product-name", "Lunch for one"); await type("price", "$2");
        await sleep(1500); await shot("people-filled");
        await run(`$("render").click()`);
        await until(`state.render?.status === "working" && state.render.done > 5`); await shot("people-working");
        await until(`state.render?.status === "done"`, 300000); await sleep(1500); await shot("people-done");
        say(`the task without any thinking: ${((Date.now() - t) / 1000).toFixed(0)} s, the finished video is in sight: ${await run(`const b = $("video").getBoundingClientRect(); return b.top >= 0 && b.bottom <= innerHeight`)}`);
      }
      await run(`$("back").click()`); await until(`state.project === null`);
    }
    say("faults on the page:", JSON.stringify(faults));
    ending = true; await send("Browser.close"); app.kill(); await sleep(1500); rmSync(temp, { recursive: true, force: true });
    process.exit(0);
  }
  const names = ["Title card", "Name tag", "Logo reveal", "Photo story", "Product spin", "Phone offer"];
  const chosen = process.argv.slice(2).map(Number);
  for (const i of chosen.length ? chosen : [0, 1, 2, 3, 4, 5]) {
    await open(i);
    const ms = await until(`state?.project && player.project && player.ready(player.frame)`);
    await sleep(150);
    await shot(names[i].replace(" ", "-"));
    const first = await run(`$("time").value = 0; $("time").oninput(); $("play").click();
      const s = performance.now(); let n = 0, f = player.frame; const all = player.project.frames;
      while (n < all - 1 && performance.now() - s < 40000) { await new Promise(requestAnimationFrame); n += (player.frame - f + all) % all; f = player.frame; }
      return [n / (performance.now() - s) * 1000, player.waited]`);
    const again = await run(`const s = performance.now(); let n = 0, f = player.frame; const all = player.project.frames;
      while (performance.now() - s < 2000) { await new Promise(requestAnimationFrame); n += (player.frame - f + all) % all; f = player.frame; }
      return n / (performance.now() - s) * 1000`);
    say(`${names[i]}: opens in ${ms} ms; plays at ${first[0].toFixed(1)} pictures/s, then ${again.toFixed(1)} (wanted: ${await run("return player.project.fps[0]/player.project.fps[1]")})`);
    if (names[i] === "Product spin") {
      await type("product-name", "नमस्ते");
      await until(`state.project.refused.length === 1`);
      await sleep(300);
      await shot("refused");
      await drop("letters", "suites/assets/fonts/NotoSansDevanagari.ttf");
      await until(`state.project.refused.length === 0 && player.ready(player.frame)`, 30000);
      await drop("product", "suites/assets/models/WaterBottle.glb");
      // Render is pressed at once. The video must still show the new model.
      await until(`reading > 0`);
    }
    if (i === 0) {
      // A damaged file and Render at once: no video, and both places say why.
      writeFileSync(join(temp, "bad.ttf"), "not a font");
      await drop("letters", join(temp, "bad.ttf"));
      await run(`$("render").click()`);
      await until(`!$("failed").hidden`);
      await sleep(1200);
      say("damaged file:", await run(`return [state.render, $("failed").hidden, $("failed").textContent, document.querySelector(".wrong:not([hidden])").textContent].join(" | ")`));
    }
    if (i === 1) { await run(`$("back").click()`); await until(`state.project === null`); continue; }
    await run(`$("quality").value = "draft"; $("render").click()`);
    await until(`state.render?.status === "working"`, 90000);
    await shot("rendering-" + i);
    await until(`state.render?.status === "done"`);
    await sleep(2000);
    say(JSON.stringify(await run(`const v = $("video"); const r = await fetch(v.src, { headers: { Range: "bytes=0-99" } });
        return { ready: v.readyState, network: v.networkState, error: v.error?.message, h264: v.canPlayType('video/mp4; codecs="avc1.640028"'), status: r.status, hidden: v.hidden }`)));
    await sleep(600);
    await shot("done-" + i);
    say("Made:", await run(`return [state.render.file, state.render.seconds.toFixed(1) + " s", $("video").videoWidth + "x" + $("video").videoHeight, $("video").duration].join(", ")`));
    await run(`$("back").click()`);
    await until(`state.project === null && !$("start").hidden`);
    await sleep(100);
  }
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
  await shot("start-light");
  await send("Emulation.setDeviceMetricsOverride", { width: 400, height: 800, deviceScaleFactor: 1, mobile: true });
  await open(0); await until(`player.project && player.ready(player.frame)`); await sleep(200); await shot("narrow");
  say("wider than the window:", await run("return document.documentElement.scrollWidth > innerWidth"));
  say("faults on the page:", JSON.stringify(faults));
} catch (e) { say("FAILED", e.message); await shot("failed"); say(JSON.stringify(faults)); }
ending = true; await send("Browser.close"); app.kill(); await sleep(1500);
try { rmSync(temp, { recursive: true, force: true }); } catch { say("left behind:", temp); }
process.exit(0);
