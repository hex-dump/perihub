// DOM controller for usb-id-lookup.html.
// Zero dependencies, no storage, no cookies, no URL mutation, no network calls, textContent/createElement only.
(function (root, factory) {
  const usbId = root.PeriHubUsbId || (typeof require === "function" ? require("./usb-id.js") : null);
  const api = factory(usbId);
  root.PeriHubUsbIdLookup = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
  if (typeof document !== "undefined") {
    const start = () => api.init(document);
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", start, { once: true });
    } else {
      start();
    }
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (usbId) {
  "use strict";

  const DEVICE_REQUEST_URL = "https://github.com/hex-dump/perihub/issues/new?template=device_request.yml";
  const ISSUE_BASE_URL = "https://github.com/hex-dump/perihub/issues/";
  const DEFAULT_EXAMPLES = [
    "046d:c08b",
    "VID_1038&PID_1622",
    "046d:c539",
    "046d:b024",
    "1816",
  ];

  const TRANSPORT_LABELS = {
    usb: "USB",
    lightspeed_receiver: "LIGHTSPEED receiver",
    bluetooth: "Bluetooth",
  };

  const MATCH_TYPE_LABELS = {
    usb: "USB ID",
    bluetooth: "Bluetooth ID",
    lightspeed_wireless: "LIGHTSPEED wireless ID",
    text: "Name match",
  };

  const KIND_LABELS = {
    mouse: "Mouse",
    keyboard: "Keyboard",
    receiver: "Receiver",
  };

  // The texts of a translated page (site/build.py puts them in #usb-strings) and the way from it to the site's root.
  let strings = {};
  let siteRoot = "./";

  function t(text, ...values) {
    const found = Object.hasOwn(strings, text) ? strings[text] : text;
    return found.replace(/\{(\d)\}/g, (whole, i) => (i < values.length ? String(values[i]) : whole));
  }

  function formatLinuxAccess(linux) {
    if (!linux || typeof linux !== "object") return null;
    if (linux.kind === "interface" && Number.isInteger(linux.interface)) {
      return linux.openByDefault
        ? t("Interface {0}, opened by default", linux.interface)
        : t("Interface {0}, not opened by default", linux.interface);
    }
    if (linux.kind === "receiver_hidpp") {
      return linux.openByDefault
        ? t("Receiver HID++ interface, opened by default")
        : t("Receiver HID++ interface, not opened by default");
    }
    if (linux.kind === "whole") {
      return linux.openByDefault
        ? t("Whole device node, opened by default")
        : t("Whole device node, not opened by default");
    }
    if (linux.kind === "closed") {
      return t("Not opened by default on Linux");
    }
    return null;
  }

  function buildLookupSummary(result) {
    if (!result || !result.query || result.query.kind === "empty") {
      return {
        kind: "empty",
        count: 0,
        exactId: false,
        hasReceiver: false,
        isCollision: false,
        isSharedId: false,
        heading: t("Enter a hardware ID or model name"),
        message: t("Paste a VID:PID pair, a Windows hardware ID, a 4-character product ID, or a device name."),
      };
    }

    const q = result.query;
    if (q.kind === "conflicting") {
      return {
        kind: "conflicting",
        count: 0,
        exactId: false,
        hasReceiver: false,
        isCollision: false,
        isSharedId: false,
        heading: t("Multiple different hardware IDs found"),
        message: t("Found {0} different IDs ({1}). Search one device ID at a time.", q.pairs.length, q.pairs.join(", ")),
      };
    }
    if (q.kind === "incomplete") {
      return {
        kind: "incomplete",
        count: 0,
        exactId: false,
        hasReceiver: false,
        isCollision: false,
        isSharedId: false,
        heading: t("Hardware ID looks incomplete"),
        message: q.reason ? t(q.reason) : t("Enter a full 4-character VID and 4-character PID (for example 046d:c08b)."),
      };
    }
    if (q.kind === "malformed") {
      return {
        kind: "malformed",
        count: 0,
        exactId: false,
        hasReceiver: false,
        isCollision: false,
        isSharedId: false,
        heading: t("Hardware ID format not recognized"),
        message: q.reason ? t(q.reason) : t("VID and PID must each be 4 hexadecimal characters (0-9, a-f)."),
      };
    }

    const count = result.matches.length;
    if (count === 0) {
      return {
        kind: "no_match",
        count: 0,
        exactId: q.kind === "pair" || q.kind === "hex4",
        hasReceiver: false,
        isCollision: false,
        isSharedId: false,
        heading: t("Not found in the current catalog"),
        message: t("Not found does not mean incompatible. The device may be unlisted, connected through a wireless receiver, or use a different hardware revision."),
      };
    }

    const one = count === 1;
    const heading = q.kind === "pair"
      ? one ? t("1 match for {0}", q.key) : t("{0} matches for {1}", count, q.key)
      : q.kind === "hex4"
        ? one ? t("1 match for product ID {0}", q.value) : t("{0} matches for product ID {1}", count, q.value)
        : one ? t("1 match") : t("{0} matches", count);

    return {
      kind: "matches",
      count,
      exactId: q.kind === "pair" || q.kind === "hex4",
      hasReceiver: Boolean(result.hasReceiver),
      isCollision: Boolean(result.isCollision),
      isSharedId: Boolean(result.isSharedId),
      heading,
      message: result.sharedReason ? t(result.sharedReason) : "",
    };
  }

  function el(doc, tag, className, text) {
    const node = doc.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function toRelativeHref(page) {
    if (!page || typeof page !== "string") return null;
    if (/^[a-z][a-z0-9+.-]*:/i.test(page) || page.startsWith("//") || page.includes("..")) {
      return null;
    }
    return page.startsWith("./") || page.startsWith("/") ? page : `${siteRoot}${page}`;
  }

  function addMetaRow(doc, dl, label, valueNodeOrText) {
    const row = doc.createElement("div");
    row.append(el(doc, "dt", "", label));
    const dd = doc.createElement("dd");
    if (typeof valueNodeOrText === "string") {
      dd.textContent = valueNodeOrText;
    } else {
      dd.append(valueNodeOrText);
    }
    row.append(dd);
    dl.append(row);
  }

  function renderFallbackActions(doc, container) {
    const actions = el(doc, "div", "usb-lookup-actions");
    const browse = el(doc, "a", "button ghost", t("Search devices by name"));
    browse.href = `${siteRoot}#devices`;
    const req = el(doc, "a", "button ghost", t("Request device support"));
    req.href = DEVICE_REQUEST_URL;
    req.rel = "noopener";
    actions.append(browse, req);
    container.append(actions);
  }

  function renderNotice(doc, className, title, body) {
    const box = el(doc, "div", className);
    box.append(el(doc, "p", "usb-lookup-notice-title", title));
    if (body) box.append(el(doc, "p", "", body));
    return box;
  }

  function renderMatchCard(doc, match) {
    const card = el(doc, "article", "usb-match-card");

    const header = el(doc, "div", "usb-match-head");
    const titleWrap = el(doc, "div", "usb-match-title-wrap");
    const href = toRelativeHref(match.page);
    if (href) {
      const link = el(doc, "a", "usb-match-link", match.fullName);
      link.href = href;
      const heading = el(doc, "h3", "usb-match-title");
      heading.append(link);
      titleWrap.append(heading);
    } else {
      titleWrap.append(el(doc, "h3", "usb-match-title", match.fullName));
    }
    const kindText = t(KIND_LABELS[match.kind] || match.kind || "");
    if (kindText) {
      titleWrap.append(el(doc, "span", "usb-match-kind", kindText));
    }
    header.append(titleWrap);

    const levelBadge = el(doc, "span", "usb-match-level");
    const led = el(doc, "span", `led ${match.led || "ro"}`);
    led.setAttribute("aria-hidden", "true");
    levelBadge.append(led, doc.createTextNode(t(match.levelLabel || match.level)));
    header.append(levelBadge);
    card.append(header);

    if (match.isReceiver) {
      card.append(
        renderNotice(
          doc,
          "usb-lookup-notice usb-lookup-warning",
          t("Wireless receiver ID"),
          t("This USB ID identifies the wireless receiver dongle, not the paired mouse or keyboard model. Open the receiver page or search by your mouse or keyboard name too.")
        )
      );
    } else if (match.isSharedId && match.sharedReason) {
      card.append(
        renderNotice(
          doc,
          "usb-lookup-notice usb-lookup-warning",
          t("Shared or colliding ID"),
          t(match.sharedReason)
        )
      );
    }

    const dl = el(doc, "dl", "usb-match-meta");

    if (match.matchedId) {
      const idText = el(doc, "code", "", match.matchedId);
      const matchLabel = MATCH_TYPE_LABELS[match.matchType] ? t(MATCH_TYPE_LABELS[match.matchType]) : t("Matched ID");
      addMetaRow(doc, dl, matchLabel, idText);
    }

    if (Array.isArray(match.transports) && match.transports.length) {
      const labels = match.transports.map((name) => t(TRANSPORT_LABELS[name] || name)).join(", ");
      addMetaRow(doc, dl, t("Connection"), labels);
    }

    const linuxText = formatLinuxAccess(match.linux);
    if (linuxText) {
      addMetaRow(doc, dl, t("Linux access"), linuxText);
    }

    if (match.confirmedBy) {
      if (match.confirmedBy.issue) {
        const issueLink = el(doc, "a", "", t("Issue #{0}", match.confirmedBy.issue));
        issueLink.href = `${ISSUE_BASE_URL}${match.confirmedBy.issue}`;
        issueLink.rel = "noopener";
        addMetaRow(doc, dl, t("Confirmed by"), issueLink);
      } else if (match.confirmedBy.maintainer) {
        addMetaRow(doc, dl, t("Confirmed by"), t("Maintainer hardware test"));
      }
    }

    if (match.note) {
      const note = el(doc, "span", "", match.note);
      note.lang = "en"; // the notes of the catalog are written in English only
      addMetaRow(doc, dl, t("Notes"), note);
    }

    card.append(dl);

    if (Array.isArray(match.variantMatches) && match.variantMatches.length > 1) {
      const subWrap = el(doc, "div", "usb-match-variants");
      subWrap.append(el(doc, "p", "usb-match-variants-title", t("Matching variants for this model:")));
      const ul = el(doc, "ul", "usb-match-variant-list");
      for (const vm of match.variantMatches) {
        const li = doc.createElement("li");
        const code = el(doc, "code", "", vm.matchedId);
        const vmLed = el(doc, "span", `led ${vm.led || "ro"}`);
        vmLed.setAttribute("aria-hidden", "true");
        li.append(code, doc.createTextNode(" "), vmLed, doc.createTextNode(t(vm.levelLabel || vm.level)));
        ul.append(li);
      }
      subWrap.append(ul);
      card.append(subWrap);
    }

    return card;
  }

  function renderParsedMeta(doc, query) {
    if (!query || query.kind !== "pair") return null;
    const parts = [t("Parsed ID: {0}", query.key)];
    if (query.mi) parts.push(t("Interface: MI_{0}", query.mi.toUpperCase()));
    if (query.rev) parts.push(t("Revision: REV_{0}", query.rev.toUpperCase()));
    return el(doc, "p", "usb-lookup-parsed", parts.join(" · "));
  }

  function loadStrings(doc, rootEl) {
    siteRoot = rootEl.dataset.root || "./";
    try {
      strings = JSON.parse(doc.getElementById("usb-strings")?.textContent || "{}");
    } catch {
      strings = {};
    }
  }

  function loadCatalog(doc) {
    const dataEl = doc.getElementById("usb-catalog-data");
    if (!dataEl) return { error: t("Catalog data is missing on this page.") };
    try {
      const parsed = JSON.parse(dataEl.textContent || "");
      if (Array.isArray(parsed)) {
        if (parsed.length === 2 && Array.isArray(parsed[0]) && parsed[1] && typeof parsed[1] === "object") {
          return { models: parsed[0], levels: parsed[1] };
        }
        return { models: parsed, levels: null };
      }
      if (parsed && typeof parsed === "object" && Array.isArray(parsed.models)) {
        return { models: parsed.models, levels: parsed.levels || null };
      }
      return { error: t("Catalog data format could not be read.") };
    } catch {
      return { error: t("Catalog data could not be parsed.") };
    }
  }

  function init(doc) {
    const rootEl = doc.getElementById("usb-id-lookup");
    if (!rootEl || rootEl.dataset.usbInit === "1") return null;
    if (!usbId) return null;
    rootEl.dataset.usbInit = "1";
    loadStrings(doc, rootEl);

    const form = doc.getElementById("usb-id-form") || rootEl.querySelector("form");
    const input = doc.getElementById("usb-id-input") || rootEl.querySelector("input");
    const clearBtn = doc.getElementById("usb-id-clear") || rootEl.querySelector("[data-usb-clear]");
    const statusEl = doc.getElementById("usb-id-status") || rootEl.querySelector(".usb-lookup-status");
    const resultsEl = doc.getElementById("usb-id-results") || rootEl.querySelector(".usb-lookup-results");
    const examplesWrap = doc.getElementById("usb-id-examples") || rootEl.querySelector(".usb-lookup-examples");

    if (!input || !resultsEl) return null;

    const catalog = loadCatalog(doc);
    if (catalog.error) {
      resultsEl.replaceChildren(
        renderNotice(doc, "usb-lookup-notice usb-lookup-error", t("Lookup unavailable"), catalog.error)
      );
      if (statusEl) statusEl.textContent = catalog.error;
      return null;
    }

    let debounceTimer = null;

    function announce(text) {
      if (!statusEl) return;
      statusEl.textContent = text;
    }

    function runLookup(announceNow) {
      const parsed = usbId.parseQuery(input.value);
      const result = usbId.matchCatalog(catalog.models, parsed, catalog.levels);
      const summary = buildLookupSummary(result);
      resultsEl.replaceChildren();

      if (clearBtn) clearBtn.hidden = parsed.kind === "empty";

      if (summary.kind === "empty") {
        resultsEl.append(
          renderNotice(doc, "usb-lookup-notice", summary.heading, summary.message)
        );
        if (announceNow) announce("");
        return result;
      }

      const parsedLine = renderParsedMeta(doc, parsed);
      if (parsedLine) resultsEl.append(parsedLine);

      if (summary.kind === "conflicting") {
        const box = renderNotice(doc, "usb-lookup-notice usb-lookup-warning", summary.heading, summary.message);
        const btnRow = el(doc, "div", "usb-lookup-examples-row");
        for (const pair of parsed.pairs) {
          const btn = el(doc, "button", "button ghost", pair);
          btn.type = "button";
          btn.addEventListener("click", () => {
            input.value = pair;
            runLookup(true);
            input.focus();
          });
          btnRow.append(btn);
        }
        box.append(btnRow);
        resultsEl.append(box);
        announce(summary.heading);
        return result;
      }

      if (summary.kind === "incomplete" || summary.kind === "malformed") {
        resultsEl.append(
          renderNotice(doc, "usb-lookup-notice usb-lookup-warning", summary.heading, summary.message)
        );
        renderFallbackActions(doc, resultsEl);
        if (announceNow) announce(summary.heading);
        return result;
      }

      if (summary.kind === "no_match") {
        resultsEl.append(
          renderNotice(doc, "usb-lookup-notice", summary.heading, summary.message)
        );
        renderFallbackActions(doc, resultsEl);
        if (announceNow) announce(summary.heading);
        return result;
      }

      if (result.isCollision) {
        resultsEl.append(
          renderNotice(
            doc,
            "usb-lookup-notice usb-lookup-warning",
            t("Multiple vendors share this 4-character ID"),
            t(result.sharedReason || "")
          )
        );
      } else if (result.matches.length > 1 && parsed.kind !== "text") {
        resultsEl.append(
          renderNotice(
            doc,
            "usb-lookup-notice usb-lookup-warning",
            t("Shared hardware ID"),
            t(result.sharedReason || "")
          )
        );
      }

      const list = el(doc, "div", "usb-match-list");
      for (const match of result.matches) {
        list.append(renderMatchCard(doc, match));
      }
      resultsEl.append(list);
      if (announceNow) announce(summary.heading);
      return result;
    }

    function bindExampleButton(btn, value) {
      btn.addEventListener("click", () => {
        input.value = value;
        runLookup(true);
        input.focus();
      });
    }

    if (examplesWrap) {
      const existing = [...examplesWrap.querySelectorAll("[data-usb-example]")];
      if (existing.length) {
        for (const btn of existing) {
          bindExampleButton(btn, btn.dataset.usbExample || btn.textContent.trim());
        }
      } else {
        for (const ex of DEFAULT_EXAMPLES) {
          const btn = el(doc, "button", "button ghost usb-example-btn", ex);
          btn.type = "button";
          btn.dataset.usbExample = ex;
          bindExampleButton(btn, ex);
          examplesWrap.append(btn);
        }
      }
    }

    if (form) {
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        clearTimeout(debounceTimer);
        runLookup(true);
      });
    }

    input.addEventListener("input", () => {
      clearTimeout(debounceTimer);
      runLookup(false);
      debounceTimer = setTimeout(() => {
        const parsed = usbId.parseQuery(input.value);
        const result = usbId.matchCatalog(catalog.models, parsed, catalog.levels);
        const summary = buildLookupSummary(result);
        announce(summary.kind === "empty" ? "" : summary.heading);
      }, 300);
    });

    if (clearBtn) {
      clearBtn.addEventListener("click", () => {
        clearTimeout(debounceTimer);
        input.value = "";
        runLookup(true);
        input.focus();
      });
    }

    runLookup(false);
    return { runLookup };
  }

  return {
    DEVICE_REQUEST_URL,
    DEFAULT_EXAMPLES,
    buildLookupSummary,
    formatLinuxAccess,
    init,
  };
});
