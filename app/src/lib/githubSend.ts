// Sending a test report or a device request to GitHub as the user, from the app: the backend (github.rs) signs in
// with the device flow and submits the report (commenting on an existing matching issue or opening a new one).
// This file only takes an issue draft ({form, title, body}), signs in when needed and words what went wrong.
// What the issue says is made elsewhere (issueDraft in reportWizard.ts).
import { rawErrorText } from "./api";
import type { api as Api, GithubError, GithubIssue } from "./api";
import { t, type MessageKey } from "./i18n/index.svelte";
import { splitMachineReport } from "./machineReport";
import { redact } from "./redact";

/** An issue as it is sent: which form it stands for, its title and its whole body. */
export interface IssueDraft {
  form: "test" | "request";
  title: string;
  body: string;
}

/** GitHub's limit for the body of an issue, in characters (as the backend counts them). */
export const MAX_ISSUE_BODY = 65536;

/** Maximum length of a user-entered exact retail model name. */
export const EXACT_MODEL_MAX_LENGTH = 100;

const NEEDS_EXACT_MODEL_PREFIX = "cannot identify an exact device model";

const KNOWN_BRANDS = new Set(["logitech", "logi", "corsair", "razer", "steelseries", "asus", "mchose"]);

const GENERIC_TOKENS = new Set([
  "usb", "hid", "compliant", "2", "4g", "4ghz", "24g", "wireless", "wired",
  "bluetooth", "bt", "ble", "rf", "optical", "laser", "gaming", "mechanical",
  "standard", "generic", "composite", "input", "peripheral", "device", "mouse",
  "keyboard", "keypad", "numpad", "receiver", "dongle", "adapter", "controller",
  "headset", "other", "unnamed", "unknown", "vendor", "oem", "compx", "cx",
  "sinowealth", "sino", "wealth", "system", "devices", "ite", "inc", "yjx",
  "rongyuan", "artery", "evision", "instant", "mosart", "yichip", "corp", "ltd",
  "electronics", "technology", "rgb", "telink", "nordic", "semiconductor",
  "holtek", "sonix", "pixart", "emc", "realtek", "by", "tech",
]);

const PLACEHOLDER_NAMES = new Set([
  "unnamed device", "unknown", "unknown device", "no response", "n a", "none", "name not read",
]);

const isHex4 = (s: string) => /^[0-9a-f]{4}$/.test(s);
const hasHexLetter = (s: string) => /[a-f]/.test(s);

/** True when the backend rejected a submission specifically because no exact retail device model could be identified. */
export function needsExactModel(error: unknown): boolean {
  if (errorCode(error) !== "rejected") return false;
  const detail = (error as GithubError).detail;
  return typeof detail === "string" && detail.trimStart().toLowerCase().startsWith(NEEDS_EXACT_MODEL_PREFIX);
}

/** Sanitizes a user-entered retail device model: redacts private details and strips control chars, URLs, user tags, and markdown/HTML syntax. */
export function sanitizeExactModel(raw: string): string {
  let s = raw
    .replace(/[\x00-\x1f\x7f\u200b-\u200f\u2028\u2029\u202a-\u202e\u2066-\u2069\ufeff]/g, " ");
  s = redact(s).text;
  s = s
    .replace(/\[(?:email|id|address) hidden\]|\[user\]/g, " ")
    .replace(/<!--[\s\S]*?-->/g, " ")
    .replace(/<[^>]*>/g, " ")
    .replace(/!?\[[^\]]*\]\([^)]*\)/g, " ")
    .replace(/\b(?:[a-z][a-z0-9+.-]*:\/\/\S+|(?:mailto|javascript|data|vbscript):\S+|www\.\S+)/gi, " ")
    .replace(/(?<![A-Za-z0-9])@[A-Za-z0-9][A-Za-z0-9._/-]*/g, " ")
    .replace(/@/g, " ")
    .replace(/[#`*_~|\\<>[\]{}®™℠]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^[-+:.;,!?=]+/, "")
    .trim();
  return s;
}

/** Validates and sanitizes a user-entered exact retail model name. Returns null when empty, multiline, over 100 chars, or generic/receiver-only. */
export function validateExactModel(raw: string): string | null {
  if (/[\r\n\u2028\u2029]/.test(raw)) return null;
  if ([...raw.trim()].length > EXACT_MODEL_MAX_LENGTH) return null;
  const cleaned = sanitizeExactModel(raw);
  if (!cleaned || [...cleaned].length > EXACT_MODEL_MAX_LENGTH) return null;

  const tokens = cleaned
    .toLowerCase()
    .split(/[^\p{L}\p{N}+]+/u)
    .filter(Boolean);
  if (tokens.length === 0) return null;
  if (PLACEHOLDER_NAMES.has(tokens.join(" "))) return null;

  const last = tokens[tokens.length - 1];
  if (last === "receiver" || last === "dongle") return null;

  let start = 0;
  while (start < tokens.length && KNOWN_BRANDS.has(tokens[start])) start++;
  const nonBrand = tokens.slice(start);
  if (nonBrand.length === 0) return null;

  const isUsbPair = new Array<boolean>(nonBrand.length).fill(false);
  for (let i = 0; i < nonBrand.length - 1; i++) {
    const a = nonBrand[i];
    const b = nonBrand[i + 1];
    if (isHex4(a) && isHex4(b) && (hasHexLetter(a) || hasHexLetter(b))) {
      isUsbPair[i] = true;
      isUsbPair[i + 1] = true;
    }
  }

  const hasConcrete = nonBrand.some(
    (tok, i) => !isUsbPair[i] && !GENERIC_TOKENS.has(tok) && tok.replace(/\+/g, "").length >= 2,
  );
  return hasConcrete ? cleaned : null;
}

function replaceOrPrependDeviceModel(text: string, model: string): string {
  const lines = text.split("\n");
  let fence: { char: string; len: number } | null = null;
  let start = -1;
  let end = lines.length;
  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (fence) {
      const close = trimmed.match(/^(`{3,}|~{3,})$/);
      if (close && close[1][0] === fence.char && close[1].length >= fence.len) fence = null;
      continue;
    }
    const open = trimmed.match(/^(`{3,}|~{3,})/);
    if (open) {
      fence = { char: open[1][0], len: open[1].length };
      continue;
    }
    if (start === -1) {
      if (/^###[ \t]+device model[ \t]*$/i.test(trimmed)) start = i;
    } else if (/^###[ \t]+/.test(trimmed)) {
      end = i;
      break;
    }
  }
  const section = `### Device model\n\n${model}`;
  if (start === -1) {
    const rest = text.trimStart();
    return rest ? `${section}\n\n${rest}` : section;
  }
  const before = lines.slice(0, start).join("\n").trimEnd();
  const after = lines.slice(end).join("\n").trimStart();
  return [before, section, after].filter(Boolean).join("\n\n");
}

/** Returns the draft updated with a validated exact retail model: canonical title and first `### Device model` section replaced or prepended, preserving all diagnostic data and machine block. */
export function withExactModel(draft: IssueDraft, model: string): IssueDraft {
  const valid = validateExactModel(model);
  if (!valid) return draft;
  const title = draft.form === "request" ? `Device request: ${valid}` : `${valid} test report`;
  const { text, block } = splitMachineReport(draft.body);
  const updatedText = replaceOrPrependDeviceModel(text.trimEnd(), valid);
  const body = block ? `${updatedText}\n\n${block}` : updatedText;
  return { ...draft, title, body };
}

export const issueLength = (body: string): number => [...body].length;

/** The draft fits within GitHub's single-issue size limit and has a non-empty title. */
export const fitsIssue = (draft: IssueDraft): boolean => issueLength(draft.body) <= MAX_ISSUE_BODY && draft.title.trim() !== "";

/** Returns the draft with an optional user comment placed before any machine-readable report block. */
export function withUserNote(draft: IssueDraft, note: string): IssueDraft {
  const trimmed = note.trim();
  if (!trimmed) return draft;
  const { text, block } = splitMachineReport(draft.body);
  const parts = [text.trimEnd(), `### Comment\n\n${trimmed}`, ...(block ? [block] : [])].filter(Boolean);
  return { ...draft, body: parts.join("\n\n") };
}

/** What sending needs of the app. */
export type GithubIo = Pick<
  typeof Api,
  "githubStatus" | "githubSignInStart" | "githubSignInWait" | "githubSubmitReport" | "githubOpen"
>;

/** Where a send is. `again`: the code is asked because GitHub no longer took the sign-in PeriHub had. */
export type SendState =
  | { kind: "checking" }
  | { kind: "code"; code: string; again: boolean }
  | { kind: "sending" }
  | { kind: "sent"; issue: GithubIssue };

/** The code of a GitHub command's error, or null for anything else. */
export function errorCode(error: unknown): string | null {
  return typeof error === "object" && error !== null && typeof (error as GithubError).code === "string"
    ? (error as GithubError).code
    : null;
}

const ERRORS: Record<string, MessageKey> = {
  network: "settings.github.error.network",
  denied: "settings.github.error.denied",
  expired: "settings.github.error.expired",
  signed_out: "settings.github.error.signedOut",
  forbidden: "settings.github.error.forbidden",
  not_found: "settings.github.error.notFound",
  not_installed: "settings.github.error.notInstalled",
  issues_off: "settings.github.error.issuesOff",
  rejected: "settings.github.error.rejected",
  too_long: "settings.github.error.tooLong",
  not_configured: "settings.github.error.notConfigured",
  keyring: "settings.github.error.keyring",
  github: "settings.github.error.github",
};

/** An error of sending as a sentence, with what GitHub said in brackets. */
export function githubErrorText(error: unknown): string {
  const code = errorCode(error);
  if (code === null) return rawErrorText(error);
  const text = t(ERRORS[code] ?? "settings.github.error.github");
  const detail = (error as GithubError).detail;
  return detail ? `${text} (${detail})` : text;
}

async function signIn(io: GithubIo, onState: (s: SendState) => void, again: boolean): Promise<void> {
  const start = await io.githubSignInStart();
  onState({ kind: "code", code: start.user_code, again });
  // The page also has a button: a browser that did not open is not an error.
  io.githubOpen("device").catch(() => {});
  await io.githubSignInWait();
}

/**
 * Submits the draft to GitHub via the backend's automatic route (commenting on an existing issue or opening a new
 * one): signs in first when there is no sign-in, and once more when GitHub no longer takes the one there was
 * (revoked, or run out). Rejects with a GithubError ({code, detail}); "cancelled" when the sign-in was cancelled.
 */
export async function sendToGithub(
  draft: IssueDraft,
  io: GithubIo,
  onState: (s: SendState) => void,
): Promise<GithubIssue> {
  if (issueLength(draft.body) > MAX_ISSUE_BODY) {
    throw { code: "too_long", detail: "" } satisfies GithubError;
  }
  if (!fitsIssue(draft) || draft.body.trim() === "") {
    throw { code: "rejected", detail: "" } satisfies GithubError;
  }
  onState({ kind: "checking" });
  const status = await io.githubStatus();
  if (!status.configured) throw { code: "not_configured", detail: "" } satisfies GithubError;
  if (!status.signed_in) await signIn(io, onState, false);
  for (let attempt = 0; ; attempt++) {
    onState({ kind: "sending" });
    try {
      const issue = await io.githubSubmitReport(draft.title, draft.body);
      onState({ kind: "sent", issue });
      return issue;
    } catch (e) {
      if (errorCode(e) !== "signed_out" || attempt > 0) throw e;
      await signIn(io, onState, true);
    }
  }
}
