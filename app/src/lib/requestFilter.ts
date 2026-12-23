// Whether a connected device is worth a device request. A request is for a mouse, keyboard or receiver that
// has a channel its settings are sent through; PeriHub says so before it opens one, and says why not when the
// device is something else (an audio card, a gamepad, a webcam...) or has nothing to configure (a plain mouse
// or keyboard with only standard interfaces).
//
// The same rules are in tools/triage.py (request_verdict): what the bot does with a request that arrives
// anyway. Both are tested against tools/request-filter-cases.json (real reports of issues #260, #95, #93, #86,
// #199, #175, #261, #69 and #478, and made-up ones for the other cases): a change to one needs the other.
import type { ReportDevice } from "./api";
import seen from "../../../tools/upstream-seen.json";

/** The ids other projects list, by project (tools/upstream-seen.json: what the triage bot checks a request against). */
export type Upstream = Record<string, string[]>;

export const UPSTREAM: Upstream = seen;

/** What to do with a device in the list of a request.
 * - ask: a request can be opened.
 * - no-channel: all it shows are standard interfaces (mouse, keyboard, media keys) and no project knows its id: it
 *   works as it is and there is nothing to configure. A request can still be opened if the user says better.
 * - not-input: it is not a mouse, a keyboard or a receiver; no request. headset: also left out of every list. */
export type RequestVerdict = { kind: "ask" } | { kind: "no-channel" } | { kind: "not-input"; headset: boolean };

const GENERIC_DESKTOP = 0x01;
const POINTER = 0x01;
const MOUSE = 0x02;
const JOYSTICK = 0x04;
const GAMEPAD = 0x05;
const KEYBOARD = 0x06;
const KEYPAD = 0x07;
const SYSTEM_CONTROL = 0x80;
const CONSUMER = 0x0c;
const TELEPHONY = 0x0b;
const DIGITIZER = 0x0d;
const LOGITECH = "046d";

/** A name that says the device is a headset or a microphone, whatever its collections are. HyperX calls its headsets
 * Cloud, without the word headset (issue #478). */
const HEADSET_WORDS = /\b(headsets?|headphones?|earphones?|earbuds?|microphones?|hyperx cloud)\b/i;
/** A name that says it is audio, video, storage or a game controller: only counts when the device has no mouse or
 * keyboard collection, as "Audio" and "Controller" are in the names of some keyboards. */
const OTHER_WORDS =
  /\b(audio|sound|speakers?|soundbar|dac|webcam|camera|video|storage|flash drive|card reader|gamepad|joystick|dualshock|dualsense)\b/i;

interface Page {
  page: number;
  usage: number;
}

/** The collections of a device: the ones the system lists, and the ones in the report descriptors it read (Linux
 * lists one collection per interface, so a vendor collection after the first is only in the descriptor). */
function pagesOf(device: ReportDevice): Page[] {
  const listed = device.collections.map((c) => ({ page: c.usage_page, usage: c.usage }));
  const described = device.descriptors.flatMap((d) => d.collections ?? []).map((c) => ({ page: c.usage_page, usage: c.usage }));
  return [...listed, ...described];
}

const isInput = (p: Page) => p.page === GENERIC_DESKTOP && (p.usage === MOUSE || p.usage === KEYBOARD || p.usage === KEYPAD);
const isOtherDevice = (p: Page) =>
  (p.page === GENERIC_DESKTOP && (p.usage === JOYSTICK || p.usage === GAMEPAD)) || p.page === DIGITIZER;
/** The collections of a plain mouse or keyboard: pointer, mouse, keyboard, keypad and system control (usage 0 is
 * how some devices list a collection they do not name) on the generic desktop page, and the consumer page (media
 * keys). Anything else, a vendor page (ff00 to ffff) first, may be a channel settings go through. */
const isPlain = (p: Page) =>
  (p.page === GENERIC_DESKTOP && [0, POINTER, MOUSE, KEYBOARD, KEYPAD, SYSTEM_CONTROL].includes(p.usage)) || p.page === CONSUMER;

/** Whether every interface the device lists has its report descriptor read and understood (or has none that
 * failed): when one failed, a vendor collection may be in it, unseen. */
function seenWhole(device: ReportDevice): boolean {
  return device.collections.every((c) => {
    const own = device.descriptors.filter((d) => d.interface === c.interface);
    return own.length === 0 || own.some((d) => d.hex !== null && d.collections !== null);
  });
}

/** The projects that list the id, as far as they say something about a device with only standard interfaces: not
 * libratbag for a Logitech one, whose driver speaks HID++ on a vendor collection. */
function listedBy(usb: string, upstream: Upstream): string[] {
  return Object.entries(upstream)
    .filter(([project, ids]) => ids.includes(usb) && !(project === "libratbag" && usb.startsWith(LOGITECH + ":")))
    .map(([project]) => project);
}

export const usbIdOf = (device: ReportDevice): string =>
  device.vendor_id.toString(16).padStart(4, "0") + ":" + device.product_id.toString(16).padStart(4, "0");

/** What a request for this device can be: see RequestVerdict. upstream: the ids other projects list. */
export function requestVerdict(device: ReportDevice, upstream: Upstream = UPSTREAM): RequestVerdict {
  const name = [device.manufacturer, device.product].filter(Boolean).join(" ");
  const pages = pagesOf(device);
  const input = pages.some(isInput);
  if (HEADSET_WORDS.test(name) || (!input && pages.some((p) => p.page === TELEPHONY))) return { kind: "not-input", headset: true };
  if (!input && pages.length > 0 && (OTHER_WORDS.test(name) || pages.some(isOtherDevice))) return { kind: "not-input", headset: false };
  // Nothing to go by, or a collection that is not a plain one (a vendor channel, say), or an interface not seen whole,
  // or a project that knows the id: as before.
  if (pages.length === 0 || !pages.every(isPlain) || !seenWhole(device) || listedBy(usbIdOf(device), upstream).length > 0) {
    return { kind: "ask" };
  }
  return { kind: "no-channel" };
}
