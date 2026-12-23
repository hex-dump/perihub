import { describe, expect, it } from "vitest";
import cases from "../../../tools/request-filter-cases.json";
import upstreamSeen from "../../../tools/upstream-seen.json";
import type { DescriptorCollection, ReportDevice } from "./api";
import { requestVerdict, usbIdOf, type Upstream } from "./requestFilter";

interface Case {
  name: string;
  issue: number | null;
  usb: string;
  saw: string[];
  upstream: string[];
  verdict: "ask" | "no-channel" | "not-input";
  headset?: boolean;
}
const all = cases.cases as Case[];

/** The ReportDevice behind a "What PeriHub saw" block, as the app wrote it (deviceDetails): the name, the id, the
 * collections and the shape of each report descriptor. The raw bytes are not needed by the rules. */
function deviceOf(saw: string[]): ReportDevice {
  const text = saw.join("\n");
  const [, vendor, product] = /^USB ID: ([0-9a-f]{4}):([0-9a-f]{4}) \((USB|Bluetooth)\)$/m.exec(text)!;
  const where = (n: string | undefined) => (n === undefined ? -1 : Number(n));
  const collections = [...text.matchAll(/^ {2}(?:interface (\d+)|no interface number), usage page ([0-9a-f]{4}), usage ([0-9a-f]{4})$/gm)].map(
    (m) => ({ interface: where(m[1]), usage_page: parseInt(m[2], 16), usage: parseInt(m[3], 16) }),
  );
  const descriptors = [
    ...[...text.matchAll(/^ {2}(?:interface (\d+)|no interface number), \d+ bytes: (.+)$/gm)].map((m) => ({
      interface: where(m[1]),
      hex: "00",
      collections:
        m[2] === "read, not understood"
          ? null
          : m[2].split("; ").map((part): DescriptorCollection => {
              const [, page, usage] = /^usage page ([0-9a-f]{4}), usage ([0-9a-f]{4})/.exec(part)!;
              return { usage_page: parseInt(page, 16), usage: parseInt(usage, 16), reports: [] };
            }),
    })),
    ...[...text.matchAll(/^ {2}(?:interface (\d+)|no interface number): not read$/gm)].map((m) => ({
      interface: where(m[1]),
      hex: null,
      collections: null,
    })),
  ];
  return {
    vendor_id: parseInt(vendor, 16),
    product_id: parseInt(product, 16),
    manufacturer: null,
    product: /^Device: (.+)$/m.exec(text)![1],
    bus: /\(Bluetooth\)/.test(text) ? "Bluetooth" : "USB",
    collections,
    release: null,
    usb_interfaces: null,
    descriptors,
    feature_reports: null,
  };
}

const listing = (c: Case): Upstream => Object.fromEntries(c.upstream.map((project) => [project, [c.usb]]));

describe("what a request for a device can be", () => {
  it.each(all.map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const device = deviceOf(c.saw);
    expect(usbIdOf(device)).toBe(c.usb);
    const verdict = requestVerdict(device, listing(c));
    expect(verdict.kind).toBe(c.verdict);
    if (verdict.kind === "not-input") expect(verdict.headset).toBe(c.headset ?? false);
  });

  it("gives the real requests the same verdict with the real lists of the projects (tools/upstream-seen.json)", () => {
    const real = all.filter((c) => c.issue !== null);
    expect(real.map((c) => c.issue)).toEqual([260, 95, 93, 86, 199, 175, 261, 69, 478]);
    for (const c of real) expect(requestVerdict(deviceOf(c.saw), upstreamSeen).kind, "#" + c.issue).toBe(c.verdict);
  });

  it("table of the real issues: only the audio card and the headset are turned away, and the plain ones can still be asked for", () => {
    const byIssue = new Map(all.filter((c) => c.issue !== null).map((c) => [c.issue, requestVerdict(deviceOf(c.saw), upstreamSeen).kind]));
    expect(Object.fromEntries(byIssue)).toEqual({
      260: "not-input",
      95: "no-channel",
      93: "no-channel",
      86: "no-channel",
      199: "no-channel",
      175: "ask",
      261: "no-channel",
      69: "ask",
      478: "not-input",
    });
  });

  it("keeps the keyboards of issues #261 and #69 requestable: the first behind the link, the second with its button", () => {
    const issue = (n: number) => all.find((c) => c.issue === n)!;
    // #261 shows only keys, system keys and media keys, and no project lists its id: no button, but the link goes on.
    expect(requestVerdict(deviceOf(issue(261).saw), upstreamSeen).kind).toBe("no-channel");
    // #69 has a vendor collection (usage page ff1c): the request is offered as before.
    expect(requestVerdict(deviceOf(issue(69).saw), upstreamSeen).kind).toBe("ask");
  });

  it("asks when a project lists the id, but not for libratbag's Logitech ids, which are HID++ on a vendor collection", () => {
    const plain = deviceOf(all.find((c) => c.issue === 95)!.saw);
    expect(requestVerdict(plain, { libratbag: ["046d:c077"] }).kind).toBe("no-channel");
    expect(requestVerdict(plain, { libratbag: ["046d:c077"], OpenRGB: ["046d:c077"] }).kind).toBe("ask");
    const other = { ...plain, vendor_id: 0x1532, product_id: 0x00c1 };
    expect(requestVerdict(other, { openrazer: ["1532:00c1"] }).kind).toBe("ask");
    expect(requestVerdict(other, { libratbag: ["1532:00c1"] }).kind).toBe("ask");
  });

  it("does not mistake a keyboard or mouse for an audio device because of a word in its name", () => {
    const mouse = { ...deviceOf(all.find((c) => c.issue === 95)!.saw), product: "Audio Zone Gaming Mouse" };
    expect(requestVerdict(mouse, {}).kind).toBe("no-channel");
    const card = { ...mouse, collections: [{ interface: 3, usage_page: 0x0c, usage: 1 }], descriptors: [] };
    expect(requestVerdict(card, {})).toEqual({ kind: "not-input", headset: false });
  });

  it("closes the headsets and microphones by name or by their telephony collection, in no list at all", () => {
    const base = deviceOf(all.find((c) => c.issue === 260)!.saw);
    expect(requestVerdict({ ...base, product: "Acme Headset" }, {})).toEqual({ kind: "not-input", headset: true });
    expect(requestVerdict({ ...base, product: "Acme USB Microphone" }, {})).toEqual({ kind: "not-input", headset: true });
    expect(requestVerdict({ ...base, product: "PRO X", collections: [{ interface: 3, usage_page: 0x0b, usage: 5 }] }, {})).toEqual({
      kind: "not-input",
      headset: true,
    });
  });

  it("turns away a gamepad or a touch device, with no name to say so", () => {
    const base = deviceOf(all.find((c) => c.issue === 260)!.saw);
    for (const [page, usage] of [[0x01, 0x05], [0x01, 0x04], [0x0d, 0x04]]) {
      const device = { ...base, product: "Acme Thing", collections: [{ interface: 0, usage_page: page, usage }], descriptors: [] };
      expect(requestVerdict(device, {}), page + ":" + usage).toEqual({ kind: "not-input", headset: false });
    }
  });

  it("asks when it cannot tell: no collections, an interface whose descriptor failed, a collection that is not plain", () => {
    const keyboard = { ...deviceOf(all.find((c) => c.issue === 261)!.saw) };
    expect(requestVerdict(keyboard, {}).kind).toBe("no-channel");
    expect(requestVerdict({ ...keyboard, collections: [], descriptors: [] }, {}).kind).toBe("ask");
    expect(requestVerdict({ ...keyboard, descriptors: [{ interface: 0, hex: null, collections: null }] }, {}).kind).toBe("ask");
    expect(requestVerdict({ ...keyboard, descriptors: [{ interface: 0, hex: "00", collections: null }] }, {}).kind).toBe("ask");
    const lamps = { ...keyboard, collections: [...keyboard.collections, { interface: 2, usage_page: 0x59, usage: 1 }] };
    expect(requestVerdict(lamps, {}).kind).toBe("ask");
    const vendor = { ...keyboard, collections: [...keyboard.collections, { interface: 2, usage_page: 0xff00, usage: 1 }] };
    expect(requestVerdict(vendor, {}).kind).toBe("ask");
    // A vendor collection that only the report descriptor of an interface shows (Linux lists one collection per interface).
    const hidden = {
      ...keyboard,
      descriptors: [{ interface: 0, hex: "00", collections: [{ usage_page: 0xff00, usage: 1, reports: [] }] }],
    };
    expect(requestVerdict(hidden, {}).kind).toBe("ask");
  });
});
