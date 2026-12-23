// Keyboard event tester for PeriHub's website.
// Privacy: keeps only currently held keys and aggregate counters. Never logs typed sequences or history.
// Zero dependencies, no storage, no cookies, no network calls, textContent/createElement only.
(function (root, factory) {
  const api = factory();
  root.PeriHubKeyboardTester = api;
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
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  const MODIFIER_ORDER = [
    "ControlLeft",
    "ControlRight",
    "ShiftLeft",
    "ShiftRight",
    "AltLeft",
    "AltRight",
    "MetaLeft",
    "MetaRight",
  ];

  const MODIFIER_CODE_SET = new Set(MODIFIER_ORDER);

  function interpolate(text, values) {
    return text.replace(/\{(\d)\}/g, (whole, i) => (i < values.length ? String(values[i]) : whole));
  }

  function defaultT(text, ...values) {
    return interpolate(text, values);
  }

  function makeTranslator(strings) {
    const table = strings && typeof strings === "object" && !Array.isArray(strings) ? strings : {};
    return function t(text, ...values) {
      const found = Object.hasOwn(table, text) && typeof table[text] === "string" ? table[text] : text;
      return interpolate(found, values);
    };
  }

  function loadStrings(doc) {
    try {
      const node = doc && typeof doc.getElementById === "function" ? doc.getElementById("tool-strings") : null;
      const parsed = JSON.parse((node && node.textContent) || "{}");
      return makeTranslator(parsed);
    } catch {
      return defaultT;
    }
  }

  function modifierLabel(code, t) {
    switch (code) {
      case "ControlLeft": return t("Left Ctrl");
      case "ControlRight": return t("Right Ctrl");
      case "ShiftLeft": return t("Left Shift");
      case "ShiftRight": return t("Right Shift");
      case "AltLeft": return t("Left Alt");
      case "AltRight": return t("Right Alt");
      case "MetaLeft": return t("Left Meta");
      case "MetaRight": return t("Right Meta");
      default: return "";
    }
  }

  const SCROLL_KEYS = new Set([
    " ",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
    "PageUp",
    "PageDown",
  ]);

  function formatKeyLabel(code, key, location, translator) {
    const t = typeof translator === "function" ? translator : defaultT;
    const mod = code ? modifierLabel(code, t) : "";
    if (mod) return mod;
    if ((!code || code === "Unidentified") && key) {
      if (key === "Control" || key === "Shift" || key === "Alt" || key === "Meta") {
        if (location === 1 || location === 2) {
          return modifierLabel(`${key}${location === 1 ? "Left" : "Right"}`, t);
        }
        return key === "Control" ? "Ctrl" : key;
      }
      if (key === "Unidentified") return t("Unidentified key");
      return t("Unidentified ({0})", key);
    }
    if (!code || code === "Unidentified") return t("Unidentified key");
    return code;
  }

  function makeKeyId(code, key, location) {
    if (code && code !== "Unidentified") return code;
    return `Unidentified:${key || "unknown"}:${Number.isInteger(location) ? location : 0}`;
  }

  function shouldPreventDefault(event) {
    if (!event) return false;
    // Never intercept Tab, Escape, function keys, or modifier shortcuts used by the browser/OS.
    if (event.ctrlKey || event.altKey || event.metaKey) return false;
    if (event.key === "Tab" || event.code === "Tab") return false;
    if (event.key === "Escape" || event.code === "Escape") return false;
    if (typeof event.code === "string" && /^F\d{1,2}$/.test(event.code)) return false;
    return SCROLL_KEYS.has(event.key);
  }

  function createKeyboardTesterState(translator) {
    const t = typeof translator === "function" ? translator : defaultT;
    let active = false;
    const held = new Map();
    let freshPressCount = 0;
    let repeatCount = 0;
    let releaseCount = 0;
    let unidentifiedCount = 0;
    let lastEvent = null;
    let lastNotice = t("Keyboard test is stopped. Activate the test area to start.");

    function start() {
      active = true;
      lastNotice = t("Keyboard test is active. Press Escape or Tab out to stop.");
    }

    function stop(reason) {
      active = false;
      held.clear();
      lastNotice = reason || t("Keyboard test stopped.");
    }

    function clearHeld(reason) {
      const count = held.size;
      if (count === 0) return 0;
      held.clear();
      lastNotice = reason || t("Held keys cleared after focus changed.");
      return count;
    }

    function keyDown(event) {
      if (!active || !event) return { handled: false, exit: false };

      const code = typeof event.code === "string" ? event.code : "";
      const key = typeof event.key === "string" ? event.key : "";
      const location = Number.isInteger(event.location) ? event.location : 0;
      const repeat = Boolean(event.repeat);

      if (code === "Escape" || key === "Escape") {
        stop(t("Keyboard test stopped with Escape."));
        return { handled: true, exit: true };
      }

      const unidentified = !code || code === "Unidentified" || key === "Unidentified";
      const id = makeKeyId(code, key, location);
      const displayName = formatKeyLabel(code, key, location, t);
      const entry = {
        id,
        code: code || t("(empty)"),
        key: key || t("(empty)"),
        location,
        unidentified,
        displayName,
      };

      if (repeat) {
        repeatCount += 1;
        if (!held.has(id)) held.set(id, entry);
      } else if (!held.has(id)) {
        freshPressCount += 1;
        if (unidentified) unidentifiedCount += 1;
        held.set(id, entry);
      }

      // Keep only the single most recent event descriptor; never store a sequence or history.
      lastEvent = {
        code: entry.code,
        key: entry.key,
        location: entry.location,
        repeat,
        unidentified,
        displayName,
      };

      return { handled: true, exit: false };
    }

    function keyUp(event) {
      if (!active || !event) return { handled: false };
      const code = typeof event.code === "string" ? event.code : "";
      const key = typeof event.key === "string" ? event.key : "";
      const location = Number.isInteger(event.location) ? event.location : 0;
      const id = makeKeyId(code, key, location);

      if (!held.has(id)) return { handled: false };
      held.delete(id);
      releaseCount += 1;
      return { handled: true };
    }

    function reset() {
      held.clear();
      freshPressCount = 0;
      repeatCount = 0;
      releaseCount = 0;
      unidentifiedCount = 0;
      lastEvent = null;
      lastNotice = t("Keyboard counters cleared.");
    }

    function snapshot() {
      const heldKeys = [...held.values()].map((entry) => ({ ...entry }));
      const modifiers = [];
      const others = [];
      for (const modCode of MODIFIER_ORDER) {
        if (held.has(modCode)) modifiers.push(modifierLabel(modCode, t));
      }
      for (const entry of heldKeys) {
        if (!MODIFIER_CODE_SET.has(entry.id)) others.push(entry.displayName);
      }
      return {
        active,
        heldKeys,
        heldCount: heldKeys.length,
        modifierSummary: modifiers.join(" + "),
        activeCombo: [...modifiers, ...others].join(" + "),
        freshPressCount,
        repeatCount,
        releaseCount,
        unidentifiedCount,
        lastEvent: lastEvent ? { ...lastEvent } : null,
        lastNotice,
      };
    }

    return {
      start,
      stop,
      clearHeld,
      keyDown,
      keyUp,
      reset,
      snapshot,
    };
  }

  function el(doc, tag, className, text) {
    const node = doc.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function formatLocation(loc, t) {
    if (loc === 1) return t("Left (1)");
    if (loc === 2) return t("Right (2)");
    if (loc === 3) return t("Numpad (3)");
    return t("Standard (0)");
  }

  function init(doc) {
    const rootEl = doc.getElementById("keyboard-tester");
    if (!rootEl || rootEl.dataset.testerInit === "1") return null;
    rootEl.dataset.testerInit = "1";
    const t = loadStrings(doc);

    const startBtn = doc.getElementById("keyboard-test-start") || rootEl.querySelector("[data-keyboard-start]");
    const resetBtn = doc.getElementById("keyboard-test-reset") || rootEl.querySelector("[data-keyboard-reset]");
    const zone = doc.getElementById("keyboard-test-zone") || rootEl.querySelector("[data-keyboard-zone]");
    const statusEl = doc.getElementById("keyboard-test-status") || rootEl.querySelector("[data-keyboard-status]");
    const heldEl = doc.getElementById("keyboard-held-keys") || rootEl.querySelector("[data-keyboard-held]");
    const comboEl = doc.getElementById("keyboard-combo") || rootEl.querySelector("[data-keyboard-combo]");
    const lastCodeEl = doc.getElementById("keyboard-last-code") || rootEl.querySelector("[data-last-code]");
    const lastKeyEl = doc.getElementById("keyboard-last-key") || rootEl.querySelector("[data-last-key]");
    const lastLocEl = doc.getElementById("keyboard-last-location") || rootEl.querySelector("[data-last-location]");
    const lastRepeatEl = doc.getElementById("keyboard-last-repeat") || rootEl.querySelector("[data-last-repeat]");
    const freshEl = doc.getElementById("keyboard-fresh-count") || rootEl.querySelector("[data-fresh-count]");
    const repeatEl = doc.getElementById("keyboard-repeat-count") || rootEl.querySelector("[data-repeat-count]");
    const releaseEl = doc.getElementById("keyboard-release-count") || rootEl.querySelector("[data-release-count]");
    const unidentifiedEl = doc.getElementById("keyboard-unidentified-count") || rootEl.querySelector("[data-unidentified-count]");
    const modifiersWrap = doc.getElementById("keyboard-modifiers") || rootEl.querySelector("[data-keyboard-modifiers]");
    const modifierTiles = modifiersWrap ? [...modifiersWrap.querySelectorAll("[data-code]")] : [];

    if (!zone || !startBtn) return null;

    const state = createKeyboardTesterState(t);

    function render(announceStatus) {
      const snap = state.snapshot();
      zone.classList.toggle("is-active", snap.active);
      zone.dataset.active = snap.active ? "true" : "false";
      startBtn.setAttribute("aria-pressed", String(snap.active));
      startBtn.textContent = snap.active ? t("Stop keyboard test") : t("Start keyboard test");

      if (heldEl) {
        heldEl.replaceChildren();
        if (snap.heldKeys.length === 0) {
          heldEl.append(el(doc, "span", "tester-empty", snap.active ? t("No keys held right now.") : t("Inactive")));
        } else {
          for (const k of snap.heldKeys) {
            const chip = el(doc, "span", k.unidentified ? "key-chip is-unidentified" : "key-chip", k.displayName);
            heldEl.append(chip);
          }
        }
      }

      if (comboEl) comboEl.textContent = snap.activeCombo || t("None");
      if (lastCodeEl) lastCodeEl.textContent = snap.lastEvent ? snap.lastEvent.code : t("None");
      if (lastKeyEl) lastKeyEl.textContent = snap.lastEvent ? (snap.lastEvent.key === " " ? t("Space") : snap.lastEvent.key) : t("None");
      if (lastLocEl) lastLocEl.textContent = snap.lastEvent ? formatLocation(snap.lastEvent.location, t) : t("None");
      if (lastRepeatEl) lastRepeatEl.textContent = snap.lastEvent ? (snap.lastEvent.repeat ? t("Yes (repeat)") : t("No (fresh)")) : t("None");
      if (freshEl) freshEl.textContent = String(snap.freshPressCount);
      if (repeatEl) repeatEl.textContent = String(snap.repeatCount);
      if (releaseEl) releaseEl.textContent = String(snap.releaseCount);
      if (unidentifiedEl) unidentifiedEl.textContent = String(snap.unidentifiedCount);

      if (modifierTiles.length) {
        const heldCodes = new Set(snap.heldKeys.map((k) => k.code));
        for (const tile of modifierTiles) {
          const pressed = heldCodes.has(tile.dataset.code);
          tile.dataset.pressed = pressed ? "true" : "false";
          tile.classList.toggle("is-pressed", pressed);
          const badge = tile.querySelector('[data-role="state"]');
          if (badge) badge.textContent = pressed ? t("Pressed") : t("Released");
        }
      }

      if (announceStatus && statusEl) {
        statusEl.textContent = snap.lastNotice;
      }
    }

    startBtn.addEventListener("click", () => {
      if (state.snapshot().active) {
        state.stop(t("Keyboard test stopped."));
        render(true);
      } else {
        state.start();
        zone.tabIndex = 0;
        zone.focus();
        render(true);
      }
    });

    zone.addEventListener("keydown", (event) => {
      if (!state.snapshot().active) return;
      if (shouldPreventDefault(event)) {
        event.preventDefault();
      }
      const res = state.keyDown(event);
      if (res.exit) {
        render(true);
        // The page scrolls smoothly (style.css): a plain focus() would keep moving Reset counters under the
        // pointer for a moment, and a quick click would miss it. Jump to the button instead.
        startBtn.focus({ preventScroll: true });
        if (typeof startBtn.scrollIntoView === "function") {
          startBtn.scrollIntoView({ block: "nearest", behavior: "instant" });
        }
        return;
      }
      if (res.handled) render(false);
    });

    zone.addEventListener("keyup", (event) => {
      if (!state.snapshot().active) return;
      const res = state.keyUp(event);
      if (res.handled) render(false);
    });

    zone.addEventListener("focusout", (event) => {
      if (!state.snapshot().active) return;
      const next = event.relatedTarget;
      if (next && (zone.contains(next) || next === startBtn || next === resetBtn)) {
        return;
      }
      state.stop(t("Keyboard test stopped when focus left the test area."));
      render(true);
    });

    const win = doc.defaultView || (typeof window !== "undefined" ? window : null);
    if (win) {
      win.addEventListener("blur", () => {
        if (state.clearHeld(t("Window lost focus. Held keys cleared.")) > 0) {
          render(true);
        }
      });
    }
    doc.addEventListener("visibilitychange", () => {
      if (doc.hidden && state.clearHeld(t("Tab switched. Held keys cleared.")) > 0) {
        render(true);
      }
    });

    if (resetBtn) {
      resetBtn.addEventListener("click", () => {
        state.reset();
        render(true);
        if (state.snapshot().active) zone.focus();
      });
    }

    render(false);
    return { state, render };
  }

  return {
    MODIFIER_ORDER,
    formatKeyLabel,
    shouldPreventDefault,
    createKeyboardTesterState,
    init,
  };
});
