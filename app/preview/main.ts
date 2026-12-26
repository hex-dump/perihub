import { mount } from "svelte";
import App from "../src/App.svelte";
import "../src/styles.css";
import { loadLanguage } from "../src/lib/i18n/index.svelte";
import { initTheme, setAccent, setCorners, setLayout, setTheme } from "../src/lib/prefs.svelte";

// The dark theme with the orange accent whatever the colors of the computer taking the screenshots,
// unless the address asks for others (?theme=light&accent=blue), to look at them.
const query = new URLSearchParams(location.search);
setTheme((query.get("theme") ?? "dark") as Parameters<typeof setTheme>[0]);
if (query.get("layout") === "topbar") setLayout("topbar");
setAccent((query.get("accent") ?? "orange") as Parameters<typeof setAccent>[0]);
if (query.get("corners")) setCorners(query.get("corners") as Parameters<typeof setCorners>[0]);
initTheme();

// ?settle: hold the load event for a moment (a script the preview server answers late), for a browser that
// takes the screenshot at load and cannot wait on its own (Firefox, see scripts/screenshots.mjs).
if (query.has("settle")) {
  const hold = document.createElement("script");
  hold.src = "settle.js";
  document.head.append(hold);
}

// ?lang=es and ?edit=3: the language, and the profile to open on the mouse page.
await loadLanguage((query.get("lang") ?? "en") as Parameters<typeof loadLanguage>[0]);
if (query.get("edit")) {
  const timer = setInterval(() => {
    const cards = document.querySelectorAll<HTMLElement>(".profile");
    if (cards.length) (cards[Number(query.get("edit")) - 1]?.click(), clearInterval(timer));
  }, 50);
}

mount(App, { target: document.getElementById("app")! });

// ?side: the mouse seen from its side, where there is a drawing of it.
if (query.has("side")) {
  const timer = setInterval(() => {
    const b = document.querySelector<HTMLElement>(".angle button:last-child");
    if (b) (b.click(), clearInterval(timer));
  }, 100);
}

// ?open=community: click the bar's entry once the page is up, to show its panel in a screenshot.
if (query.get("open") === "community") {
  const timer = setInterval(() => {
    const b = [...document.querySelectorAll("nav button")].find((x) => x.textContent?.trim() === "Community") as HTMLElement | undefined;
    if (b) (b.click(), clearInterval(timer));
  }, 100);
}

// The single screen has no tabs any more: the part of the hash after ":" (#mouse:buttons) scrolls to that
// section, for the screenshots. keys: Caps Lock is selected, to show its remapping panel.
// [heading to scroll to, or a function that finds the element; key to select]
const SECTIONS: Record<string, [RegExp | (() => Element | null) | null, string | null]> = {
  // Buttons and DPI levels are side by side, so both would scroll to the same place: this one stays at the top.
  performance: [null, null],
  // The keyboard drawn at the top of its page, lit by the current effect.
  deck: [null, null],
  // The drawn keyboard with Caps Lock selected and its remapping panel under it.
  keymap: [() => document.querySelector(".deck-section"), "Caps Lock"],
  buttons: [/^Buttons$/, null],
  lighting: [/^Lighting$/, null],
  keys: [/^Keys & Macros$/, "Caps Lock"],
};
const section = SECTIONS[location.hash.split(":")[1] ?? ""];
if (section) {
  const [title, key] = section;
  const heading = () =>
    typeof title === "function"
      ? title()
      : title && [...document.querySelectorAll("h2")].find((h) => title.test(h.textContent?.trim() ?? ""));
  // The sticky bar of Save and Discard would cover the end of the section.
  document.head.append(Object.assign(document.createElement("style"), { textContent: "footer.row, .action-bar { display: none !important; }" }));
  let clicked = !key;
  const timer = setInterval(() => {
    // The keys answer a click once the key mapping is read (the panel then says "Select a key").
    if (!clicked && document.body.textContent?.includes("Select a key")) {
      const k = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim().startsWith(key!) && !b.disabled);
      if (k) (k.click(), (clicked = true));
    }
    heading()?.scrollIntoView({ block: "start" });
  }, 100);
  setTimeout(() => clearInterval(timer), 1800);
}
