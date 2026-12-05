import { mount } from "svelte";
import App from "../src/App.svelte";
import "../src/styles.css";
import { initTheme, setAccent, setTheme } from "../src/lib/prefs.svelte";

// The dark theme with the orange accent whatever the colors of the computer taking the screenshots,
// unless the address asks for others (?theme=light&accent=blue), to look at them.
const query = new URLSearchParams(location.search);
setTheme((query.get("theme") ?? "dark") as Parameters<typeof setTheme>[0]);
setAccent((query.get("accent") ?? "orange") as Parameters<typeof setAccent>[0]);
initTheme();

// ?settle: hold the load event for a moment (a script the preview server answers late), for a browser that
// takes the screenshot at load and cannot wait on its own (Firefox, see scripts/screenshots.mjs).
if (query.has("settle")) {
  const hold = document.createElement("script");
  hold.src = "settle.js";
  document.head.append(hold);
}

mount(App, { target: document.getElementById("app")! });

// The single screen has no tabs any more: the part of the hash after ":" (#mouse:buttons) scrolls to that
// section, for the screenshots. keys: Caps Lock is selected, to show its remapping panel.
// [heading to scroll to, key to select, the part the tour lights (see ?tour below)]
type Spot = (heading: HTMLElement | undefined) => Element | null | undefined;
const SECTIONS: Record<string, [RegExp | null, string | null, Spot]> = {
  // Buttons and DPI levels are side by side, so both would scroll to the same place: this one stays at the top.
  performance: [null, null, () => null],
  profiles: [null, null, () => document.querySelector(".profiles")],
  dpi: [/^DPI levels$/, null, (h) => h?.closest("section")],
  buttons: [/^Buttons$/, null, (h) => h?.parentElement],
  lighting: [/^Lighting$/, null, (h) => h?.parentElement],
  keys: [/^Keys & Macros$/, "Caps Lock", (h) => h?.parentElement],
  deck: [null, null, () => document.querySelector(".deck-section")],
};
// ?tour=<caption>, for the pictures of the README's tour.gif (scripts/screenshots.mjs): a line at the bottom says
// what the picture shows, and the part of the page it is about is lit while the rest is dimmed.
const caption = query.get("tour");
const section = SECTIONS[location.hash.split(":")[1] ?? ""];
if (section) {
  const [title, key, spot] = section;
  const heading = () =>
    (title ? [...document.querySelectorAll("h2")].find((h) => title.test(h.textContent?.trim() ?? "")) : undefined) as
      | HTMLElement
      | undefined;
  // The sticky bar of Save and Discard would cover the end of the section.
  const css = ["footer.row, .action-bar { display: none !important; }"];
  if (caption) {
    css.push(
      // Drawn over the page, so the page's layout is not touched: a frame around the part, a shadow over the rest.
      ".tour-spot { position: fixed; z-index: 900; pointer-events: none; border: 3px solid var(--accent); border-radius: 14px;" +
        " box-shadow: 0 0 0 200vmax rgb(0 0 0 / 0.6); }",
      ".tour-caption { position: fixed; inset: auto 0 0 0; z-index: 1000; padding: 16px 28px; background: rgb(8 9 12 / 0.94);" +
        " border-top: 3px solid var(--accent); color: #fff; font-size: 21px; font-weight: 600; letter-spacing: 0.01em; }",
    );
    document.body.append(Object.assign(document.createElement("div"), { className: "tour-caption", textContent: caption }));
  }
  const frame = Object.assign(document.createElement("div"), { className: "tour-spot", hidden: true });
  if (caption) document.body.append(frame);
  document.head.append(Object.assign(document.createElement("style"), { textContent: css.join("\n") }));
  let clicked = !key;
  const timer = setInterval(() => {
    // The keys answer a click once the key mapping is read (the panel then says "Select a key").
    if (!clicked && document.body.textContent?.includes("Select a key")) {
      const k = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim().startsWith(key!) && !b.disabled);
      if (k) (k.click(), (clicked = true));
    }
    const h = heading();
    h?.scrollIntoView({ block: "start" });
    const lit = caption ? spot(h) : null;
    if (lit) {
      const r = lit.getBoundingClientRect();
      const pad = 8;
      Object.assign(frame.style, {
        left: `${r.left - pad}px`,
        top: `${r.top - pad}px`,
        width: `${r.width + 2 * pad}px`,
        height: `${r.height + 2 * pad}px`,
      });
      frame.hidden = false;
    }
  }, 100);
  setTimeout(() => clearInterval(timer), 1800);
}
