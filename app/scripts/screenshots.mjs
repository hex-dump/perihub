// Screenshots of the interface for the README and the website (docs/screenshots) and the social
// preview (docs/social-preview.png), from the preview build (vite.preview.config.ts, preview/fake.ts).
// Output goes to SHOTS_DIR (default: docs/), created if missing: Chrome does not make folders.
// Needs Chrome or Chromium (CHROME sets its path); if there is none, a Firefox-family browser is used (FIREFOX, else
// firefox, zen-browser, librewolf). With ffmpeg, it also makes
// screenshots/tour.gif, the pictures of the mouse and keyboard one after the other, for the top of the README.
//   npm run screenshots
import { execFile, spawnSync } from "node:child_process";
import { promisify } from "node:util";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { build, preview } from "vite";


const app = resolve(import.meta.dirname, "..");
const docs = resolve(process.env.SHOTS_DIR || resolve(app, "../docs"));
const config = resolve(app, "vite.preview.config.ts");

// [file, page as the app's address says it, width, height]
const shots = [
  ["screenshots/keyboard-lighting.png", "index.html#keyboard:lighting", 1160, 780],
  ["screenshots/keyboard-keys.png", "index.html#keyboard:keys", 1160, 780],
  ["screenshots/mouse-dpi.png", "index.html#mouse:performance", 1160, 780],
  ["screenshots/mouse-buttons.png", "index.html#mouse:buttons", 1160, 780],
  ["screenshots/mouse-lighting.png", "index.html#mouse:lighting", 1160, 780],
  // For the website's Razer and Corsair pages: experimental devices, from ?devices=more.
  ["screenshots/razer-mouse.png", "index.html?devices=more&quiet#peripheral:1532-0084", 1160, 780],
  ["screenshots/corsair-mouse.png", "index.html?devices=more&quiet#corsair:1b7a", 1160, 780],
  ["social-preview.png", "social.html", 1280, 640],
];

// The README's tour.gif: one picture per part of the interface, each with a caption and that part lit
// (?tour, preview/main.ts), at the size it is taken so the text stays sharp. [page, caption, seconds on screen]
const tour = [
  ["index.html#mouse:profiles", "Logitech G502 HERO: the five profiles stored in the mouse", 3.5],
  ["index.html#mouse:dpi", "DPI levels of a profile, with the default and the sniper level", 3.5],
  ["index.html#mouse:buttons", "What each button does, saved in the mouse with its profile", 3.5],
  ["index.html#mouse:lighting", "The mouse's lighting, shown on the mouse as you change it", 3.5],
  ["index.html#keyboard:deck", "SteelSeries Apex 3 TKL: its lighting, drawn live on the keyboard", 3.5],
  ["index.html#keyboard:keys", "Any key remapped in the keyboard's memory, here Caps Lock", 4],
];
const gif = spawnSync("ffmpeg", ["-version"], { stdio: "ignore" }).status === 0;
const tourDir = mkdtempSync(join(tmpdir(), "perihub-tour-"));
if (gif) {
  tour.forEach(([page, caption], i) => {
    const [path, hash] = page.split("#");
    shots.push([join(tourDir, `${i}.png`), `${path}?tour=${encodeURIComponent(caption)}#${hash}`, 1160, 780]);
  });
}

function chrome() {
  const names = process.env.CHROME ? [process.env.CHROME] : ["google-chrome-stable", "google-chrome", "chromium", "chromium-browser"];
  for (const name of names) {
    if (spawnSync(name, ["--version"], { stdio: "ignore" }).status === 0) return { bin: name };
  }
  if (!process.env.CHROME) {
    const others = process.env.FIREFOX ? [process.env.FIREFOX] : ["firefox", "zen-browser", "librewolf"];
    for (const name of others) {
      if (spawnSync(name, ["--version"], { stdio: "ignore" }).status === 0) return { bin: name, firefox: true };
    }
  }
  throw new Error("Chrome, Chromium or Firefox not found: set CHROME or FIREFOX");
}

// The query comes before the #, whatever the address already has.
const withSettle = (page) => page.replace(/^([^#?]*)(\?[^#]*)?/, (_m, path, query) => path + (query ? query + "&settle" : "?settle"));

const found = chrome();
const browser = found.bin;
const firefox = Boolean(found.firefox);
await build({ configFile: config, root: app, logLevel: "warn" });
// settle.js answers after two seconds: with ?settle the page's load event waits for it (Firefox, which has no time budget).
const settle = { name: "settle", configurePreviewServer(s) { s.middlewares.use("/preview/settle.js", (_req, res) => setTimeout(() => { res.setHeader("content-type", "text/javascript"); res.end(""); }, 2000)); } };
const server = await preview({ configFile: config, root: app, logLevel: "warn", plugins: [settle] });
const base = server.resolvedUrls.local[0] + "preview/";
// A profile of its own, so a Chrome the user has open is left alone.
const profile = mkdtempSync(join(tmpdir(), "perihub-shots-"));
try {
  for (const [file, page, width, height] of shots) {
    const out = isAbsolute(file) ? file : join(docs, file);
    mkdirSync(dirname(out), { recursive: true });
    // Asynchronous: the preview server runs in this process and must keep answering.
    // Firefox: one at a time, the profile folder must exist already.
    const args = firefox
      ? ["--headless", "--no-remote", "--profile", profile, "--screenshot", out, `--window-size=${width},${height}`, base + withSettle(page)]
      : [
        "--headless=new",
        "--disable-gpu",
        "--hide-scrollbars",
        "--no-first-run",
        "--force-device-scale-factor=1",
        `--user-data-dir=${profile}`,
        `--window-size=${width},${height}`,
        "--virtual-time-budget=5000",
        `--screenshot=${out}`,
        base + page,
      ];
    await promisify(execFile)(browser, args, { timeout: 60_000 });
    console.log(isAbsolute(file) ? "tour picture" : file);
  }
} finally {
  rmSync(profile, { recursive: true, force: true });
  await new Promise((done) => server.httpServer.close(done));
}

if (gif) {
  try {
    // The concat demuxer needs the last picture twice for its duration to count.
    const pictures = tour.map((t, i) => [join(tourDir, `${i}.png`), t[2]]);
    const list = pictures.map(([file, s]) => `file '${file}'\nduration ${s}`).join("\n") + `\nfile '${pictures.at(-1)[0]}'\n`;
    writeFileSync(join(tourDir, "tour.txt"), list);
    // Full size: GitHub scales it to the page, which keeps the text more readable than a smaller GIF.
    const filter = "fps=2,split[a][b];[a]palettegen=max_colors=160:stats_mode=full[p];[b][p]paletteuse=dither=none";
    const out = join(docs, "screenshots", "tour.gif");
    await promisify(execFile)("ffmpeg", ["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", join(tourDir, "tour.txt"), "-vf", filter, "-loop", "0", out]);
    console.log("screenshots/tour.gif");
  } finally {
    rmSync(tourDir, { recursive: true, force: true });
  }
} else {
  rmSync(tourDir, { recursive: true, force: true });
  console.log("ffmpeg not found: no screenshots/tour.gif");
}
