// Renders one or two still frames of each clip for review: node stills.mjs
import { bundle } from "@remotion/bundler";
import { getCompositions, openBrowser, renderStill } from "@remotion/renderer";
import { mkdirSync } from "node:fs";

const out = "../../previews/2d";
mkdirSync(out, { recursive: true });
const serveUrl = await bundle({ entryPoint: "src/index.tsx", publicDir: "../../assets" });
const browser = await openBrowser("chrome");
const clips = await getCompositions(serveUrl, { puppeteerInstance: browser });
// Seconds into each clip that show it moving and settled.
const times = { "clip-08-mask-wipe": [1.7, 3.8], "clip-12-sixty-seconds": [15, 42], "clip-09-shadows-blur": [0.9, 3] };
const jobs = clips.flatMap((c) => (times[c.id] ?? [1, 2.9]).map((s, i) => ({ c, s, i })));
await Promise.all([0, 1, 2, 3].map(async (lane) => {
  for (const { c, s, i } of jobs.filter((_, n) => n % 4 === lane))
    await renderStill({ composition: c, serveUrl, puppeteerInstance: browser, frame: Math.round(s * 30), output: `${out}/${c.id.slice(5)}-${i}.png`, imageFormat: "png", overwrite: true });
}));
await browser.close({ silent: true });
console.log(`${jobs.length} stills written`);
