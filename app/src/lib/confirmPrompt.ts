// A prompt to send a test report for a device that is not confirmed on real hardware yet. Which devices count is
// decided here only, over the devices the "Test my device" wizard offers (reportWizard.ts): a device the core marks
// `tested` (confirmed.rs) is left out, and so is one that is supported already. What it asks for is only what this
// computer has not sent yet (testHistory.ts): the whole report the first time, then one missing check at a time, each
// shown once; once nothing is missing it is not shown. Its button opens the wizard on that step.
import type { DeviceStatus } from "./api";
import { type Candidate, candidates } from "./reportWizard";
import { deviceKey, lastReport, missingStep, type MissingStep } from "./testHistory";

export const PROMPTED_KEY = "perihub.confirmPrompted";

export interface Unconfirmed {
  /** Stored once the prompt was shown, so it never comes back: the device's key, with the missing step after a "#"
   * when a report was sent already. */
  key: string;
  /** The device's own key, which its reports are remembered by. */
  device: string;
  /** What is still missing: the wizard opens on that step. */
  missing: MissingStep;
  /** The name the sidebar shows. */
  name: string;
  /** The device in the wizard's list: the wizard opens with it picked. */
  candidate: Candidate;
}

/** The key of a device that is asked about, or null for one that is not (confirmed, or not known well enough: a
 * receiver with nothing paired, a device PeriHub does not know yet). */
function promptKey(c: Candidate): string | null {
  const t = c.target;
  switch (t.type) {
    case "mouse":
      return t.mouse.verified || (t.mouse.cable_confirmed && !t.mouse.receiver && typeof t.mouse.bluetooth !== "number")
        ? null
        : deviceKey(c);
    case "logitech":
      return deviceKey(c);
    case "corsair":
      return t.info.tested ? null : deviceKey(c);
    case "peripheral":
      return t.info.tested ? null : deviceKey(c);
    default:
      return null;
  }
}

/** The connected devices nobody has confirmed on real hardware yet and that still miss something from this computer,
 * in the wizard's order. Nothing before the first scan is over: the lists are empty then, and would be a guess. */
export function unconfirmedDevices(status: DeviceStatus): Unconfirmed[] {
  if (!status.scanned) return [];
  return candidates(status, []).flatMap((candidate) => {
    const device = promptKey(candidate);
    if (device === null) return [];
    const missing = missingStep(candidate, lastReport(device));
    if (missing === null) return [];
    const key = missing === "all" ? device : device + "#" + missing;
    return [{ key, device, missing, name: candidate.name, candidate }];
  });
}

/** The keys already prompted, ever (empty when the storage is unavailable or holds something else). */
export function promptedKeys(): Set<string> {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(PROMPTED_KEY) ?? "[]");
    if (Array.isArray(saved)) return new Set(saved.filter((k): k is string => typeof k === "string"));
  } catch {
    /* storage unavailable or not JSON */
  }
  return new Set();
}

export function markPrompted(key: string) {
  try {
    localStorage.setItem(PROMPTED_KEY, JSON.stringify([...new Set([...promptedKeys(), key])]));
  } catch {
    /* storage unavailable */
  }
}

/** The first unconfirmed device not prompted yet. `seen` holds this session's keys, for when the storage cannot keep them.
 * `open` tells a device whose own page is on screen: that page says it is unconfirmed already, so it is passed over
 * (and not remembered: it was not shown) until the user is on another page. */
export function nextToPrompt(
  status: DeviceStatus,
  seen: ReadonlySet<string> = new Set(),
  open: (d: Unconfirmed) => boolean = () => false,
): Unconfirmed | null {
  const done = promptedKeys();
  return unconfirmedDevices(status).find((d) => !done.has(d.key) && !seen.has(d.key) && !open(d)) ?? null;
}
