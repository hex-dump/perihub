// What this computer already tried and sent for each device with "Test my device": the answers and checks of the last
// report, kept in the embedded browser. The prompt for an unconfirmed device (confirmPrompt.ts) asks only for what is
// still missing, and the wizard fills in the answers that still hold.
import { reportUsbId } from "./testReport";
import type { Answer, Candidate } from "./reportWizard";
import { saveTestOffers, type CheckId, type CheckResult } from "./saveTest";

export const HISTORY_KEY = "perihub.testHistory";

export interface TestRecord {
  /** When it was sent, in milliseconds since 1970. */
  at: number;
  answers: Record<string, Answer>;
  checks: Partial<Record<CheckId, CheckResult>>;
  /** The English text of each question answered: an answer is offered again only for the same value. */
  texts: Record<string, string>;
}

const hex = (id: number) => id.toString(16).padStart(4, "0");

/** The key a device is remembered by: the same one as the prompt's (one device, however it is connected). */
export function deviceKey(c: Candidate): string {
  const t = c.target;
  switch (t.type) {
    case "mouse":
      return "046d:" + hex(t.mouse.product_id);
    // Not the key of the mouse once it opens: everything is still to ask then.
    case "unopened":
      return "unopened:046d:" + hex(t.mouse.product_id);
    case "logitech":
      return t.device.wireless_id == null ? "046d:" + hex(t.receiver.product_id) + "-" + t.device.slot : "046d:w" + hex(t.device.wireless_id);
    case "corsair":
      return "1b1c:" + hex(t.info.product_id);
    case "peripheral":
      return t.info.key;
    case "g300":
      return "046d:c246";
    case "receiver":
      return "046d:" + hex(t.receiver.product_id);
    case "unknown":
      return reportUsbId(t.device);
  }
}

function all(): Record<string, TestRecord> {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(HISTORY_KEY) ?? "{}");
    if (saved && typeof saved === "object" && !Array.isArray(saved)) return saved as Record<string, TestRecord>;
  } catch {
    /* storage unavailable or not JSON */
  }
  return {};
}

/** What was sent last for this device, or null. */
export function lastReport(key: string): TestRecord | null {
  const r = all()[key];
  return r && typeof r === "object" && r.answers && r.checks ? r : null;
}

const done = (r: CheckResult | undefined) => r === "passed" || r === "failed";

/** Keeps a report that was sent. What it did not try keeps the result of an earlier report, so that a report that only
 * adds the unplugging check does not lose the answers given before. */
export function rememberReport(key: string, sent: Omit<TestRecord, "at">, at = Date.now()) {
  const before = lastReport(key);
  const answers = { ...(before?.answers ?? {}) };
  const texts = { ...(before?.texts ?? {}) };
  for (const [id, a] of Object.entries(sent.answers)) {
    if (a !== "skipped" || !answers[id]) {
      answers[id] = a;
      if (sent.texts[id]) texts[id] = sent.texts[id];
    }
  }
  const checks = { ...(before?.checks ?? {}) };
  for (const [id, r] of Object.entries(sent.checks) as [CheckId, CheckResult][]) {
    if (done(r) || !done(checks[id])) checks[id] = r;
  }
  try {
    localStorage.setItem(HISTORY_KEY, JSON.stringify({ ...all(), [key]: { at, answers, checks, texts } }));
  } catch {
    /* storage unavailable: the prompt asks for everything again */
  }
}

/** What is still missing for a device, in the order the wizard asks it: everything (never sent), the questions, the
 * save test, then its unplugging check, then its 15 seconds. null: nothing. A check that failed is a result, and is not
 * asked again. */
export type MissingStep = "all" | "questions" | "save" | "replug" | "undo";

export function missingStep(c: Candidate, record: TestRecord | null): MissingStep | null {
  if (!record) return "all";
  const answered = Object.values(record.answers).filter((a) => a !== "skipped");
  if (answered.length === 0) return "questions";
  const offers = saveTestOffers(c.target);
  if (!offers.save) return null;
  if (!done(record.checks.write_roundtrip)) return "save";
  if (record.checks.write_roundtrip === "failed") return null;
  if (offers.replug && !done(record.checks.kept_after_replug)) return "replug";
  if (offers.undo && !done(record.checks.undo_restored)) return "undo";
  return null;
}

/** The answers given before that still hold: the same question, with the same value read. */
export function earlierAnswers(record: TestRecord | null, texts: Record<string, string>): Record<string, Answer> {
  if (!record) return {};
  return Object.fromEntries(
    Object.entries(texts)
      .filter(([id, text]) => record.texts[id] === text && record.answers[id] && record.answers[id] !== "skipped")
      .map(([id]) => [id, record.answers[id]]),
  );
}
