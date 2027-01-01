"use strict";
const $ = (id) => document.getElementById(id);
const make = (tag, more = {}, ...inside) => {
  const e = Object.assign(document.createElement(tag), more);
  e.append(...inside);
  return e;
};
let state = null;

// ---- Talking to the program

async function ask(path, body) {
  const how = body === undefined ? {} : { method: "POST", body: body instanceof Blob ? body : JSON.stringify(body) };
  const reply = await fetch(path, how);
  if (!reply.ok) {
    const errors = (await reply.json().catch(() => ({}))).errors;
    throw { errors: errors || [{ line: 0, message: "Something went wrong", fix: "Try again" }] };
  }
  return reply;
}
/** The address for something that belongs to one project, so that a second page cannot mix them up. */
const of = (path, project) => `${path}${path.includes("?") ? "&" : "?"}project=${encodeURIComponent(project)}`;
const lost = [{ line: 0, message: "chitrak does not answer", fix: "Check that its window is still open" }];

function listErrors(list, errors) {
  list.replaceChildren(...errors.map((e) => {
    const place = e.line > 0 ? `Line ${e.line}: ` : "";
    return make("li", {}, place + e.message, make("small", { textContent: e.fix }));
  }));
  list.hidden = errors.length === 0;
}

/** Runs something that takes a moment, and says so. */
async function wait(words, work) {
  $("busy").textContent = words;
  $("busy").hidden = false;
  try {
    await work();
  } catch (e) {
    $("busy").textContent = (e.errors || lost).map((x) => `${x.message}. ${x.fix}`).join(" ");
    await refresh();
    return;
  }
  $("busy").hidden = true;
  await refresh();
}

let failures = 0;
async function refresh() {
  try {
    state = await (await ask("state")).json();
    failures = 0;
  } catch {
    failures += 1;
  }
  $("gone").hidden = failures < 3;
  if (failures === 0) show();
}

async function poll() {
  await refresh();
  setTimeout(poll, state?.render?.status === "working" ? 250 : 500);
}

// ---- Showing the state

let shownProject = null;
let shownVersion = 0;

function show() {
  const p = state.project;
  $("start").hidden = p !== null;
  $("project").hidden = p === null;
  $("back").hidden = !(p && state.starts);
  $("title").textContent = p ? p.name : "chitrak";
  document.title = p ? `${p.name} – chitrak` : "chitrak";
  if (!p) {
    shownProject = null;
    refusedRender = false;
    player.stop();
    showStart();
    return;
  }
  if (p.version !== shownVersion || p.name !== shownProject) {
    const other = p.name !== shownProject;
    if (other) scrollTo(0, 0);
    shownProject = p.name;
    shownVersion = p.version;
    refusedRender = false;
    showFields(p.fields, other);
    listErrors($("errors"), p.errors);
    $("notes").replaceChildren(...p.notes.map((n) => make("li", { textContent: n })));
    $("qualities").hidden = !p.world;
    $("render").textContent = { pictures: "Render pictures", picture: "Render picture" }[p.makes] || "Render video";
    player.load(p, other);
  }
  showRender(p);
}

let startKey = "";
function showStart() {
  const key = JSON.stringify([state.templates, state.projects]);
  if (key === startKey) return;
  startKey = key;
  $("where").textContent = state.folder;
  $("templates").replaceChildren(...state.templates.map((t) => {
    const card = make("button", {},
      make("img", { src: `template/${t.name}.png`, alt: "" }),
      make("strong", { textContent: t.title }),
      make("span", { textContent: t.about }));
    card.onclick = () => wait(`Opening ${t.title}…`, () => ask("new", { template: t.name }));
    return make("li", {}, card);
  }));
  $("earlier").hidden = state.projects.length === 0;
  $("projects").replaceChildren(...state.projects.map((name) => {
    const b = make("button", { className: "quiet", textContent: name });
    b.onclick = () => wait(`Opening ${name}…`, () => ask("open", { project: name }));
    return make("li", {}, b);
  }));
}

/** Whether the message below the button is about a render that never began. */
let refusedRender = false;

function showRender(p) {
  const r = state.render;
  const working = r?.status === "working";
  $("render").disabled = working || p.errors.length > 0 || !p.frames;
  $("working").hidden = !working;
  if (working) {
    $("progress").max = r.total;
    if (r.done > 0) $("progress").value = r.done;
    else $("progress").removeAttribute("value");
    $("count").textContent = r.done > 0 ? `${r.file}: ${r.done} of ${r.total} pictures` : "Getting ready…";
  }
  // A result belongs to its own project.
  const mine = r?.project === p.name;
  if (mine && r.status === "working") refusedRender = false;
  if (!refusedRender) listErrors($("failed"), mine && r.status === "failed" ? r.errors : []);
  const done = mine && r.status === "done";
  $("result").hidden = !done;
  const key = done ? `${r.folder}/${r.file}` : "";
  if (key !== $("result").dataset.key) {
    $("result").dataset.key = key;
    if (done) {
      $("made").textContent = `${r.file} is ready, made in ${r.seconds.toFixed(1)} seconds. It is in ${r.folder}`;
      $("video").hidden = !r.video;
      const v = $("video");
      const see = () => $("result").scrollIntoView({ block: "nearest", behavior: "smooth" });
      see();
      if (r.video) {
        // Many videos start dark, so it plays by itself, unless somebody wants less movement.
        v.autoplay = !matchMedia("(prefers-reduced-motion: reduce)").matches;
        v.onloadedmetadata = see;
        v.src = `result?${encodeURIComponent(r.file)}`;
      }
    }
    if (!done || !r.video) $("video").removeAttribute("src");
  }
}

// ---- Fields

const editors = new Map();
/** How many dropped files are on their way. */
let reading = 0;
let unread = 0;

function showFields(fields, other) {
  const same = !other && fields.length === editors.size && fields.every((f) => editors.get(f.name)?.kind === f.kind);
  if (!same) {
    editors.clear();
    $("fields").replaceChildren(...fields.map(editor));
  }
  for (const f of fields) {
    const e = editors.get(f.name);
    // Never change what somebody is typing.
    if (pending.has(f.name) || (sending && e.box.contains(document.activeElement))) continue;
    // Words that do not fit yet stay, with the reason below them.
    if (state.project.refused.includes(f.name)) continue;
    e.put(f.value);
    e.say([]);
  }
}

function editor(f) {
  const id = `field-${f.name}`;
  const wrong = make("p", { className: "wrong", hidden: true });
  wrong.setAttribute("role", "alert");
  const say = (errors) => {
    wrong.textContent = errors.map((e) => `${e.message}. ${e.fix}`).join(" ");
    wrong.hidden = errors.length === 0;
  };
  const parts = [];
  let put;
  if (["image", "model", "font"].includes(f.kind)) {
    const ends = { image: ".png,.jpg,.jpeg,.svg", model: ".glb", font: ".ttf,.otf" }[f.kind];
    const input = make("input", { type: "file", id, accept: ends });
    const now = make("b");
    const drop = make("label", { className: "drop", htmlFor: id }, now, "Drop a file here, or click to choose one");
    const send = async (file) => {
      if (!file) return;
      say([]);
      now.textContent = `Reading ${file.name}…`;
      reading += 1;
      try {
        await ask(of(`file?field=${encodeURIComponent(f.name)}&name=${encodeURIComponent(file.name)}`, shownProject), file);
      } catch (e) {
        say(e.errors || lost);
        unread += 1;
        now.textContent = drop.dataset.value;
      }
      reading -= 1;
      input.value = "";
      await refresh();
    };
    input.onchange = () => send(input.files[0]);
    drop.ondragover = (e) => { e.preventDefault(); drop.classList.add("over"); };
    drop.ondragleave = () => drop.classList.remove("over");
    drop.ondrop = (e) => { e.preventDefault(); drop.classList.remove("over"); send(e.dataTransfer.files[0]); };
    put = (v) => { now.textContent = drop.dataset.value = v; };
    parts.push(input, drop);
    if (!state.starts) { input.disabled = true; drop.lastChild.textContent = "Change it in the scene"; }
  } else {
    const input = f.kind === "text" ? make("textarea", { id, rows: 1 })
      : make("input", { id, type: f.kind === "color" ? "color" : "text", spellcheck: false });
    // A colour can end in its opacity, which the colour box of a browser does not know.
    let end = "";
    put = (v) => {
      if (f.kind === "color") { end = v.slice(7); v = v.slice(0, 7).toLowerCase(); }
      if (input.value !== v) input.value = v;
    };
    input.oninput = () => change(f.name, input.value + end, say);
    parts.push(input);
  }
  const box = make("div", { className: "field" }, make("label", { htmlFor: id, textContent: f.label }));
  if (f.help) {
    const help = make("p", { className: "soft", id: `${id}-help`, textContent: f.help });
    parts[0].setAttribute("aria-describedby", help.id);
    box.append(help);
  }
  box.append(...parts, wrong);
  editors.set(f.name, { kind: f.kind, put, say, box });
  return box;
}

const pending = new Map();
let sending = false;
let timer = 0;

function change(name, value, say) {
  pending.set(name, { value, say, project: shownProject });
  clearTimeout(timer);
  timer = setTimeout(sendAll, 350);
}

/** Sends the changes one after another, so that the last one always wins. */
async function sendAll() {
  if (sending) return;
  sending = true;
  while (pending.size > 0) {
    const [name, { value, say, project }] = pending.entries().next().value;
    try {
      await ask(of("set", project), { [name]: value });
      say([]);
    } catch (e) {
      say(e.errors || lost);
    }
    // Something newer may have been typed meanwhile.
    if (pending.get(name)?.value === value) pending.delete(name);
  }
  await refresh();
  sending = false;
  if (pending.size > 0) sendAll();
}

// ---- Playing

const AHEAD = 90;
const READY = 10;
const MOST = 300e6;

const player = {
  project: null, frame: 0, playing: false, last: 0, waited: 0,
  blobs: new Map(), size: 0, bitmaps: new Map(), asked: new Map(),

  load(p, other) {
    this.blobs.clear();
    this.size = 0;
    for (const b of this.bitmaps.values()) b.close?.();
    this.bitmaps.clear();
    this.asked.clear();
    this.project = p.frames ? p : null;
    if (!this.project) return this.stop();
    const time = $("time");
    time.max = p.frames - 1;
    if (other) {
      this.stop();
      // Most scenes start empty, so show a moment in the middle.
      this.frame = Math.floor(p.frames / 2);
      $("picture").width = p.size[0];
      $("picture").height = p.size[1];
      $("picture").getContext("2d").clearRect(0, 0, p.size[0], p.size[1]);
    }
    this.frame = Math.min(this.frame, p.frames - 1);
    this.clock();
    this.fill();
  },

  clock() {
    const [a, b] = this.project.fps;
    const s = (n) => ((n * b) / a).toFixed(1);
    $("time").value = this.frame;
    $("clock").textContent = `${s(this.frame)} / ${s(this.project.frames)} s`;
    $("time").setAttribute("aria-valuetext", `${s(this.frame)} seconds`);
  },

  /** Asks for the pictures that are needed next. */
  fill() {
    const p = this.project;
    if (!p) return;
    const ahead = this.playing ? Math.min(AHEAD, p.frames) : 1;
    for (let i = 0; i < ahead; i++) {
      const n = (this.frame + i) % p.frames;
      if (i < READY && this.blobs.has(n) && !this.bitmaps.has(n)) this.decode(n);
      if (this.asked.size < 5 && !this.blobs.has(n) && !this.asked.has(n)) this.fetch(n);
    }
    for (const [n, b] of this.bitmaps) {
      if ((n - this.frame + p.frames) % p.frames >= Math.max(ahead, READY)) {
        b.close?.();
        this.bitmaps.delete(n);
      }
    }
  },

  async fetch(n) {
    const p = this.project;
    this.asked.set(n, true);
    let blob = null;
    try {
      blob = await (await ask(`frame?n=${n}&v=${p.version}`)).blob();
    } catch (e) {
      // While the scene is being read again the old picture stays. A real fault is told.
      if (this.project === p && e.errors) listErrors($("errors"), e.errors);
      await new Promise((r) => setTimeout(r, 1000));
    }
    if (this.project !== p) return;
    this.asked.delete(n);
    if (blob) {
      this.blobs.set(n, blob);
      this.size += blob.size;
      for (const [old, b] of this.blobs) {
        if (this.size <= MOST) break;
        if ((old - this.frame + p.frames) % p.frames < AHEAD) continue;
        this.blobs.delete(old);
        this.size -= b.size;
      }
    }
    this.fill();
  },

  async decode(n) {
    const p = this.project;
    this.bitmaps.set(n, {});
    const picture = await createImageBitmap(this.blobs.get(n));
    if (this.project !== p || !this.bitmaps.has(n)) return picture.close();
    this.bitmaps.set(n, picture);
    if (!this.playing && n === this.frame) this.draw(n);
  },

  ready(n) { return this.bitmaps.get(n) instanceof ImageBitmap; },

  draw(n) {
    const c = $("picture");
    const b = this.bitmaps.get(n);
    if (c.width !== b.width || c.height !== b.height) { c.width = b.width; c.height = b.height; }
    const g = c.getContext("2d");
    g.clearRect(0, 0, c.width, c.height);
    g.drawImage(b, 0, 0);
  },

  go(n) {
    this.frame = n;
    this.clock();
    if (this.ready(n)) this.draw(n);
    this.fill();
  },

  stop() {
    this.playing = false;
    $("play").textContent = "Play";
    $("slow").hidden = true;
  },

  toggle() {
    if (this.playing) return this.stop();
    if (!this.project) return;
    this.playing = true;
    this.last = performance.now();
    this.waited = 0;
    $("play").textContent = "Pause";
    if (this.frame === this.project.frames - 1) this.frame = 0;
    this.fill();
    requestAnimationFrame((t) => this.tick(t));
  },

  tick(now) {
    const p = this.project;
    if (!this.playing || !p) return;
    const step = (1000 * p.fps[1]) / p.fps[0];
    let due = Math.floor((now - this.last) / step);
    if (due > 0) {
      // Go as far as the clock says, or as far as pictures are ready.
      let n = this.frame;
      let gone = 0;
      while (gone < due && gone < p.frames && this.ready((n + 1) % p.frames)) {
        n = (n + 1) % p.frames;
        gone += 1;
      }
      if (gone < due) {
        this.waited += now - this.last - gone * step;
        this.last = now;
      } else {
        this.last += gone * step;
      }
      $("slow").hidden = this.waited < 1000 || this.blobs.size >= p.frames;
      if (gone > 0) this.go(n);
      else this.fill();
    }
    requestAnimationFrame((t) => this.tick(t));
  },
};

// ---- Buttons

$("play").onclick = () => player.toggle();
$("time").oninput = () => { player.stop(); player.go(Number($("time").value)); };
$("back").onclick = () => wait("Closing…", async () => { await flush(); await ask(of("close", shownProject), {}); });
$("fields").onsubmit = (e) => e.preventDefault();
$("folder").onclick = () => ask("folder", {}).catch((e) => listErrors($("failed"), e.errors || lost));
$("stop").onclick = () => ask("stop", {}).catch(() => {});
$("render").onclick = async () => {
  refusedRender = false;
  $("render").disabled = true;
  player.stop();
  const before = unread;
  await flush();
  try {
    // Never make a video with the old file when the new one could not be read.
    if (unread !== before) throw { errors: [{ line: 0, message: "a file could not be used", fix: "See the message at its field, then render again" }] };
    await ask(of("render", shownProject), { quality: $("quality").value });
  } catch (e) {
    await refresh();
    listErrors($("failed"), e.errors || lost);
    refusedRender = true;
    return;
  }
  await refresh();
};

/** Waits until everything that was typed or dropped is saved. */
async function flush() {
  clearTimeout(timer);
  while (pending.size > 0 || sending || reading > 0) {
    if (pending.size > 0) sendAll();
    await new Promise((r) => setTimeout(r, 50));
  }
}

// A file that misses its box must not replace the page.
for (const kind of ["dragover", "drop"]) window.addEventListener(kind, (e) => e.preventDefault());
document.addEventListener("keydown", (e) => {
  if (e.code === "Space" && e.target === document.body && !$("project").hidden) {
    e.preventDefault();
    player.toggle();
  }
});
poll();
