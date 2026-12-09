import { api } from "./api";

/**
 * Copies text to the clipboard. PeriHub's own command comes first: on Linux WebKitGTK refuses the
 * browser's clipboard in some setups (issue #40: "The request is not allowed by the user agent or
 * the platform in the current context"). Where the command is not there (Windows, macOS) or fails,
 * the browser's clipboard is tried, and its error is the one thrown when both fail.
 */
export async function copyText(text: string): Promise<void> {
  try {
    await api.copyText(text);
    return;
  } catch {
    // The browser's way, below.
  }
  await navigator.clipboard.writeText(text);
}
