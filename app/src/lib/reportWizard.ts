// The guided test report: which devices can be tested, the read-only readings the wizard asks for,
// the checklist, and the form the report goes into. The report text and the form's address come from
// the builders in testReport.ts (they pick the form): this file only adds the readings, the hiding of
// private details and the checklist to them.
import type {
  api as Api, CorsairInfo, DeviceStatus, G300Info, LogitechLive, MouseInfo, MouseLive, MouseState, PeripheralInfo,
  ProfileSettings, ReceiverReport, ReportDevice, UnopenedMouse, UnsupportedReceiverDevice,
} from "./api";
import { inEnglish, t } from "./i18n/index.svelte";
import {
  type Answer, type AppFacts, type CheckResult, type DeviceFacts, machineReport, machineReportBlock, type MachineReport, splitMachineReport,
} from "./machineReport";
import { type FormQuestion, REQUEST_QUESTIONS, TEST_QUESTIONS } from "./githubDraft";
import type { IssueDraft } from "./githubSend";
import { MAX_LINK, fitsGithubLink } from "./githubLink";
import { errorText } from "./api";
import { uniqueBy } from "./unique";
import { colorName, describe } from "./g300";
import { english, kindName } from "./logitechFeatures";
import { type Hidden, mergeHidden, redact } from "./redact";
import { type RequestVerdict, requestVerdict } from "./requestFilter";
import {
  corsairTest, deviceRequestUrl, deviceTestFormUrl, g300Test, mouseUsbId, peripheralTest, RECORDING_HEADING,
  receiverTest, reportDeviceName, reportUsbId, requestFacts, testFormUrl, unopenedTest,
} from "./testReport";

export type DeviceKind = "mouse" | "keyboard" | "other";

/** What is tested, as PeriHub knows it. */
export type Target =
  | { type: "mouse"; mouse: MouseInfo }
  | { type: "unopened"; mouse: UnopenedMouse }
  | { type: "g300"; info: G300Info }
  | { type: "corsair"; info: CorsairInfo }
  | { type: "peripheral"; info: PeripheralInfo }
  | { type: "logitech"; receiver: ReceiverReport; device: UnsupportedReceiverDevice }
  | { type: "receiver"; receiver: ReceiverReport }
  | { type: "unknown"; device: ReportDevice };

/** A device the user can pick. */
export interface Candidate {
  /** The same one again after the device was read again. */
  id: string;
  name: string;
  /** "Supported", "Experimental", "Read-only", "Not opened" or "Not supported yet". */
  state: string;
  kind: DeviceKind;
  target: Target;
  /** What a request for a device PeriHub does not know can be (see requestFilter.ts): "no-channel" is listed but not
   * picked, until the user says its official software changes settings. */
  request?: RequestVerdict;
}

const hex = (id: number) => id.toString(16).padStart(4, "0");

/** Logitech HID++ device kinds: keyboards and numpads, mice and trackballs. */
function logitechKind(kind: number | null): DeviceKind {
  if (kind === 0 || kind === 2) return "keyboard";
  if (kind === 3 || kind === 5) return "mouse";
  return "other";
}

/** The devices to pick from: the connected ones PeriHub supports or reads, then the ones it does not know.
 * `unknown` as the device report lists it, without the QMK keyboards (they have their own page). */
export function candidates(status: DeviceStatus, unknown: ReportDevice[]): Candidate[] {
  const list: Candidate[] = [];
  if (status.mouse) {
    const m = status.mouse;
    list.push({
      id: `mouse:${m.product_id}`,
      name: `Logitech ${m.model}`,
      state: m.experimental ? (m.receiver_confirmed || (m.cable_confirmed && !m.receiver) ? "Supported" : "Experimental") : m.verified ? "Supported" : "Read-only",
      kind: "mouse",
      target: { type: "mouse", mouse: m },
    });
  }
  // Recognized, and the opening failed: there is a report of where it stopped, and nothing to try on it.
  for (const m of status.mouse_unopened ?? []) {
    list.push({
      id: `unopened:${mouseUsbId(m)}${m.link ? `-${m.link.slot}` : ""}`,
      name: `Logitech ${m.model}`,
      state: "Not opened",
      kind: "mouse",
      target: { type: "unopened", mouse: m },
    });
  }
  if (status.g300) {
    list.push({ id: "g300", name: "Logitech G300", state: "Supported", kind: "mouse", target: { type: "g300", info: status.g300 } });
  }
  for (const info of status.corsair) {
    list.push({
      id: `corsair:${info.product_id}`,
      name: `Corsair ${info.model}`,
      state: info.tested ? "Supported" : "Experimental",
      kind: info.kind,
      target: { type: "corsair", info },
    });
  }
  for (const info of status.peripherals) {
    list.push({
      id: `peripheral:${info.key}`,
      name: `${info.brand} ${info.model}`,
      state: info.tested ? "Supported" : info.editable ? "Experimental" : "Read-only",
      kind: info.kind,
      target: { type: "peripheral", info },
    });
  }
  for (const receiver of status.receivers) {
    for (const device of receiver.unsupported) {
      list.push({
        id: `logitech:${hex(receiver.product_id)}-${device.slot}`,
        name: `Logitech ${device.name ?? kindName(device.kind, english)}`,
        state: !device.read_only && device.dpi && !device.onboard ? "Experimental" : "Read-only",
        kind: logitechKind(device.kind),
        target: { type: "logitech", receiver, device },
      });
    }
    // A receiver that answers nothing it can be tested through, as on the mouse page. Not one whose mouse failed to
    // open: the mouse's own report says more.
    const failed = (status.mouse_unopened ?? []).some((m) => m.link?.receiver_id === receiver.product_id);
    if (receiver.unsupported.length === 0 && !failed && !(receiver.unifying && receiver.denied)) {
      list.push({
        id: `receiver:${hex(receiver.product_id)}`,
        name: receiver.name,
        state: "Not supported yet",
        kind: "other",
        target: { type: "receiver", receiver },
      });
    }
  }
  const shown = new Set([
    ...status.qmk.map((k) => k.key),
    ...status.receivers.filter((r) => r.direct).map((r) => `046d:${hex(r.product_id)}`),
  ]);
  for (const device of unknown) {
    if (shown.has(reportUsbId(device))) continue;
    // Not a mouse, keyboard or receiver (a headset, an audio card, a gamepad...): nothing to request, nothing to list.
    const request = requestVerdict(device);
    if (request.kind === "not-input") continue;
    list.push({
      id: `unknown:${reportUsbId(device)}`,
      name: reportDeviceName(device),
      state: "Not supported yet",
      kind: "other",
      target: { type: "unknown", device },
      request,
    });
  }
  // One id per device: a device with several collections or reports must not be listed twice (the list is keyed by it).
  return uniqueBy(list, (c) => c.id);
}

// ---- Readings ----

/** What the wizard may ask of the app to read a device: these only read. Nothing that saves, changes or tries a
 * setting: the optional save test (saveTest.ts) has its own WriteTestApi, used only after the tester agreed. */
export type ReadOnlyApi = Pick<
  typeof Api,
  "status" | "devicesForReport" | "mouseLive" | "mouseState" | "g300Info" | "peripheralInfo" | "logitechLive"
>;

export interface Reading {
  label: string;
  state: "wait" | "run" | "ok" | "fail" | "skip";
  detail?: string;
}

export interface Probed {
  candidate: Candidate;
  /** What a Logitech device PeriHub knows by its features shows now. */
  live: LogitechLive | null;
  /** A Logitech mouse with onboard memory: what changes while it is used, and its profiles. */
  mouseLive: MouseLive | null;
  mouseState: MouseState | null;
  readings: Reading[];
}

/** The readings to do for a device, by what it is. */
function plan(c: Candidate): Reading[] {
  const refresh: Reading = { label: t("settings.wizard.read.knows"), state: "wait" };
  switch (c.target.type) {
    case "mouse":
      return [refresh, { label: t("settings.wizard.read.profileDpiBattery"), state: "wait" }];
    case "g300":
      return [refresh, { label: t("settings.wizard.read.activeProfile"), state: "wait" }];
    case "peripheral":
      return [refresh, { label: t("settings.wizard.read.settingsAnswers"), state: "wait" }];
    case "logitech":
      return [refresh, { label: t("settings.wizard.read.batteryDpi"), state: "wait" }];
    default:
      return [refresh];
  }
}

const finding = (list: Candidate[], id: string) => list.find((c) => c.id === id);

/**
 * Reads the device again, and only reads. `onProgress` gets the list of readings every time one
 * changes. A reading that fails does not stop the others: the report then says what could not be read.
 */
export async function readDevice(
  start: Candidate,
  io: ReadOnlyApi,
  onProgress: (readings: Reading[]) => void = () => {},
): Promise<Probed> {
  const readings = plan(start);
  let candidate = start;
  let live: LogitechLive | null = null;
  let mouseLive: MouseLive | null = null;
  let mouseState: MouseState | null = null;
  const report = () => onProgress(readings.map((r) => ({ ...r })));
  const step = async (i: number, work: () => Promise<string | void>) => {
    readings[i].state = "run";
    report();
    try {
      const detail = await work();
      Object.assign(readings[i], { state: "ok", detail: detail || undefined });
    } catch (e) {
      Object.assign(readings[i], { state: "fail", detail: errorText(e) });
    }
    report();
  };
  const skip = (i: number, detail: string) => {
    Object.assign(readings[i], { state: "skip", detail });
    report();
  };

  let present = true;
  await step(0, async () => {
    const [status, unknown] = await Promise.all([
      io.status(),
      start.target.type === "unknown" ? io.devicesForReport() : Promise.resolve([]),
    ]);
    const now = finding(candidates(status, unknown), start.id);
    if (!now) {
      present = false;
      throw new Error(t("settings.wizard.read.gone"));
    }
    candidate = now;
  });
  if (!present) {
    for (let i = 1; i < readings.length; i++) skip(i, t("settings.wizard.read.notDone"));
    return { candidate, live, mouseLive, mouseState, readings };
  }

  const tg = candidate.target;
  if (tg.type === "mouse") {
    await step(1, async () => {
      const l = await io.mouseLive();
      mouseLive = l;
      // Its profiles, for the questions and the save test: a mouse that cannot give them still has its report.
      mouseState = (await io.mouseState().catch(() => null)) ?? null;
      return `${t("settings.wizard.read.mouse", { profile: l.active_profile, dpi: l.current_dpi })}${l.battery ? t("settings.wizard.read.battery", { percent: l.battery.percent }) : ""}`;
    });
  } else if (tg.type === "g300") {
    await step(1, async () => {
      const info = await io.g300Info();
      candidate = { ...candidate, target: { type: "g300", info } };
      return t("settings.wizard.read.g300", { profile: info.active_profile, level: info.active_level + 1 });
    });
  } else if (tg.type === "peripheral") {
    await step(1, async () => {
      const info = await io.peripheralInfo(tg.info.key);
      candidate = { ...candidate, target: { type: "peripheral", info } };
      return t("settings.wizard.read.answers", { count: info.raw.length });
    });
  } else if (tg.type === "logitech") {
    if (tg.receiver.open_slots.includes(tg.device.slot)) {
      await step(1, async () => {
        const l = await io.logitechLive(tg.receiver.product_id, tg.device.slot);
        live = l;
        return `${l.dpi === null ? t("settings.wizard.read.noDpi") : t("settings.wizard.read.dpi", { dpi: l.dpi })}${l.battery ? t("settings.wizard.read.battery", { percent: l.battery.percent }) : ""}`;
      });
    } else {
      skip(1, t("settings.wizard.read.asleep"));
    }
  }
  return { candidate, live, mouseLive, mouseState, readings };
}

// ---- The form ----

/** The longest address GitHub takes as it is; [fitsGithubLink] also checks it fits through the login page. */
export const MAX_URL_LENGTH = MAX_LINK;

/** The form for a device PeriHub does not know: a request, not a test report, so no write log. */
const DEVICE_REQUEST = "template=device_request.yml";

/** The fields that hold the report text, by form. */
const TEXT_FIELDS = ["report", "details"];

/** The form with its fields, from the builders of testReport.ts. `recording`: a USB recording of the official
 * software, for the request of a device PeriHub does not know. `software`: the program the user says changes the
 * settings of a device PeriHub sees no channel on. */
export function formAddress(
  c: Candidate,
  live: LogitechLive | null,
  version: string,
  system: string,
  recording: string | null = null,
  software = "",
  model = "",
): string {
  const address = builderAddress(c, live, version, system, recording, software, model);
  // The test form's only dropdown: what the device is (the mouse's own builder fills it in already).
  if (address.includes(DEVICE_REQUEST) || address.includes("device-type=")) return address;
  const type = c.target.type === "receiver" ? "Receiver" : c.kind === "mouse" ? "Mouse" : c.kind === "keyboard" ? "Keyboard" : null;
  return type ? address + "&device-type=" + type : address;
}

function builderAddress(
  c: Candidate,
  live: LogitechLive | null,
  version: string,
  system: string,
  recording: string | null,
  software: string,
  model: string,
): string {
  const t = c.target;
  switch (t.type) {
    case "mouse":
      return testFormUrl(t.mouse, version, system);
    case "unopened":
      return deviceTestFormUrl(unopenedTest(t.mouse, version, system), version, system);
    case "g300":
      return deviceTestFormUrl(g300Test(t.info, describe, version, system), version, system);
    case "corsair":
      return deviceTestFormUrl(corsairTest(t.info, version, system), version, system);
    case "peripheral":
      return deviceTestFormUrl(peripheralTest(t.info, version, system), version, system);
    case "logitech":
      return deviceTestFormUrl(receiverTest(t.receiver, t.device, version, system, live), version, system);
    case "receiver":
      return deviceTestFormUrl(receiverTest(t.receiver, null, version, system), version, system);
    case "unknown":
      return deviceRequestUrl(t.device, version, system, recording, software, model);
  }
}

/** What goes into the form: every field after the private details were hidden. */
export interface Form {
  /** The address up to the fields, as the app opens only those. */
  base: string;
  fields: [name: string, value: string][];
  /** The field that holds the report. */
  textField: string;
  hidden: Hidden[];
  /** The block for the triage (machineReport.ts), after the report: kept apart, so that a direct issue puts it after the
   * whole body. Empty: none. */
  block: string;
}

/** The sections of a device request that PeriHub writes from the device's report descriptors, its feature
 * reports and a recording it has already filtered: their long runs of hex are bytes, not ids, and the second net
 * of redact() would hide every one of them (the raw descriptors of issue #93 arrived as "[id hidden]"). They are
 * the last sections of the details (deviceDetails), so everything from the first of them on stays as it is. */
const BYTE_SECTIONS = ["Raw descriptors (hex):", "Feature reports (read only):", RECORDING_HEADING];

/** redact(), leaving the byte sections of a device request alone. */
export function redactDetails(text: string, names: string[]): ReturnType<typeof redact> {
  const lines = text.split("\n");
  const at = lines.findIndex((l) => BYTE_SECTIONS.includes(l));
  if (at < 0) return redact(text, names);
  const head = redact(lines.slice(0, at).join("\n"), names);
  return { text: [head.text, ...lines.slice(at)].join("\n"), hidden: head.hidden };
}

/** Splits the address of a form from the builders, adds the writes of this session (lines from
 * `writeLogLines`, a test report only) and `extra` (the answers and the save test) to the report and hides the private
 * details in every field. `names`: user names to hide (see `userNames`). `block`: the block for the triage, added
 * after the hiding (it holds only what PeriHub wrote itself). */
/** The block of a request, with the program the user typed hidden like any other text the user wrote: the rest of
 * the block comes from the device and the app, and is left whole. */
export function redactBlockSoftware(block: string, names: string[]): { block: string; hidden: Hidden[] } {
  const json = block.split("\n")[1] ?? "";
  let report: MachineReport;
  try {
    report = JSON.parse(json);
  } catch {
    return { block, hidden: [] };
  }
  if (!report.software) return { block, hidden: [] };
  const r = redact(report.software, names);
  return { block: machineReportBlock({ ...report, software: r.text }), hidden: r.hidden };
}

export function prepareForm(address: string, extra: string, names: string[], writes: string[] = [], block = ""): Form {
  const base = address.slice(0, address.indexOf("&") + 1);
  const hidden: Hidden[][] = [];
  const fields: [string, string][] = [];
  let textField = "";
  for (let [name, value] of new URLSearchParams(address.slice(base.length))) {
    const isText = TEXT_FIELDS.includes(name);
    if (isText) textField = name;
    // A request's details end with its block (testReport.ts): taken out here, so that it is never hidden in part and
    // always goes last, like the block of a test report.
    if (isText) {
      const split = splitMachineReport(value);
      value = split.text;
      if (!block && split.block) {
        const r = redactBlockSoftware(split.block, names);
        block = r.block;
        hidden.push(r.hidden);
      }
    }
    // Like the other test reports: the writes right after the report, before the checklist.
    const report = isText && writes.length && !address.includes(DEVICE_REQUEST) ? [value, ...writes].join("\n") : value;
    const text = isText && extra ? `${report}\n\n${extra}` : report;
    const r = isText && address.includes(DEVICE_REQUEST) ? redactDetails(text, names) : redact(text, names);
    hidden.push(r.hidden);
    fields.push([name, r.text]);
  }
  return { base, fields, textField, hidden: mergeHidden(hidden), block };
}

/** The report as it goes into its box (or is copied): the text, then the block (a request's on the next line, as its
 * details have it, a test report's after an empty line). */
export function reportText(form: Form): string {
  const text = form.fields.find(([name]) => name === form.textField)?.[1] ?? "";
  if (!form.block) return text;
  return text + (form.base.includes(DEVICE_REQUEST) ? "\n" : "\n\n") + form.block;
}

/** The address to open. `withReport` false: the report field left out of the address altogether, to be pasted. Not
 * even a note in it: GitHub gives a field filled in through the address back as it was, and a tester could not
 * paste over it (issues #124, #152, #156, #157). */
export function formUrl(form: Form, withReport = true): string {
  const query = form.fields
    .filter(([name]) => withReport || name !== form.textField)
    .map(([name, value]) => `${name}=${encodeURIComponent(name === form.textField ? reportText(form) : value)}`);
  return `${form.base}${query.join("&")}`;
}

/** The report does not fit in an address: it is copied, and pasted into the form. */
export const needsPaste = (form: Form): boolean => !fitsGithubLink(formUrl(form));

// ---- The questions ----

/** How the tester answered a question about a value PeriHub read. "skipped": not answered. */
export type { Answer };

export interface Question {
  /** The same in every report: tools/triage.py reads the answers by it. */
  id: string;
  /** The question with the value PeriHub read, in the language of the interface (in English for the report, through
   * inEnglish). */
  text: () => string;
}

const hzOf = (s: ProfileSettings): number | null => s.report_rate_hz || (s.report_rate_ms ? Math.round(1000 / s.report_rate_ms) : null);

/** The questions about what the reading found, each with the value PeriHub read: only values it really has. */
export function questions(p: Probed): Question[] {
  const c = p.candidate;
  const tg = c.target;
  const name = c.name;
  const list: Question[] = [];
  const ask = (id: string, text: () => string) => list.push({ id, text });
  if (tg.type === "unknown") return list;
  ask("name", () => t("settings.wizard.q.name", { name }));
  const firmware = (value: string | null | undefined) => {
    if (value) ask("firmware", () => t("settings.wizard.q.firmware", { firmware: value }));
  };
  const battery = (percent: number | null | undefined) => {
    if (percent != null) ask("battery", () => t("settings.wizard.q.battery", { percent }));
  };
  switch (tg.type) {
    case "mouse": {
      const m = tg.mouse;
      firmware(m.firmware.map((f) => f.name + " " + f.version).join(", "));
      const s = p.mouseState;
      const profile = s?.profiles.find((x) => x.number === s.active_profile);
      if (s && profile) {
        ask("profile", () => t("settings.wizard.q.profile", { profile: profile.number, count: s.profiles.length }));
        const levels = profile.settings.dpi_levels.join(" / ");
        ask("dpi", () => t("settings.wizard.q.dpiLevels", { dpi: s.current_dpi, levels, name }));
        const hz = m.extended?.rate_now_hz ?? hzOf(profile.settings);
        if (hz) ask("polling", () => t("settings.wizard.q.polling", { hz, name }));
      } else if (p.mouseLive) {
        const dpi = p.mouseLive.current_dpi;
        ask("dpi", () => t("settings.wizard.q.dpi", { dpi, name }));
      }
      battery(p.mouseLive?.battery?.percent);
      break;
    }
    case "g300": {
      const info = tg.info;
      const profile = info.profiles[info.active_profile - 1];
      if (profile) {
        const dpi = profile.dpi_levels[info.active_level];
        ask("profile", () => t("settings.wizard.q.g300Level", { profile: info.active_profile, level: info.active_level + 1, dpi }));
        if (profile.report_rate_hz) {
          const hz = profile.report_rate_hz;
          ask("polling", () => t("settings.wizard.q.polling", { hz, name }));
        }
        ask("colour", () => t("settings.wizard.q.colour", { colour: colorName(profile.color), name }));
      }
      break;
    }
    case "corsair": {
      const info = tg.info;
      firmware(info.firmware);
      if (info.polling_hz) {
        const hz = info.polling_hz;
        ask("polling", () => t("settings.wizard.q.polling", { hz, name }));
      }
      if (info.kind === "mouse" && info.dpi) {
        const dpi = info.dpi;
        ask("dpi", () => t("settings.wizard.q.dpi", { dpi, name }));
      }
      battery(info.battery);
      break;
    }
    case "peripheral": {
      const info = tg.info;
      const set = info.settings;
      firmware(info.firmware);
      if (info.kind === "mouse" && info.profiles > 1 && info.active_profile) {
        const profile = info.active_profile;
        ask("profile", () => t("settings.wizard.q.profile", { profile, count: info.profiles }));
      }
      if (info.kind === "mouse" && set.dpi_levels.length) {
        const level = Math.min(Math.max((info.active_dpi ?? 1) - 1, 0), set.dpi_levels.length - 1);
        const dpi = set.dpi_levels[level];
        const levels = set.dpi_levels.join(" / ");
        // Legacy Corsair mice (SCIMITAR RGB, HARPOON RGB) read DPI from the mouse's own memory, which iCUE does not have to show (issue #318).
        const onboard = info.vendor_id === 0x1b1c && (info.product_id === 0x1b1e || info.product_id === 0x1b3c);
        ask("dpi", () =>
          onboard ? t("settings.wizard.q.dpiOnboard", { dpi, levels, name }) : t("settings.wizard.q.dpiLevels", { dpi, levels, name }),
        );
      }
      if (set.polling_hz) {
        const hz = set.polling_hz;
        ask("polling", () => t("settings.wizard.q.polling", { hz, name }));
      }
      const lit = set.leds.findIndex((l) => l.brightness !== null);
      if (lit >= 0) {
        const value = set.leds[lit].brightness + " %";
        ask("brightness", () => t("settings.wizard.q.brightness", { value, name }));
      }
      battery(info.battery?.level);
      break;
    }
    case "logitech": {
      firmware(tg.device.firmware.join(", "));
      const live = p.live;
      if (live?.dpi != null) {
        const dpi = live.dpi;
        ask("dpi", () => t("settings.wizard.q.dpi", { dpi, name }));
      }
      if (live?.lighting?.brightness != null) {
        const value = String(live.lighting.brightness);
        ask("brightness", () => t("settings.wizard.q.brightness", { value, name }));
      }
      battery(live?.battery?.percent ?? tg.device.battery?.percent);
      break;
    }
    default:
      break;
  }
  return list;
}

const ANSWER_WORDS: Record<Exclude<Answer, "skipped">, string> = { yes: "yes", no: "no", unsure: "not sure" };

/** The answers as lines of the report, in English: only what the tester answered. */
export function answersText(list: Question[], answers: Record<string, Answer>): string {
  const answered = list.filter((q) => answers[q.id] && answers[q.id] !== "skipped");
  if (answered.length === 0) return "";
  return [
    "Checked by the tester (what PeriHub read, and the answer):",
    ...answered.map((q) => "  [" + ANSWER_WORDS[answers[q.id] as Exclude<Answer, "skipped">] + "] " + inEnglish(q.text)),
  ].join("\n");
}

/** Every question with its answer, "skipped" where there is none: for the block. */
export function answerMap(list: Question[], answers: Record<string, Answer>): Record<string, Answer> {
  return Object.fromEntries(list.map((q) => [q.id, answers[q.id] ?? "skipped"]));
}

/** The state of a candidate for the screen: the codes stay as they are for the logic. */
export function stateText(state: string): string {
  switch (state) {
    case "Supported":
      return t("settings.wizard.state.supported");
    case "Experimental":
      return t("settings.wizard.state.experimental");
    case "Read-only":
      return t("settings.wizard.state.readOnly");
    case "Not opened":
      return t("shell.status.notOpened");
    case "Not supported yet":
      return t("settings.wizard.state.notYet");
    default:
      return state;
  }
}

// ---- The block for the machine ----

/** What the triage reads (tools/triage.py, read_block), the same whichever way a report is sent: in the report's box
 * after the text when it goes through the form's link or is pasted, after the whole body when the issue is made
 * directly (issueDraft). Written by machineReport.ts, as the block of a request is. */
export type ReportMeta = MachineReport;

/** What the block says about the device itself. */
export function deviceMeta(c: Candidate): DeviceFacts {
  const tg = c.target;
  const kind = c.kind;
  switch (tg.type) {
    case "mouse":
    case "unopened": {
      const m = tg.mouse;
      return {
        usb: mouseUsbId(m),
        receiver: m.link ? "046d:" + hex(m.link.receiver_id) : null,
        slot: m.link?.slot ?? null,
        kind: "mouse",
        brand: "Logitech",
        name: c.name,
        connection: typeof m.bluetooth === "number" ? "bluetooth" : m.link || (tg.type === "mouse" && tg.mouse.receiver) ? "receiver" : "usb",
      };
    }
    case "g300":
      return { usb: "046d:c246", receiver: null, slot: null, kind: "mouse", brand: "Logitech", name: c.name, connection: "usb" };
    case "corsair": {
      const i = tg.info;
      return {
        usb: "1b1c:" + hex(i.product_id),
        receiver: i.receiver ? "1b1c:" + hex(i.receiver) : null,
        slot: null,
        kind,
        brand: "Corsair",
        name: c.name,
        connection: i.receiver ? "receiver" : "usb",
      };
    }
    case "peripheral":
      return { usb: tg.info.key, receiver: null, slot: null, kind, brand: tg.info.brand, name: c.name, connection: "usb" };
    case "logitech": {
      const r = tg.receiver;
      const d = tg.device;
      const receiver = "046d:" + hex(r.product_id);
      return {
        usb: r.direct || d.wireless_id == null ? receiver : "046d:" + hex(d.wireless_id),
        receiver: r.direct ? null : receiver,
        slot: r.direct ? null : d.slot,
        kind,
        brand: "Logitech",
        name: c.name,
        connection: r.direct ? (/bluetooth/i.test(r.name) ? "bluetooth" : "usb") : "receiver",
      };
    }
    case "receiver": {
      const id = "046d:" + hex(tg.receiver.product_id);
      return { usb: id, receiver: id, slot: null, kind: "receiver", brand: "Logitech", name: c.name, connection: "usb" };
    }
    case "unknown":
      // The same as the block of its request says (testReport.ts).
      return requestFacts(tg.device);
  }
}

/** The whole block's contents. app.version: the version alone, without the test build (that is "build"). */
export function reportMeta(
  c: Candidate,
  app: AppFacts,
  answers: Record<string, Answer>,
  checks: Record<string, CheckResult>,
  family?: string,
): ReportMeta {
  return machineReport(c.target.type === "unknown" ? "request" : "test", deviceMeta(c), app, answers, checks, { family });
}

// ---- The issue ----

/** A whole issue, for sending it straight to GitHub (githubSend.ts). */
export type { IssueDraft };

/** A code block around text, with a fence longer than any run of backticks in it. */
function fenced(text: string): string {
  const longest = Math.max(2, ...[...text.matchAll(/\x60+/g)].map((m) => m[0].length));
  const fence = "\x60".repeat(longest + 1);
  return fence + "text\n" + text + "\n" + fence;
}

const NO_ANSWER = "_No response_";

/** One answer as GitHub writes it in an issue made from the form: "### Label", then the answer. */
function section(q: FormQuestion, value: string): string {
  const answer = !value.trim() || q.kind === "boxes" ? NO_ANSWER : q.kind === "text" ? fenced(value) : value;
  return "### " + q.label + "\n\n" + answer;
}

/** The issue a prepared form makes: every question of the form on GitHub, in its order and with its heading (so
 * tools/triage.py reads it as one made in the browser; the boxes the app does not tick stay unanswered), and the block
 * at the very end, outside the code block. wrong: what the tester says is wrong or missing (a test report). */
export function issueDraft(form: Form, wrong = ""): IssueDraft {
  const request = form.base.includes(DEVICE_REQUEST);
  const values = new Map(form.fields);
  if (!request) values.set("details", wrong);
  const body = (request ? REQUEST_QUESTIONS : TEST_QUESTIONS).map((q) => section(q, values.get(q.id) ?? ""));
  return {
    form: request ? "request" : "test",
    title: values.get("title") ?? "",
    body: [...body, ...(form.block ? [form.block] : [])].join("\n\n"),
  };
}
