import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");

const usbId = require(path.join(rootDir, "site/usb-id.js"));
const usbLookup = require(path.join(rootDir, "site/usb-id-lookup.js"));
const mouseTester = require(path.join(rootDir, "site/mouse-button-tester.js"));
const keyboardTester = require(path.join(rootDir, "site/keyboard-tester.js"));
const pollingTester = require(path.join(rootDir, "site/polling-rate-tester.js"));
const catalog = JSON.parse(fs.readFileSync(path.join(rootDir, "site/catalog-index.json"), "utf8"));

const LEVEL_LABELS = {
  supported: "Supported",
  by_memory_format: "Depends on the memory format",
  experimental: "Experimental",
  read_only: "Read-only",
  recognized: "Recognized",
};

function compactModel(m) {
  return {
    n: m.name,
    b: m.brand,
    f: m.full_name,
    k: m.kind,
    p: m.page,
    l: m.level,
    a: m.aliases || [],
    v: (m.variants || []).map((v) => {
      const out = { u: v.usb_ids || [], t: v.transports || [], l: v.level };
      if (v.wireless_id) out.w = v.wireless_id;
      if (v.bluetooth_id) out.bt = v.bluetooth_id;
      if (v.linux) out.lx = v.linux;
      if (v.confirmed_by) out.c = v.confirmed_by;
      if (v.note) out.nt = v.note;
      return out;
    }),
  };
}

// ---------------------------------------------------------------------------
// Static guardrails across all new JS modules
// ---------------------------------------------------------------------------

test("site JS modules avoid innerHTML, storage, cookies, network calls, and em-dashes", () => {
  const files = [
    "site/usb-id.js",
    "site/usb-id-lookup.js",
    "site/mouse-button-tester.js",
    "site/keyboard-tester.js",
    "site/polling-rate-tester.js",
  ];
  for (const rel of files) {
    const src = fs.readFileSync(path.join(rootDir, rel), "utf8");
    assert.ok(!src.includes("innerHTML"), `${rel} must not use innerHTML`);
    assert.ok(!src.includes("outerHTML"), `${rel} must not use outerHTML`);
    assert.ok(!src.includes("insertAdjacentHTML"), `${rel} must not use insertAdjacentHTML`);
    assert.ok(!src.includes("localStorage"), `${rel} must not use localStorage`);
    assert.ok(!src.includes("sessionStorage"), `${rel} must not use sessionStorage`);
    assert.ok(!src.includes("indexedDB"), `${rel} must not use indexedDB`);
    assert.ok(!src.includes("document.cookie"), `${rel} must not use cookies`);
    assert.ok(!/\bfetch\s*\(/.test(src), `${rel} must not call fetch()`);
    assert.ok(!src.includes("XMLHttpRequest"), `${rel} must not use XMLHttpRequest`);
    assert.ok(!src.includes("sendBeacon"), `${rel} must not use sendBeacon`);
    assert.ok(!src.includes("history.pushState"), `${rel} must not mutate URL history`);
    assert.ok(!src.includes("console.log"), `${rel} must not log raw input`);
    assert.ok(!src.includes("\u2014"), `${rel} must not contain em-dash characters`);
  }
});

// ---------------------------------------------------------------------------
// Block B: USB ID parser and catalog matcher
// ---------------------------------------------------------------------------

test("USB ID parser recognizes all G502 HERO formats without leaking serial or instance IDs", () => {
  const inputs = [
    ["046d:c08b", "colon", undefined, undefined],
    [" 046D : C08B ", "colon", undefined, undefined],
    ["0x046d:0xc08b", "colon", undefined, undefined],
    ["046DC08B", "compact8", undefined, undefined],
    ["046d c08b", "compact8", undefined, undefined],
    ["VID_046D&PID_C08B", "vid_pid", undefined, undefined],
    ["vid_046d & pid_c08b", "vid_pid", undefined, undefined],
    ["USB\\VID_046D&PID_C08B&MI_01&REV_2703\\SERIAL123", "windows_hwid", "01", "2703"],
    ["HID\\VID_046D&PID_C08B&REV_2703&COL02\\INST_SECRET_999", "windows_hwid", undefined, "2703"],
    ["Bus 001 Device 004: ID 046d:c08b Logitech, Inc. G502 HERO", "colon", undefined, undefined],
  ];

  for (const [raw, format, mi, rev] of inputs) {
    const parsed = usbId.parseQuery(raw);
    assert.equal(parsed.kind, "pair", `expected pair for ${raw}`);
    assert.equal(parsed.vid, "046d");
    assert.equal(parsed.pid, "c08b");
    assert.equal(parsed.key, "046d:c08b");
    assert.equal(parsed.sourceFormat, format);
    assert.equal(parsed.mi, mi);
    assert.equal(parsed.rev, rev);
    const serialized = JSON.stringify(parsed);
    assert.ok(!serialized.includes("SERIAL123"), "serial must never appear in parsed output");
    assert.ok(!serialized.includes("INST_SECRET_999"), "instance ID must never appear in parsed output");

    const res = usbId.matchCatalog(catalog.models, parsed, LEVEL_LABELS);
    assert.equal(res.matches.length, 1);
    assert.equal(res.matches[0].fullName, "Logitech G502 HERO");
    assert.equal(res.matches[0].level, "supported");
    assert.equal(res.matches[0].levelLabel, "Supported");
    assert.equal(res.matches[0].matchType, "usb");
    assert.equal(res.isSharedId, false);
    assert.equal(res.hasReceiver, false);
  }
});

test("USB ID lookup handles Apex 3 TKL, G604 (Bluetooth + LIGHTSPEED), and non-Logitech false match guard", () => {
  const apex = usbId.matchCatalog(catalog.models, "1038:1622", LEVEL_LABELS);
  assert.equal(apex.matches.length, 1);
  assert.equal(apex.matches[0].fullName, "SteelSeries Apex 3 TKL");
  assert.equal(apex.matches[0].kind, "keyboard");
  assert.equal(apex.matches[0].linux.kind, "interface");
  assert.equal(apex.matches[0].linux.interface, 1);

  const g604Bt = usbId.matchCatalog(catalog.models, "046d:b024", LEVEL_LABELS);
  assert.equal(g604Bt.matches.length, 1);
  assert.equal(g604Bt.matches[0].fullName, "Logitech G604");
  assert.equal(g604Bt.matches[0].matchType, "bluetooth");
  assert.equal(g604Bt.matches[0].confirmedBy.issue, 43);

  const g604Wl = usbId.matchCatalog(catalog.models, "046d:4085", LEVEL_LABELS);
  assert.equal(g604Wl.matches.length, 1);
  assert.equal(g604Wl.matches[0].fullName, "Logitech G604");
  assert.equal(g604Wl.matches[0].matchType, "lightspeed_wireless");

  const g604Hex4 = usbId.matchCatalog(catalog.models, "4085", LEVEL_LABELS);
  assert.equal(g604Hex4.matches.length, 1);
  assert.equal(g604Hex4.matches[0].fullName, "Logitech G604");
  assert.equal(g604Hex4.matches[0].matchType, "lightspeed_wireless");

  // Non-Logitech VID sharing a Logitech wireless_id must NOT falsely match G604.
  const wrongVendor = usbId.matchCatalog(catalog.models, "1532:4085", LEVEL_LABELS);
  assert.equal(wrongVendor.matches.length, 0);
});

test("USB ID lookup flags wireless receivers and 4-hex PID collisions", () => {
  const receiver = usbId.matchCatalog(catalog.models, "046d:c539", LEVEL_LABELS);
  assert.equal(receiver.matches.length, 1);
  assert.equal(receiver.matches[0].kind, "receiver");
  assert.equal(receiver.matches[0].isReceiver, true);
  assert.equal(receiver.hasReceiver, true);
  assert.equal(receiver.isSharedId, true);
  assert.match(receiver.sharedReason, /receiver|dongle/i);

  const summary = usbLookup.buildLookupSummary(receiver);
  assert.equal(summary.hasReceiver, true);
  assert.equal(summary.kind, "matches");

  for (const pid of ["1816", "0065", "0036", "2255"]) {
    const res = usbId.matchCatalog(catalog.models, pid, LEVEL_LABELS);
    assert.ok(res.matches.length >= 2, `expected collision for PID ${pid}`);
    assert.equal(res.isCollision, true);
    assert.equal(res.isSharedId, true);
    assert.match(res.sharedReason, /multiple vendors/i);
  }
});

test("USB ID parser handles empty, absent, incomplete, malformed, conflicting, and hostile inputs safely", () => {
  assert.deepEqual(usbId.parseQuery(""), { kind: "empty" });
  assert.deepEqual(usbId.parseQuery("   \t\n "), { kind: "empty" });

  const absent = usbId.matchCatalog(catalog.models, "ffff:ffff", LEVEL_LABELS);
  assert.equal(absent.matches.length, 0);
  const absentSummary = usbLookup.buildLookupSummary(absent);
  assert.equal(absentSummary.kind, "no_match");
  assert.match(absentSummary.message, /does not mean incompatible/i);

  for (const incomplete of ["VID_046D", "VID_046D&PID_", "PID_C08B", "046d:", ":c08b", "VID_046D&PID_C0", "046d:c0"]) {
    const parsed = usbId.parseQuery(incomplete);
    assert.equal(parsed.kind, "incomplete", `expected incomplete for ${incomplete}`);
  }
  for (const sentinel of ["VID_1234", "VID_1234&PID_", "PID_5678", "1234:", ":5678", "VID_1234&PID_56", "1234:56"]) {
    const parsed = usbId.parseQuery(sentinel);
    assert.equal(parsed.kind, "incomplete", `expected incomplete for ${sentinel}`);
    assert.ok(!JSON.stringify(parsed).includes("1234"), `raw input leaked for ${sentinel}`);
    assert.ok(!JSON.stringify(parsed).includes("5678"), `raw input leaked for ${sentinel}`);
  }

  for (const malformed of ["VID_046G&PID_C08B", "046d:c08z", "046d:c08b1", "046d1:c08b", "BTHENUM\\VID_046D&PID_B024\\123"]) {
    const parsed = usbId.parseQuery(malformed);
    assert.equal(parsed.kind, "malformed", `expected malformed for ${malformed}`);
    assert.ok(!parsed.reason.includes("123"), "raw tail must not leak into error reason");
  }

  // Trailing backslash instance segment on colon or bare VID/PID never leaks.
  const colonTail = usbId.parseQuery("046d:c08b\\SECRET_TAIL_42");
  assert.equal(colonTail.kind, "pair");
  assert.equal(colonTail.key, "046d:c08b");
  assert.ok(!JSON.stringify(colonTail).includes("SECRET_TAIL_42"));

  // Global exports are attached cleanly for classic deferred <script> loading.
  assert.equal(globalThis.PeriHubUsbId, usbId);
  assert.equal(globalThis.PeriHubUsbIdLookup, usbLookup);
  assert.equal(globalThis.PeriHubMouseTester, mouseTester);
  assert.equal(globalThis.PeriHubKeyboardTester, keyboardTester);
  assert.equal(globalThis.PeriHubPollingTester, pollingTester);

  const conflictColon = usbId.parseQuery("046d:c08b 1532:00b6");
  assert.equal(conflictColon.kind, "conflicting");
  assert.deepEqual(conflictColon.pairs, ["046d:c08b", "1532:00b6"]);

  const conflictWin = usbId.parseQuery("USB\\VID_046D&PID_C08B\\A1 USB\\VID_1532&PID_00B6\\B2");
  assert.equal(conflictWin.kind, "conflicting");
  assert.deepEqual(conflictWin.pairs, ["046d:c08b", "1532:00b6"]);
  assert.ok(!JSON.stringify(conflictWin).includes("A1"));
  assert.ok(!JSON.stringify(conflictWin).includes("B2"));

  // Duplicate identical pairs deduplicate cleanly.
  const dup = usbId.parseQuery("046d:c08b 046d:c08b");
  assert.equal(dup.kind, "pair");
  assert.equal(dup.key, "046d:c08b");

  // Hostile XSS strings are treated strictly as plain normalized text.
  for (const xss of ['<script>alert(1)</script>', '" onclick="x', 'javascript:alert(1)']) {
    const parsed = usbId.parseQuery(xss);
    assert.equal(parsed.kind, "text");
    assert.ok(!/[<>"':()]/.test(parsed.normalized), `normalized text must be plain alphanumeric for ${xss}`);
    const res = usbId.matchCatalog(catalog.models, parsed, LEVEL_LABELS);
    assert.equal(res.matches.length, 0);
  }
});

test("USB ID compact shape matches full catalog-index shape across every model, alias, and ID", () => {
  const compact = catalog.models.map(compactModel);

  for (const model of catalog.models) {
    // Match by model name.
    const byName = usbId.matchCatalog(compact, model.name, LEVEL_LABELS);
    assert.ok(byName.matches.some((m) => m.fullName === model.full_name), `missing name match for ${model.full_name}`);

    // Match by every alias.
    for (const alias of model.aliases || []) {
      const byAlias = usbId.matchCatalog(compact, alias, LEVEL_LABELS);
      assert.ok(byAlias.matches.some((m) => m.fullName === model.full_name), `missing alias match for ${model.full_name}: ${alias}`);
    }

    // Match by every documented ID (full VID:PID and bare 4-hex).
    for (const id of model.ids || []) {
      const byId = usbId.matchCatalog(compact, id, LEVEL_LABELS);
      assert.ok(byId.matches.some((m) => m.fullName === model.full_name), `missing ID match for ${model.full_name}: ${id}`);
    }
  }

  // matchFinderEntry compatibility for site/main.js .finder.
  const entry = {
    name: "G502 HERO",
    page: "devices/logitech-g502-hero.html",
    full: usbId.normText("LogitechG502 HERO"),
    aliases: ["g502hero"],
    ids: [["046d:c08b", "supported"]],
  };
  assert.deepEqual(usbId.matchFinderEntry(entry, usbId.parseQuery("VID_046D&PID_C08B")), {
    matched: true,
    variant: ["046d:c08b", "supported"],
  });
  assert.deepEqual(usbId.matchFinderEntry(entry, usbId.parseQuery("c08b")), {
    matched: true,
    variant: ["046d:c08b", "supported"],
  });
  assert.deepEqual(usbId.matchFinderEntry(entry, usbId.parseQuery("g-502 hero")), {
    matched: true,
    variant: null,
  });
  assert.deepEqual(usbId.matchFinderEntry(entry, usbId.parseQuery("!!!")), {
    matched: false,
    variant: null,
  });
});

// ---------------------------------------------------------------------------
// Block C: Mouse button tester
// ---------------------------------------------------------------------------

test("mouse tester tracks all 5 buttons, simultaneous presses, release outside, and counters", () => {
  const m = mouseTester.createMouseTesterState();

  // Simultaneous press of all 5 buttons.
  for (let b = 0; b <= 4; b += 1) {
    assert.equal(m.press(b, "mouse").handled, true);
  }
  let snap = m.snapshot();
  assert.deepEqual(snap.pressedIds, [0, 1, 2, 3, 4]);
  for (const b of snap.buttons) {
    assert.equal(b.pressed, true);
    assert.equal(b.stateText, "Pressed");
    assert.equal(b.downCount, 1);
    assert.equal(b.upCount, 0);
  }

  // Release button 3 outside pad.
  m.release(3, { pointerType: "mouse", outside: true });
  snap = m.snapshot();
  assert.equal(snap.buttons[3].pressed, false);
  assert.equal(snap.buttons[3].stateText, "Released");
  assert.equal(snap.buttons[3].upCount, 1);
  assert.match(snap.lastNotice, /outside/i);

  // Release remaining buttons.
  for (const b of [0, 1, 2, 4]) m.release(b, { pointerType: "mouse" });
  snap = m.snapshot();
  assert.deepEqual(snap.pressedIds, []);
  for (const b of snap.buttons) {
    assert.equal(b.downCount, 1);
    assert.equal(b.upCount, 1);
  }

  // Release of an unpressed button must not inflate upCount.
  assert.equal(m.release(0, { pointerType: "mouse" }).handled, false);
  assert.equal(m.snapshot().buttons[0].upCount, 1);
});

test("mouse tester keeps wheel strictly separate from middle click, ignores touch/pen, handles cancel/blur/reset", () => {
  const m = mouseTester.createMouseTesterState();

  m.wheel(0, -120);
  m.wheel(0, 120);
  m.wheel(-60, 0);
  m.wheel(60, 0);

  let snap = m.snapshot();
  assert.deepEqual(snap.wheel, {
    up: 1,
    down: 1,
    left: 1,
    right: 1,
    events: 4,
    lastDeltaX: 60,
    lastDeltaY: 0,
  });
  assert.equal(snap.buttons[1].downCount, 0, "wheel scroll must never trigger middle click");
  assert.equal(snap.buttons[1].upCount, 0);

  // Touch and pen are ignored.
  assert.equal(m.press(0, "touch").handled, false);
  assert.equal(m.press(0, "pen").handled, false);
  assert.equal(m.snapshot().ignoredNonMouseCount, 2);
  assert.equal(m.snapshot().buttons[0].downCount, 0);

  // Pointer cancel releases held button and counts cancellation.
  m.press(2, "mouse");
  m.cancel(2, "Pointer cancelled.");
  snap = m.snapshot();
  assert.equal(snap.buttons[2].pressed, false);
  assert.equal(snap.cancelledCount, 1);

  // Blur / visibilitychange cleanup releases stuck buttons.
  m.press(0, "mouse");
  m.press(4, "mouse");
  assert.equal(m.releaseAll("Window lost focus."), 2);
  snap = m.snapshot();
  assert.deepEqual(snap.pressedIds, []);
  assert.equal(snap.cancelledCount, 3);

  // Reset clears everything cleanly.
  m.reset();
  snap = m.snapshot();
  assert.deepEqual(snap.pressedIds, []);
  assert.equal(snap.cancelledCount, 0);
  assert.equal(snap.ignoredNonMouseCount, 0);
  assert.equal(snap.wheel.events, 0);
  for (const b of snap.buttons) {
    assert.equal(b.downCount, 0);
    assert.equal(b.upCount, 0);
  }
});

// The smallest page the testers can start on: elements that keep their listeners, so a test can fire events.
function fakePage(ids) {
  const target = () => {
    const listeners = {};
    return {
      listeners,
      addEventListener(type, fn) {
        (listeners[type] ||= []).push(fn);
      },
      fire(type, init = {}) {
        const event = { type, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, ...init };
        for (const fn of listeners[type] || []) fn(event);
        return event;
      },
    };
  };
  const element = () => ({
    ...target(),
    dataset: {},
    textContent: "",
    classList: { toggle() {} },
    setAttribute() {},
    append() {},
    replaceChildren() {},
    querySelector: () => null,
    querySelectorAll: () => [],
    contains(other) { return other === this; },
    focusCalls: [],
    focus(options) { this.focusCalls.push(options); },
    scrollCalls: [],
    scrollIntoView(options) { this.scrollCalls.push(options); },
  });
  const byId = Object.fromEntries(ids.map((id) => [id, element()]));
  const win = target();
  const doc = { ...target(), defaultView: win, getElementById: (id) => byId[id] || null, createElement: element };
  return { byId, win, doc };
}

test("mouse tester counts a button pressed while another is held, and leaves out touch", () => {
  const { byId, win, doc } = fakePage(["mouse-tester", "mouse-test-pad"]);
  const { state } = mouseTester.init(doc);
  const pad = byId["mouse-test-pad"];

  // Right held, then left clicked: browsers send one pointerdown (right) but a mousedown for each button.
  win.fire("pointerdown", { button: 2, pointerType: "mouse" });
  pad.fire("mousedown", { button: 2 });
  pad.fire("mousedown", { button: 0 });
  assert.deepEqual(state.snapshot().pressedIds, [0, 2]);
  win.fire("mouseup", { button: 0, target: pad });
  win.fire("mouseup", { button: 2, target: pad });
  assert.equal(state.snapshot().buttons[0].upCount, 1);
  assert.equal(state.snapshot().buttons[2].upCount, 1);

  win.fire("pointerdown", { button: 0, pointerType: "touch" });
  pad.fire("mousedown", { button: 0 });
  assert.equal(state.snapshot().buttons[0].downCount, 1);
});

test("mouse tester keeps the page open when a side button is pressed in the pad", () => {
  const { byId, win, doc } = fakePage(["mouse-tester", "mouse-test-pad"]);
  const { state } = mouseTester.init(doc);
  const pad = byId["mouse-test-pad"];
  for (const button of [3, 4]) {
    assert.equal(pad.fire("mousedown", { button }).defaultPrevented, true);
    assert.equal(win.fire("mouseup", { button, target: pad }).defaultPrevented, true);
    assert.equal(state.snapshot().buttons[button].downCount, 1);
    // Released outside after a press inside: still ours. A later press elsewhere on the page is not.
    pad.fire("mousedown", { button });
    assert.equal(win.fire("mouseup", { button, target: {} }).defaultPrevented, true);
    assert.equal(win.fire("mouseup", { button, target: {} }).defaultPrevented, false);
  }
  assert.equal(pad.fire("mousedown", { button: 0 }).defaultPrevented, false);
});

test("keyboard tester does not scroll smoothly when Escape gives the focus back", () => {
  const { byId, doc } = fakePage(["keyboard-tester", "keyboard-test-start", "keyboard-test-reset", "keyboard-test-zone"]);
  keyboardTester.init(doc);
  byId["keyboard-test-start"].fire("click");
  byId["keyboard-test-zone"].fire("keydown", { code: "Escape", key: "Escape" });
  assert.deepEqual(byId["keyboard-test-start"].focusCalls, [{ preventScroll: true }]);
  assert.deepEqual(byId["keyboard-test-start"].scrollCalls, [{ block: "nearest", behavior: "instant" }]);
});

// ---------------------------------------------------------------------------
// Block C: Keyboard tester
// ---------------------------------------------------------------------------

test("keyboard tester distinguishes left/right modifiers, tracks combos, repeat vs fresh, keyup, and unidentified keys", () => {
  const k = keyboardTester.createKeyboardTesterState();

  // Events while inactive are ignored.
  assert.equal(k.keyDown({ code: "KeyA", key: "a", location: 0, repeat: false }).handled, false);
  assert.equal(k.snapshot().freshPressCount, 0);

  k.start();
  k.keyDown({ code: "ControlLeft", key: "Control", location: 1, repeat: false });
  k.keyDown({ code: "ShiftRight", key: "Shift", location: 2, repeat: false });
  k.keyDown({ code: "KeyA", key: "A", location: 0, repeat: false });
  // Auto-repeat does not increment freshPressCount.
  k.keyDown({ code: "KeyA", key: "A", location: 0, repeat: true });
  k.keyDown({ code: "KeyA", key: "A", location: 0, repeat: true });

  let snap = k.snapshot();
  assert.equal(snap.heldCount, 3);
  assert.equal(snap.modifierSummary, "Left Ctrl + Right Shift");
  assert.equal(snap.activeCombo, "Left Ctrl + Right Shift + KeyA");
  assert.equal(snap.freshPressCount, 3);
  assert.equal(snap.repeatCount, 2);
  assert.equal(snap.releaseCount, 0);

  // Layout change while releasing Shift first still releases KeyA by physical code.
  k.keyUp({ code: "ShiftRight", key: "Shift", location: 2 });
  k.keyUp({ code: "KeyA", key: "a", location: 0 });
  k.keyUp({ code: "ControlLeft", key: "Control", location: 1 });
  snap = k.snapshot();
  assert.equal(snap.heldCount, 0);
  assert.equal(snap.releaseCount, 3);

  // Unidentified / empty code key.
  k.keyDown({ code: "", key: "Unidentified", location: 0, repeat: false });
  snap = k.snapshot();
  assert.equal(snap.unidentifiedCount, 1);
  assert.equal(snap.heldKeys[0].unidentified, true);
  k.keyUp({ code: "", key: "Unidentified", location: 0 });
  assert.equal(k.snapshot().heldCount, 0);

  // Privacy invariant: snapshot retains only lastEvent and heldKeys, never a history array.
  for (const ch of ["S", "E", "C", "R", "E", "T"]) {
    k.keyDown({ code: `Key${ch}`, key: ch.toLowerCase(), location: 0, repeat: false });
    k.keyUp({ code: `Key${ch}`, key: ch.toLowerCase(), location: 0 });
  }
  const serialized = JSON.stringify(k.snapshot());
  assert.ok(!serialized.includes("SECRET"), "typed sequence must never be retained");
  assert.ok(!("history" in k.snapshot()));
  assert.equal(k.snapshot().lastEvent.code, "KeyT");
});

test("keyboard tester clears held keys on blur/tab switch, exits on Escape, and never blocks browser shortcuts", () => {
  const k = keyboardTester.createKeyboardTesterState();
  k.start();
  k.keyDown({ code: "AltLeft", key: "Alt", location: 1, repeat: false });
  k.keyDown({ code: "KeyQ", key: "a", location: 0, repeat: false }); // AZERTY layout-agnostic example
  assert.equal(k.snapshot().heldCount, 2);
  assert.equal(k.snapshot().lastEvent.code, "KeyQ");
  assert.equal(k.snapshot().lastEvent.key, "a");

  assert.equal(k.clearHeld("Tab switched."), 2);
  assert.equal(k.snapshot().heldCount, 0);
  assert.equal(k.snapshot().active, true);

  k.keyDown({ code: "ShiftLeft", key: "Shift", location: 1, repeat: false });
  const esc = k.keyDown({ code: "Escape", key: "Escape", location: 0, repeat: false });
  assert.equal(esc.exit, true);
  assert.equal(k.snapshot().active, false);
  assert.equal(k.snapshot().heldCount, 0);

  // Safety checks on shortcut preservation.
  assert.equal(keyboardTester.shouldPreventDefault({ code: "Tab", key: "Tab" }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "Tab", key: "Tab", shiftKey: true }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "KeyW", key: "w", ctrlKey: true }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "KeyT", key: "t", ctrlKey: true, shiftKey: true }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "KeyL", key: "l", ctrlKey: true }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "KeyR", key: "r", metaKey: true }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "F5", key: "F5" }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "F12", key: "F12" }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "Escape", key: "Escape" }), false);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "Space", key: " " }), true);
  assert.equal(keyboardTester.shouldPreventDefault({ code: "ArrowDown", key: "ArrowDown" }), true);
});

// ---------------------------------------------------------------------------
// Block D: Polling rate tester engine
// ---------------------------------------------------------------------------

function feedUniformStream(engine, hz, durationMs, pointerType = "mouse") {
  const stepMs = 1000 / hz;
  const count = Math.floor(durationMs / stepMs);
  for (let i = 0; i <= count; i += 1) {
    engine.ingestEvent({ timeStamp: i * stepMs, pointerType });
  }
}

test("polling engine detects a single event stream in priority order", () => {
  class FakePointerWithCoalesced {}
  FakePointerWithCoalesced.prototype.getCoalescedEvents = () => [];
  class FakePointerPlain {}

  const rawTarget = { onpointerrawupdate: null };
  assert.equal(pollingTester.detectEventStream(rawTarget, FakePointerWithCoalesced).eventType, "pointerrawupdate");
  assert.equal(pollingTester.detectEventStream({}, FakePointerWithCoalesced).method, "pointermove + getCoalescedEvents");
  assert.equal(pollingTester.detectEventStream({}, FakePointerPlain).method, "pointermove");
  assert.equal(pollingTester.detectEventStream({}, null).eventType, "mousemove");
});

test("polling engine estimates deterministic 125 Hz, 500 Hz, and 1000 Hz streams within ±2%", () => {
  // Tolerance: ±2% for deterministic uniform synthetic streams.
  for (const targetHz of [125, 500, 1000]) {
    const engine = pollingTester.createPollingEngine({ durationMs: 2000, method: "pointermove" });
    engine.start();
    feedUniformStream(engine, targetHz, 2000);
    const res = engine.finish();
    assert.equal(res.status, "complete");
    assert.ok(
      Math.abs(res.estimatedHz - targetHz) <= targetHz * 0.02,
      `expected ${targetHz} Hz ±2%, got ${res.estimatedHz} Hz`
    );
    assert.ok(
      Math.abs(res.medianHz - targetHz) <= targetHz * 0.02,
      `expected median ${targetHz} Hz ±2%, got ${res.medianHz} Hz`
    );
    assert.equal(res.cvPct, 0);
    assert.equal(res.lowResolutionWarning, false);
    assert.equal(res.pauseCount, 0);
    assert.equal(res.zeroDtCount, 0);
  }
});

test("polling engine reports variability on irregular jitter stream", () => {
  const engine = pollingTester.createPollingEngine({ durationMs: 2000, method: "pointermove" });
  engine.start();
  const pattern = [1, 3, 1, 5, 2, 1, 4, 2]; // alternating intervals in ms
  let ts = 0;
  for (let i = 0; ts <= 2000; i += 1) {
    engine.ingestEvent({ timeStamp: ts, pointerType: "mouse" });
    ts += pattern[i % pattern.length];
  }
  const res = engine.finish();
  assert.equal(res.status, "complete");
  assert.ok(res.cvPct > 0, `expected CV > 0, got ${res.cvPct}`);
  assert.ok(res.p90Hz > res.p10Hz, `expected p90 > p10, got ${res.p10Hz}..${res.p90Hz}`);
});

test("polling engine does not double-count outer wrapper when coalesced events are present", () => {
  const engine = pollingTester.createPollingEngine({
    durationMs: 1000,
    method: "pointermove + getCoalescedEvents",
    useCoalesced: true,
  });
  engine.start();

  // 10 outer events, each carrying 5 coalesced events at 2 ms spacing (= 50 samples, NOT 60).
  let sampleIdx = 0;
  for (let outer = 0; outer < 10; outer += 1) {
    const coalesced = [];
    for (let j = 0; j < 5; j += 1) {
      coalesced.push({ timeStamp: sampleIdx * 2, pointerType: "mouse" });
      sampleIdx += 1;
    }
    engine.ingestEvent({
      timeStamp: coalesced[coalesced.length - 1].timeStamp,
      pointerType: "mouse",
      getCoalescedEvents: () => coalesced,
    });
  }
  const res = engine.finish();
  assert.equal(res.outerEventCount, 10);
  assert.equal(res.eventCount, 50, "outer event must not be double-counted alongside coalesced events");
  assert.equal(res.coalescedUsed, true);
  assert.equal(res.status, "insufficient"); // activeMs = 98 ms < 500 ms default minimum

  // With lower minActiveMs to confirm rate calculation matches 500 Hz (2 ms spacing) exactly.
  const engineRate = pollingTester.createPollingEngine({
    durationMs: 1000,
    minActiveMs: 50,
    useCoalesced: true,
  });
  engineRate.start();
  sampleIdx = 0;
  for (let outer = 0; outer < 20; outer += 1) {
    const coalesced = [];
    for (let j = 0; j < 5; j += 1) {
      coalesced.push({ timeStamp: sampleIdx * 2, pointerType: "mouse" });
      sampleIdx += 1;
    }
    engineRate.ingestEvent({
      timeStamp: coalesced[coalesced.length - 1].timeStamp,
      pointerType: "mouse",
      getCoalescedEvents: () => coalesced,
    });
  }
  const resRate = engineRate.finish();
  assert.equal(resRate.eventCount, 100);
  assert.equal(resRate.outerEventCount, 20);
  assert.equal(resRate.estimatedHz, 500);
});

test("polling engine excludes pauses from active rate math", () => {
  const engine = pollingTester.createPollingEngine({
    durationMs: 2500,
    pauseThresholdMs: 100,
    method: "pointermove",
  });
  engine.start();

  // 1000 ms of 500 Hz (2 ms step), then 500 ms pause, then 1000 ms of 500 Hz.
  for (let t = 0; t <= 1000; t += 2) {
    engine.ingestEvent({ timeStamp: t, pointerType: "mouse" });
  }
  for (let t = 1500; t <= 2500; t += 2) {
    engine.ingestEvent({ timeStamp: t, pointerType: "mouse" });
  }
  const res = engine.finish();
  assert.equal(res.status, "complete");
  assert.equal(res.pauseCount, 1);
  assert.equal(res.elapsedMs, 2500);
  assert.equal(res.activeMs, 2000);
  assert.equal(res.estimatedHz, 500);
});

test("polling engine handles empty input, zero-dt timestamps, non-mouse events, stop, interrupt, and bounded memory", () => {
  // Empty input.
  const empty = pollingTester.createPollingEngine();
  empty.start();
  const emptyRes = empty.finish();
  assert.equal(emptyRes.status, "insufficient");
  assert.equal(emptyRes.estimatedHz, null);

  // All identical timestamps: zero Infinity/NaN, lowResolutionWarning emitted.
  const zeroDt = pollingTester.createPollingEngine();
  zeroDt.start();
  for (let i = 0; i < 40; i += 1) {
    zeroDt.ingestEvent({ timeStamp: 123, pointerType: "mouse" });
  }
  const zeroRes = zeroDt.finish();
  assert.equal(zeroRes.status, "insufficient");
  assert.equal(zeroRes.zeroDtCount, 39);
  assert.equal(zeroRes.lowResolutionWarning, true);
  assert.equal(zeroRes.estimatedHz, null);
  assert.ok(!JSON.stringify(zeroRes).includes("Infinity"));
  assert.ok(!JSON.stringify(zeroRes).includes("NaN"));

  // Quantized 2 ms bursts representing 1000 Hz (0, 0, 2, 2, 4, 4, ...).
  const quantized = pollingTester.createPollingEngine();
  quantized.start();
  for (let t = 0; t <= 1000; t += 2) {
    quantized.ingestEvent({ timeStamp: t, pointerType: "mouse" });
    quantized.ingestEvent({ timeStamp: t, pointerType: "mouse" });
  }
  const qRes = quantized.finish();
  assert.equal(qRes.status, "complete");
  assert.equal(qRes.lowResolutionWarning, true);
  assert.ok(qRes.zeroDtCount > 400);
  assert.ok(Math.abs(qRes.estimatedHz - 1000) <= 20, `expected ~1000 Hz, got ${qRes.estimatedHz}`);

  // Non-mouse events excluded.
  const nonMouse = pollingTester.createPollingEngine();
  nonMouse.start();
  nonMouse.ingestEvent({ timeStamp: 1, pointerType: "touch" });
  nonMouse.ingestEvent({ timeStamp: 2, pointerType: "pen" });
  feedUniformStream(nonMouse, 250, 1000, "mouse");
  const nmRes = nonMouse.finish();
  assert.equal(nmRes.ignoredNonMouseCount, 2);
  assert.equal(nmRes.estimatedHz, 250);

  // Interrupted & stopped trials.
  const interrupted = pollingTester.createPollingEngine();
  interrupted.start();
  feedUniformStream(interrupted, 250, 800);
  const intRes = interrupted.interrupt("Window lost focus.");
  assert.equal(intRes.status, "interrupted");
  assert.equal(intRes.interrupted, true);
  assert.equal(intRes.interruptReason, "Window lost focus.");

  const stopped = pollingTester.createPollingEngine();
  stopped.start();
  feedUniformStream(stopped, 250, 800);
  const stopRes = stopped.stop();
  assert.equal(stopRes.status, "stopped");
  assert.equal(stopRes.estimatedHz, 250);

  // Bounded memory check: feed 10,000 events with maxSamples = 1024.
  const bounded = pollingTester.createPollingEngine({ maxSamples: 1024 });
  bounded.start();
  for (let i = 0; i < 10000; i += 1) {
    bounded.ingestEvent({ timeStamp: i, pointerType: "mouse" });
  }
  const bRes = bounded.finish();
  assert.equal(bounded.debugBufferSize(), 1024);
  assert.equal(bRes.sampleCount, 1024);
  assert.equal(bRes.sampleBufferTruncated, true);
  assert.equal(bRes.eventCount, 10000);
  assert.equal(bRes.estimatedHz, 1000);
});
