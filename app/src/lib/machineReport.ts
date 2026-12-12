// The machine-readable block at the end of a report or a request: what the triage bot and the tools read, where the
// text above it is for people. It is an HTML comment, so GitHub does not show it where the issue is rendered (inside
// a form's code block it is shown as it is, as the last lines). tools/triage.py reads it back (machine_report).
//
//   <!-- perihub:report
//   {"v":1,"form":"request","usb":"1b80:b50c",...}
//   -->

/** What a user answered: yes, no, not sure, or the question was not asked. */
export type Answer = "yes" | "no" | "unsure" | "skipped";
/** What the app checked itself. */
export type CheckResult = "passed" | "failed" | "skipped" | "n/a";

export interface MachineReport {
  v: 1;
  /** A test report ("test") or a device request ("request"). */
  form: "test" | "request";
  /** The device's USB id, or its receiver's. */
  usb: string;
  /** The receiver's USB id for a device behind one. */
  receiver: string | null;
  slot: number | null;
  kind: "mouse" | "keyboard" | "receiver" | "other";
  brand: string;
  name: string;
  connection: "usb" | "receiver" | "bluetooth";
  version: string;
  /** The test branch and commit of a test build ("test/x@abc1234"), null for a release. */
  build: string | null;
  os: string;
  answers: Record<string, Answer>;
  checks: Record<string, CheckResult>;
  [more: string]: unknown;
}

/** "0.9.5 (test build test/x@abc1234)" as reportVersion writes it, taken apart. */
export function splitVersion(text: string): { version: string; build: string | null } {
  const m = /^(\S+) \(test build (\S+)\)$/.exec(text.trim());
  return m ? { version: m[1], build: m[2] } : { version: text.trim(), build: null };
}

/** "windows x86_64", "Windows 11 x86_64" or "linux x86_64" as the report's first line says it, by name. */
export function osName(system: string): string {
  if (/windows/i.test(system)) return "Windows";
  if (/linux/i.test(system)) return "Linux";
  return "Other";
}

/** What may not stand in the block as it is: a name comes from the device, so nothing in it may close the comment. */
const UNSAFE = /[<>&\u{2028}\u{2029}]/gu;

/** The block: one line of JSON between the two comment marks. <, > and & are written as unicode escapes, which
 * JSON reads back as the same characters. */
export function machineReportBlock(report: MachineReport): string {
  const json = JSON.stringify(report).replace(UNSAFE, (c) => "\\u" + c.codePointAt(0)!.toString(16).padStart(4, "0"));
  return "<!-- perihub:report\n" + json + "\n-->";
}
