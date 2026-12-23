// Mouse button and scroll wheel tester for PeriHub's website.
// Zero dependencies, no storage, no cookies, no network calls, textContent/createElement only.
(function (root, factory) {
  const api = factory();
  root.PeriHubMouseTester = api;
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

  const BUTTON_DEFS = [
    { id: 0, label: "Left button", short: "Button 0" },
    { id: 1, label: "Middle button", short: "Button 1" },
    { id: 2, label: "Right button", short: "Button 2" },
    { id: 3, label: "Back button", short: "Button 3" },
    { id: 4, label: "Forward button", short: "Button 4" },
  ];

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

  function buttonLabel(id, t) {
    switch (id) {
      case 0: return t("Left button");
      case 1: return t("Middle button");
      case 2: return t("Right button");
      case 3: return t("Back button");
      case 4: return t("Forward button");
      default: return "";
    }
  }

  function createMouseTesterState(translator) {
    const t = typeof translator === "function" ? translator : defaultT;
    const buttons = BUTTON_DEFS.map((def) => ({
      id: def.id,
      label: buttonLabel(def.id, t),
      short: def.short,
      pressed: false,
      downCount: 0,
      upCount: 0,
    }));
    const pressedSet = new Set();
    const wheelState = {
      up: 0,
      down: 0,
      left: 0,
      right: 0,
      events: 0,
      lastDeltaX: 0,
      lastDeltaY: 0,
    };
    let cancelledCount = 0;
    let ignoredNonMouseCount = 0;
    let lastNotice = "";

    function isMousePointer(pointerType) {
      return !pointerType || pointerType === "mouse";
    }

    function press(button, pointerType) {
      if (!isMousePointer(pointerType)) {
        ignoredNonMouseCount += 1;
        return { handled: false, reason: "non_mouse" };
      }
      if (!Number.isInteger(button) || button < 0 || button > 4) {
        return { handled: false, reason: "unsupported_button" };
      }
      const entry = buttons[button];
      if (!pressedSet.has(button)) {
        pressedSet.add(button);
        entry.pressed = true;
        entry.downCount += 1;
      }
      lastNotice = "";
      return { handled: true, button };
    }

    function release(button, options) {
      const pointerType = options && options.pointerType;
      if (!isMousePointer(pointerType)) {
        ignoredNonMouseCount += 1;
        return { handled: false, reason: "non_mouse" };
      }
      if (!Number.isInteger(button) || button < 0 || button > 4) {
        return { handled: false, reason: "unsupported_button" };
      }
      if (!pressedSet.has(button)) {
        return { handled: false, reason: "not_pressed" };
      }
      pressedSet.delete(button);
      const entry = buttons[button];
      entry.pressed = false;
      entry.upCount += 1;
      if (options && options.outside) {
        lastNotice = t("{0} released outside the test area.", entry.label);
      }
      return { handled: true, button };
    }

    function releaseAll(reason) {
      const count = pressedSet.size;
      if (count === 0) return 0;
      for (const id of pressedSet) {
        buttons[id].pressed = false;
      }
      pressedSet.clear();
      cancelledCount += count;
      lastNotice = reason || t("Held buttons were released after focus changed.");
      return count;
    }

    function cancel(button, reason) {
      if (Number.isInteger(button) && button >= 0 && button <= 4) {
        if (pressedSet.has(button)) {
          pressedSet.delete(button);
          buttons[button].pressed = false;
          cancelledCount += 1;
          lastNotice = reason || t("{0} press was cancelled.", buttons[button].label);
          return 1;
        }
        cancelledCount += 1;
        lastNotice = reason || t("Pointer input was cancelled.");
        return 0;
      }
      const released = releaseAll(reason || t("Pointer input was cancelled."));
      if (released === 0) {
        cancelledCount += 1;
        lastNotice = reason || t("Pointer input was cancelled.");
      }
      return released;
    }

    function wheel(deltaX, deltaY) {
      const dx = Number.isFinite(deltaX) ? deltaX : 0;
      const dy = Number.isFinite(deltaY) ? deltaY : 0;
      if (dx === 0 && dy === 0) return { handled: false };
      if (dy < 0) wheelState.up += 1;
      else if (dy > 0) wheelState.down += 1;
      if (dx < 0) wheelState.left += 1;
      else if (dx > 0) wheelState.right += 1;
      wheelState.events += 1;
      wheelState.lastDeltaX = dx;
      wheelState.lastDeltaY = dy;
      return { handled: true };
    }

    function reset() {
      pressedSet.clear();
      for (const entry of buttons) {
        entry.pressed = false;
        entry.downCount = 0;
        entry.upCount = 0;
      }
      wheelState.up = 0;
      wheelState.down = 0;
      wheelState.left = 0;
      wheelState.right = 0;
      wheelState.events = 0;
      wheelState.lastDeltaX = 0;
      wheelState.lastDeltaY = 0;
      cancelledCount = 0;
      ignoredNonMouseCount = 0;
      lastNotice = t("Counters and button states cleared.");
    }

    function snapshot() {
      return {
        buttons: buttons.map((b) => ({
          id: b.id,
          label: b.label,
          short: b.short,
          pressed: b.pressed,
          stateText: b.pressed ? t("Pressed") : t("Released"),
          downCount: b.downCount,
          upCount: b.upCount,
        })),
        pressedIds: [...pressedSet].sort((a, b) => a - b),
        wheel: { ...wheelState },
        cancelledCount,
        ignoredNonMouseCount,
        lastNotice,
      };
    }

    return {
      press,
      release,
      releaseAll,
      cancel,
      wheel,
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

  function ensureButtonCards(doc, container, t) {
    const refs = new Map();
    if (!container) return refs;
    for (const def of BUTTON_DEFS) {
      let card = container.querySelector(`[data-mouse-button="${def.id}"]`);
      if (!card) {
        card = el(doc, "div", "tester-button-card");
        card.dataset.mouseButton = String(def.id);
        card.append(
          el(doc, "span", "tester-button-name", buttonLabel(def.id, t)),
          el(doc, "span", "tester-button-state", t("Released")),
          el(doc, "span", "tester-button-counts", t("Down: {0} / Up: {1}", 0, 0))
        );
        container.append(card);
      }
      refs.set(def.id, {
        card,
        stateEl: card.querySelector(".tester-button-state") || card.querySelector("[data-state]"),
        countsEl: card.querySelector(".tester-button-counts") || card.querySelector("[data-counts]"),
      });
    }
    return refs;
  }

  function init(doc) {
    const rootEl = doc.getElementById("mouse-tester");
    if (!rootEl || rootEl.dataset.testerInit === "1") return null;
    rootEl.dataset.testerInit = "1";
    const t = loadStrings(doc);

    const pad = doc.getElementById("mouse-test-pad") || rootEl.querySelector("[data-mouse-pad]");
    const resetBtn = doc.getElementById("mouse-test-reset") || rootEl.querySelector("[data-mouse-reset]");
    const statusEl = doc.getElementById("mouse-test-status") || rootEl.querySelector("[data-mouse-status]");
    const buttonsWrap = doc.getElementById("mouse-buttons") || rootEl.querySelector("[data-mouse-buttons]");
    const wheelUpEl = doc.getElementById("mouse-wheel-up") || rootEl.querySelector("[data-wheel-up]");
    const wheelDownEl = doc.getElementById("mouse-wheel-down") || rootEl.querySelector("[data-wheel-down]");
    const wheelLeftEl = doc.getElementById("mouse-wheel-left") || rootEl.querySelector("[data-wheel-left]");
    const wheelRightEl = doc.getElementById("mouse-wheel-right") || rootEl.querySelector("[data-wheel-right]");
    const wheelEventsEl = doc.getElementById("mouse-wheel-events") || rootEl.querySelector("[data-wheel-events]");
    const wheelDeltaEl = doc.getElementById("mouse-wheel-delta") || rootEl.querySelector("[data-wheel-delta]");
    const cancelledEl = doc.getElementById("mouse-cancelled-count") || rootEl.querySelector("[data-cancelled-count]");

    if (!pad) return null;

    const state = createMouseTesterState(t);
    const cardRefs = ensureButtonCards(doc, buttonsWrap, t);

    function render(announceStatus) {
      const snap = state.snapshot();
      for (const b of snap.buttons) {
        const ref = cardRefs.get(b.id);
        if (!ref) continue;
        ref.card.classList.toggle("is-pressed", b.pressed);
        ref.card.dataset.pressed = b.pressed ? "true" : "false";
        if (ref.stateEl) ref.stateEl.textContent = b.stateText;
        if (ref.countsEl) ref.countsEl.textContent = t("Down: {0} / Up: {1}", b.downCount, b.upCount);
      }
      if (wheelUpEl) wheelUpEl.textContent = String(snap.wheel.up);
      if (wheelDownEl) wheelDownEl.textContent = String(snap.wheel.down);
      if (wheelLeftEl) wheelLeftEl.textContent = String(snap.wheel.left);
      if (wheelRightEl) wheelRightEl.textContent = String(snap.wheel.right);
      if (wheelEventsEl) wheelEventsEl.textContent = String(snap.wheel.events);
      if (wheelDeltaEl) wheelDeltaEl.textContent = t("X: {0} / Y: {1}", Math.round(snap.wheel.lastDeltaX), Math.round(snap.wheel.lastDeltaY));
      if (cancelledEl) cancelledEl.textContent = String(snap.cancelledCount);
      if (announceStatus && statusEl && snap.lastNotice) {
        statusEl.textContent = snap.lastNotice;
      }
    }

    // Buttons are read from mouse events: a pointerdown only fires for the first button of a combination, so
    // holding right and clicking left would lose the left click. The pointer events only say what kind of
    // pointer it is, to leave out the mouse events a touch or a pen makes.
    let pointerType = "mouse";
    // Chromium goes back or forward on the mouseup of a side button, unless the page cancels that event.
    let sideButtonHeld = false;

    function isSideButton(button) {
      return button === 3 || button === 4;
    }

    function onDown(event) {
      // No autoscroll or back/forward navigation for presses that start in the pad.
      if (event.button === 1 || isSideButton(event.button)) event.preventDefault();
      if (isSideButton(event.button)) sideButtonHeld = true;
      const res = state.press(event.button, pointerType);
      if (res.handled) render(false);
    }

    function onUp(event) {
      const outside = !pad.contains(event.target);
      if (isSideButton(event.button)) {
        if (sideButtonHeld || !outside) event.preventDefault();
        sideButtonHeld = false;
      }
      const res = state.release(event.button, { pointerType, outside });
      if (res.handled) render(outside);
    }

    function onCancel(event) {
      state.cancel(event.button, t("Pointer input was cancelled. Held buttons were released."));
      render(true);
    }

    function onWheel(event) {
      event.preventDefault();
      const res = state.wheel(event.deltaX, event.deltaY);
      if (res.handled) render(false);
    }

    pad.addEventListener("contextmenu", (event) => {
      event.preventDefault();
    });
    pad.addEventListener("auxclick", (event) => {
      if (event.button === 1 || isSideButton(event.button)) event.preventDefault();
    });

    const win = doc.defaultView || (typeof window !== "undefined" ? window : null);
    pad.addEventListener("mousedown", onDown);
    pad.addEventListener("pointercancel", onCancel);
    if (win) {
      win.addEventListener("mouseup", onUp);
      win.addEventListener("pointerdown", (event) => {
        pointerType = event.pointerType || "mouse";
      }, true);
    }
    pad.addEventListener("wheel", onWheel, { passive: false });

    if (win) {
      win.addEventListener("blur", () => {
        if (state.releaseAll(t("Window lost focus. Held buttons were released.")) > 0) {
          render(true);
        }
      });
    }
    doc.addEventListener("visibilitychange", () => {
      if (doc.hidden && state.releaseAll(t("Tab switched. Held buttons were released.")) > 0) {
        render(true);
      }
    });

    if (resetBtn) {
      resetBtn.addEventListener("click", () => {
        state.reset();
        render(true);
      });
    }

    render(false);
    return { state, render };
  }

  return {
    BUTTON_DEFS,
    createMouseTesterState,
    init,
  };
});
