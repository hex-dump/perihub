// Sending a test report or a device request to GitHub as the user, from the app: the backend (github.rs) signs in
// with the device flow and opens the issue. This file only takes an issue as it is to be sent ({form, title, body}),
// signs in when needed and words what went wrong. What the issue says is made elsewhere (issueDraft in reportWizard.ts).
import { rawErrorText } from "./api";
import type { api as Api, GithubError, GithubIssue } from "./api";
import { t, type MessageKey } from "./i18n/index.svelte";
import { splitMachineReport } from "./machineReport";

/** An issue as it is sent: which form it stands for, its title and its whole body. */
export interface IssueDraft {
  form: "test" | "request";
  title: string;
  body: string;
}

/** GitHub's limit for the body of an issue, in characters (as the backend counts them). */
export const MAX_ISSUE_BODY = 65536;

export const issueLength = (body: string): number => [...body].length;

/** The draft can be sent as one issue: otherwise the form (and a file) is the way. */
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
  "githubStatus" | "githubSignInStart" | "githubSignInWait" | "githubCreateIssue" | "githubCreateComment" | "githubOpen"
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
 * Sends the draft as a new issue, or as a comment on `commentOn` when provided: signs in first when there is no
 * sign-in, and once more when GitHub no longer takes the one there was (revoked, or run out). Rejects with a
 * GithubError ({code, detail}); "cancelled" when the sign-in was cancelled.
 */
export async function sendToGithub(
  draft: IssueDraft,
  io: GithubIo,
  onState: (s: SendState) => void,
  commentOn?: number,
): Promise<GithubIssue> {
  if (commentOn !== undefined) {
    if (!Number.isSafeInteger(commentOn) || commentOn <= 0 || draft.body.trim() === "") {
      throw { code: "rejected", detail: "" } satisfies GithubError;
    }
    if (issueLength(draft.body) > MAX_ISSUE_BODY) {
      throw { code: "too_long", detail: "" } satisfies GithubError;
    }
  } else if (!fitsIssue(draft)) {
    throw { code: "too_long", detail: "" } satisfies GithubError;
  }
  onState({ kind: "checking" });
  const status = await io.githubStatus();
  if (!status.configured) throw { code: "not_configured", detail: "" } satisfies GithubError;
  if (!status.signed_in) await signIn(io, onState, false);
  for (let attempt = 0; ; attempt++) {
    onState({ kind: "sending" });
    try {
      const issue =
        commentOn !== undefined
          ? await io.githubCreateComment(commentOn, draft.body)
          : await io.githubCreateIssue(draft.title, draft.body);
      onState({ kind: "sent", issue });
      return issue;
    } catch (e) {
      if (errorCode(e) !== "signed_out" || attempt > 0) throw e;
      await signIn(io, onState, true);
    }
  }
}
