// Remembers the last GitHub issue opened or commented on through "Send to GitHub" for each device,
// so a follow-up report (for example a test report from a test build) can be posted as a comment on it.

export const GITHUB_ISSUES_KEY = "perihub.githubIssues";

export interface SavedIssue {
  number: number;
  url: string;
  /** When it was sent, in milliseconds since 1970. */
  at: number;
}

/** Parses a positive issue number typed by the user (accepts an optional leading "#"). */
export function parseIssueNumber(input: string): number | null {
  const cleaned = input.trim().replace(/^#/, "");
  if (!/^\d+$/.test(cleaned)) return null;
  const n = Number(cleaned);
  return Number.isSafeInteger(n) && n > 0 ? n : null;
}

function all(): Record<string, SavedIssue> {
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(GITHUB_ISSUES_KEY) ?? "{}");
    if (raw && typeof raw === "object" && !Array.isArray(raw)) return raw as Record<string, SavedIssue>;
  } catch {
    /* storage unavailable or corrupted */
  }
  return {};
}

/** The last saved GitHub issue for this device key, or null. */
export function lastIssue(key: string): SavedIssue | null {
  if (!key) return null;
  const entry = all()[key];
  if (
    entry &&
    typeof entry === "object" &&
    typeof entry.number === "number" &&
    Number.isSafeInteger(entry.number) &&
    entry.number > 0 &&
    typeof entry.url === "string"
  ) {
    return entry;
  }
  return null;
}

/** Saves the GitHub issue opened or commented on for this device key. */
export function rememberIssue(key: string, issue: { number: number; url: string }, at = Date.now()): void {
  if (!key || !Number.isSafeInteger(issue.number) || issue.number <= 0) return;
  try {
    localStorage.setItem(GITHUB_ISSUES_KEY, JSON.stringify({ ...all(), [key]: { number: issue.number, url: issue.url, at } }));
  } catch {
    /* storage unavailable */
  }
}
