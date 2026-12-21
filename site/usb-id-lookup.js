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

  function formatLinuxAccess(linux) {
    if (!linux || typeof linux !== "object") return null;
    if (linux.kind === "interface" && Number.isInteger(linux.interface)) {
      return linux.openByDefault
        ? `Interface ${linux.interface}, opened by default`
        : `Interface ${linux.interface}, not opened by default`;
    }
    if (linux.kind === "receiver_hidpp") {
      return linux.openByDefault
        ? "Receiver HID++ interface, opened by default"
        : "Receiver HID++ interface, not opened by default";
    }
    if (linux.kind === "whole") {
      return linux.openByDefault
        ? "Whole device node, opened by default"
        : "Whole device node, not opened by default";
    }
    if (linux.kind === "closed") {
      return "Not opened by default on Linux";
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
        heading: "Enter a hardware ID or model name",
        message: "Paste a VID:PID pair, a Windows hardware ID, a 4-character product ID, or a device name.",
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
        heading: "Multiple different hardware IDs found",
        message: `Found ${q.pairs.length} different IDs (${q.pairs.join(", ")}). Search one device ID at a time.`,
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
        heading: "Hardware ID looks incomplete",
        message: q.reason || "Enter a full 4-character VID and 4-character PID (for example 046d:c08b).",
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
        heading: "Hardware ID format not recognized",
        message: q.reason || "VID and PID must each be 4 hexadecimal characters (0-9, a-f).",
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
        heading: "Not found in the current catalog",
        message: "Not found does not mean incompatible. The device may be unlisted, connected through a wireless receiver, or use a different hardware revision.",
      };
    }

    const noun = count === 1 ? "match" : "matches";
    const heading = q.kind === "pair"
      ? `${count} ${noun} for ${q.key}`
      : q.kind === "hex4"
        ? `${count} ${noun} for product ID ${q.value}`
        : `${count} ${noun}`;

    return {
      kind: "matches",
      count,
      exactId: q.kind === "pair" || q.kind === "hex4",
      hasReceiver: Boolean(result.hasReceiver),
      isCollision: Boolean(result.isCollision),
      isSharedId: Boolean(result.isSharedId),
      heading,
      message: result.sharedReason || "",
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
    return page.startsWith("./") || page.startsWith("/") ? page : `./${page}`;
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
    const browse = el(doc, "a", "button ghost", "Search devices by name");
    browse.href = "./#devices";
    const req = el(doc, "a", "button ghost", "Request device support");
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
    const kindText = KIND_LABELS[match.kind] || match.kind;
    if (kindText) {
      titleWrap.append(el(doc, "span", "usb-match-kind", kindText));
    }
    header.append(titleWrap);

    const levelBadge = el(doc, "span", "usb-match-level");
    const led = el(doc, "span", `led ${match.led || "ro"}`);
    led.setAttribute("aria-hidden", "true");
    levelBadge.append(led, doc.createTextNode(match.levelLabel || match.level));
    header.append(levelBadge);
    card.append(header);

    if (match.isReceiver) {
      card.append(
        renderNotice(
          doc,
          "usb-lookup-notice usb-lookup-warning",
          "Wireless receiver ID",
          "This USB ID identifies the wireless receiver dongle, not the paired mouse or keyboard model. Open the receiver page or search by your mouse or keyboard name too."
        )
      );
    } else if (match.isSharedId && match.sharedReason) {
      card.append(
        renderNotice(
          doc,
          "usb-lookup-notice usb-lookup-warning",
          "Shared or colliding ID",
          match.sharedReason
        )
      );
    }

    const dl = el(doc, "dl", "usb-match-meta");

    if (match.matchedId) {
      const idText = el(doc, "code", "", match.matchedId);
      const matchLabel = MATCH_TYPE_LABELS[match.matchType] || "Matched ID";
      addMetaRow(doc, dl, matchLabel, idText);
    }

    if (Array.isArray(match.transports) && match.transports.length) {
      const labels = match.transports.map((t) => TRANSPORT_LABELS[t] || t).join(", ");
      addMetaRow(doc, dl, "Connection", labels);
    }

    const linuxText = formatLinuxAccess(match.linux);
    if (linuxText) {
      addMetaRow(doc, dl, "Linux access", linuxText);
    }

    if (match.confirmedBy) {
      if (match.confirmedBy.issue) {
        const issueLink = el(doc, "a", "", `Issue #${match.confirmedBy.issue}`);
        issueLink.href = `${ISSUE_BASE_URL}${match.confirmedBy.issue}`;
        issueLink.rel = "noopener";
        addMetaRow(doc, dl, "Confirmed by", issueLink);
      } else if (match.confirmedBy.maintainer) {
        addMetaRow(doc, dl, "Confirmed by", "Maintainer hardware test");
      }
    }

    if (match.note) {
      addMetaRow(doc, dl, "Notes", match.note);
    }

    card.append(dl);

    if (Array.isArray(match.variantMatches) && match.variantMatches.length > 1) {
      const subWrap = el(doc, "div", "usb-match-variants");
      subWrap.append(el(doc, "p", "usb-match-variants-title", "Matching variants for this model:"));
      const ul = el(doc, "ul", "usb-match-variant-list");
      for (const vm of match.variantMatches) {
        const li = doc.createElement("li");
        const code = el(doc, "code", "", vm.matchedId);
        const vmLed = el(doc, "span", `led ${vm.led || "ro"}`);
        vmLed.setAttribute("aria-hidden", "true");
        li.append(code, doc.createTextNode(" "), vmLed, doc.createTextNode(vm.levelLabel || vm.level));
        ul.append(li);
      }
      subWrap.append(ul);
      card.append(subWrap);
    }

    return card;
  }

  function renderParsedMeta(doc, query) {
    if (!query || query.kind !== "pair") return null;
    const parts = [`Parsed ID: ${query.key}`];
    if (query.mi) parts.push(`Interface: MI_${query.mi.toUpperCase()}`);
    if (query.rev) parts.push(`Revision: REV_${query.rev.toUpperCase()}`);
    return el(doc, "p", "usb-lookup-parsed", parts.join(" · "));
  }

  function loadCatalog(doc) {
    const dataEl = doc.getElementById("usb-catalog-data");
    if (!dataEl) return { error: "Catalog data is missing on this page." };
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
      return { error: "Catalog data format could not be read." };
    } catch {
      return { error: "Catalog data could not be parsed." };
    }
  }

  function init(doc) {
    const rootEl = doc.getElementById("usb-id-lookup");
    if (!rootEl || rootEl.dataset.usbInit === "1") return null;
    if (!usbId) return null;
    rootEl.dataset.usbInit = "1";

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
        renderNotice(doc, "usb-lookup-notice usb-lookup-error", "Lookup unavailable", catalog.error)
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
            "Multiple vendors share this 4-character ID",
            result.sharedReason
          )
        );
      } else if (result.matches.length > 1 && parsed.kind !== "text") {
        resultsEl.append(
          renderNotice(
            doc,
            "usb-lookup-notice usb-lookup-warning",
            "Shared hardware ID",
            result.sharedReason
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
