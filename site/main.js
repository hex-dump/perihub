// Shows the download for the visitor's system only. Without JavaScript, or on a system it does not
// recognize, both buttons stay visible.
(function () {
  const ua = navigator.userAgent;
  // iPadOS says it is a Mac: a touch screen tells them apart.
  const mobile = /Android|iPhone|iPad|iPod|Mobi/i.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1);
  const os = mobile ? "mobile" : /Windows/.test(ua) ? "windows" : /Mac OS X|Macintosh/.test(ua) ? "mac" : /Linux|X11|CrOS/.test(ua) ? "linux" : "";

  // The pages written for a search show the note about the unsigned Windows installer only to Windows visitors.
  if (os) document.documentElement.dataset.os = os;

  const buttons = document.querySelector(".os-buttons");
  if (!buttons) return; // pages without downloads, like the privacy policy
  const show = (selector) => (document.querySelector(selector).hidden = false);

  if (os === "windows") {
    buttons.querySelector('[data-os="linux"]').hidden = true;
  } else if (os === "linux") {
    buttons.hidden = true;
    show(".linux-choices");
    // In the Download section too, the visitor's system comes first.
    const linux = document.getElementById("linux");
    if (linux) linux.parentElement.prepend(linux);
  } else if (os === "mobile") {
    buttons.hidden = true;
    show(".mobile-note");
  } else if (os === "mac") {
    buttons.hidden = true;
    show(".mac-note");
  }
})();

// Copy buttons: on every page, also those without downloads (the press kit).
(function () {
  // Clipboard access is often missing in the in-app browsers of social apps: the link stays visible
  // and selectable as text either way. The result goes in a status line next to the button, so
  // screen readers announce it too.
  // A link sits next to its button (.copy-row). A text of the press kit is the paragraphs of its .blurb, copied with a
  // blank line between them; its button has an empty data-copy.
  document.querySelectorAll("[data-copy]").forEach((button) => {
    const box = button.closest(".blurb") || button.parentElement;
    const source = box.querySelector(".url, .blurb-text");
    const status = box.querySelector(".copy-status");
    const text = () =>
      button.dataset.copy || [...source.querySelectorAll("p")].map((p) => p.textContent.replace(/\s+/g, " ").trim()).join("\n\n");
    let timer;
    button.addEventListener("click", async () => {
      clearTimeout(timer);
      let message;
      try {
        await navigator.clipboard.writeText(text());
        message = button.dataset.copied || "Copied";
      } catch {
        const range = document.createRange();
        range.selectNodeContents(source);
        const selection = getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        message = button.dataset.selected || "Link selected: copy it from the menu";
      }
      status.textContent = "";
      requestAnimationFrame(() => (status.textContent = message));
      timer = setTimeout(() => (status.textContent = ""), 4000);
    });
  });
})();

// On narrow screens the header links are in a popover: close it when a link is picked. Browsers
// without popovers (older iPhones, and the in-app browsers that use their engine) get the same menu
// opened and closed by this script.
(function () {
  const menu = document.getElementById("site-menu");
  const button = document.querySelector(".menu-button");
  if (!menu || !button) return;
  if ("popover" in HTMLElement.prototype) {
    menu.addEventListener("click", (event) => {
      if (event.target.closest("a") && menu.matches(":popover-open")) menu.hidePopover();
    });
    return;
  }
  document.documentElement.classList.add("no-popover");
  button.setAttribute("aria-expanded", "false");
  const toggle = (open) => {
    menu.classList.toggle("open", open);
    button.setAttribute("aria-expanded", String(open));
  };
  button.addEventListener("click", () => toggle(!menu.classList.contains("open")));
  menu.addEventListener("click", (event) => event.target.closest("a") && toggle(false));
  document.addEventListener("keydown", (event) => event.key === "Escape" && toggle(false));
})();

// Devices: find a model by name. Brand rows start closed; while searching, the rows with a match open
// by themselves and close again when the search is cleared, unless the visitor opened them. Without
// JavaScript the search stays hidden and every brand row opens on click.
(function () {
  const finder = document.querySelector(".finder");
  if (!finder) return;
  finder.hidden = false;
  const input = document.getElementById("device-search");
  const status = finder.querySelector(".finder-status");
  const rows = [...document.querySelectorAll(".brand-row")];
  const groups = document.querySelectorAll(".level-group");
  const empty = document.querySelector(".finder-empty");
  const usbId = globalThis.PeriHubUsbId;
  if (!usbId) return;
  // "G 703", "g703" and "G-703" find the same mouse (shared with usb-id-lookup.html via usb-id.js).
  const norm = usbId.normText;
  const [catalogue, labels] = JSON.parse(finder.dataset.index || "[{},{}]");
  const links = finder.querySelector(".finder-links");
  const index = new Map(Object.entries(catalogue).map(([name, [brand, page, levels, aliases]]) => [
    name, { name, page, full: norm(brand + name), aliases: aliases.map(norm), ids: Object.entries(levels) },
  ]));
  const devices = [...document.querySelectorAll(".dev")].map((el) => ({
    el,
    models: el.dataset.models ? el.dataset.models.split("|") : [],
    text: norm(el.closest(".brand-row").querySelector(".brand-name").textContent + el.textContent + el.dataset.keys),
    match: el.querySelector(".dev-match"),
  }));
  let announce;

  function statusForInvalid(parsed) {
    if (parsed.kind === "conflicting") {
      return `Conflicting hardware IDs (${parsed.pairs.join(", ")}). Enter one ID at a time.`;
    }
    if (parsed.kind === "incomplete") return parsed.reason || "Incomplete hardware ID.";
    if (parsed.kind === "malformed") return parsed.reason || "Malformed hardware ID.";
    return "";
  }

  function update() {
    const parsed = usbId.parseQuery(input.value);
    const hasQuery = parsed.kind !== "empty";
    const invalidMsg = statusForInvalid(parsed);
    const query = parsed.kind === "text" ? parsed.normalized : parsed.kind === "hex4" ? parsed.value : parsed.kind === "pair" ? parsed.key : "";
    const hits = new Map();
    let shown = 0;
    for (const d of devices) {
      const models = hasQuery && !invalidMsg ? d.models.filter((name) => {
        const entry = index.get(name);
        const res = usbId.matchFinderEntry(entry, parsed);
        if (!res.matched) return false;
        if (entry) hits.set(name, { page: entry.page, variant: res.variant });
        return true;
      }) : [];
      const visible = !hasQuery || (!invalidMsg && (models.length > 0 || (parsed.kind === "text" && query && d.text.includes(query))));
      d.el.hidden = !visible;
      // Name the models of a family that match, so "G703" shows up inside "26 more G mice".
      const named = visible && models.length > 0 && !(d.models.length === 1 && models.length === 1);
      d.match.hidden = !named;
      if (named) {
        const list = models.slice(0, 6).join(", ");
        d.match.textContent = `Matches: ${list}${models.length > 6 ? ` and ${models.length - 6} more` : ""}`;
      }
      shown += visible;
    }
    links.replaceChildren();
    // Exact IDs take precedence over a family row with a different support level.
    const exact = [...hits.values()].some((hit) => hit.variant);
    document.querySelector(".catalogue").hidden = exact;
    const summary = document.querySelector(".catalogue-summary");
    if (summary) summary.hidden = hasQuery;
    status.classList.toggle("visually-hidden", exact);
    links.hidden = !hits.size || (hits.size > 6 && !exact);
    if (!links.hidden) {
      for (const [name, { page, variant }] of hits) {
        const link = document.createElement("a");
        link.href = page;
        link.textContent = variant ? name + " · " + variant[0] + " · " + labels[variant[1]] : name;
        links.append(link);
      }
    }
    let brands = 0;
    for (const row of rows) {
      const has = !!row.querySelector(".dev:not([hidden])");
      row.hidden = !has;
      brands += has;
      if (hasQuery && !invalidMsg && has && !row.open) {
        row.open = true;
        row.dataset.auto = "";
      } else if ((!hasQuery || invalidMsg || !has) && "auto" in row.dataset) {
        row.open = false;
        delete row.dataset.auto;
      }
    }
    groups.forEach((group) => (group.hidden = !group.querySelector(".brand-row:not([hidden])")));
    empty.hidden = shown > 0 || Boolean(invalidMsg);
    // Said once the typing pauses, not at every key.
    clearTimeout(announce);
    announce = setTimeout(() => {
      status.textContent = invalidMsg
        ? invalidMsg
        : exact
          ? [...links.children].map((link) => link.textContent).join(", ")
          : !hasQuery
            ? ""
            : shown === 0
              ? "No matches"
              : `${shown} ${shown === 1 ? "entry" : "entries"} in ${brands} ${brands === 1 ? "brand" : "brands"}, opened below`;
    }, 400);
  }
  input.addEventListener("input", update);
  if (input.value) update();
  // A row the visitor opens or closes is theirs: the search leaves it as it is.
  rows.forEach((row) => row.querySelector("summary").addEventListener("click", () => delete row.dataset.auto));

  // A link to a brand row, or to something inside one (like #logitech), opens it.
  function openTarget() {
    const target = location.hash.length > 1 && document.getElementById(decodeURIComponent(location.hash.slice(1)));
    for (let el = target; el; el = el.parentElement.closest("details")) {
      if (el.matches("details")) el.open = true;
      if (!el.parentElement) break;
    }
  }
  addEventListener("hashchange", openTarget);
  openTarget();
})();

// Without scripts the five screenshots remain a captioned gallery.
(function () {
  const controls = document.querySelector(".tour-controls");
  if (!controls) return;
  const buttons = [...controls.querySelectorAll("button")];
  const shots = [...document.querySelectorAll(".screens figure")];
  if (buttons.length !== shots.length) return;
  function show(index) {
    buttons.forEach((button, i) => button.setAttribute("aria-pressed", String(i === index)));
    shots.forEach((shot, i) => { shot.hidden = i !== index; });
  }
  let selected = 0;
  buttons.forEach((button, i) => button.addEventListener("click", async () => {
    selected = i;
    const image = shots[i].querySelector("img");
    image.loading = "eager";
    // Keep the previous frame until the selected picture is ready, even on quick clicks.
    try {
      await image.decode();
    } catch {
      // A failed request still has an alt text and a caption.
    }
    if (selected === i) show(i);
  }));
  show(0);
  controls.hidden = false;
})();

// Let the language links work without JavaScript, including on local copies.
const languages = document.querySelector(".lang-switch details");
if (languages) {
  document.addEventListener("click", (event) => {
    if (!languages.contains(event.target)) languages.open = false;
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && languages.open) {
      languages.open = false;
      languages.querySelector("summary").focus();
    }
  });
}

// Keep every model link accessible when JavaScript is unavailable.
(function () {
  const box = document.querySelector(".brand-filter");
  if (!box) return;
  const input = box.querySelector("input");
  const status = box.querySelector("[role=status]");
  const fallback = box.querySelector(".brand-fallback");
  const normalize = (s) => s.normalize("NFKC").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  const groups = [...document.querySelectorAll("#models .level")].map((group) => ({
    group,
    count: group.querySelector(".brand-total"),
    models: [...group.querySelectorAll("[data-names]")].map((el) => ({
      el, names: el.dataset.names.split("|").map(normalize),
    })),
  }));
  const size = groups.reduce((sum, group) => sum + group.models.length, 0);
  function filter() {
    const query = normalize(input.value);
    let total = 0;
    for (const { group, count, models } of groups) {
      let matches = 0;
      for (const { el, names } of models) {
        el.hidden = !names.some((name) => name.includes(query));
        if (!el.hidden) matches++;
      }
      group.hidden = !matches;
      count.textContent = matches;
      total += matches;
    }
    box.classList.toggle("filtering", Boolean(query));
    fallback.hidden = total > 0;
    status.textContent = !query ? "" : total ? total + " / " + size : status.dataset.empty;
  }
  input.addEventListener("input", filter);
  window.addEventListener("pageshow", filter);
  box.hidden = false;
  filter();
})();
