import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  githubStatus: vi.fn(),
  githubSignInStart: vi.fn(),
  githubSignInWait: vi.fn(),
  githubSignInCancel: vi.fn(),
  githubCreateIssue: vi.fn(),
  githubOpen: vi.fn(),
  githubOpenIssue: vi.fn(),
  copyText: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import GithubSend from "./GithubSend.svelte";

const draft = { form: "test" as const, title: "Test report: ASUS ROG Keris", body: "### Test report\n\n```text\nPeriHub 0.12.0\n```" };
const fallback = createRawSnippet((primary: () => boolean) => ({
  render: () => `<button type="button">${primary() ? "Open the form" : "Open the form instead"}</button>`,
}));
const settle = () => new Promise((r) => setTimeout(r, 0));
const click = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));

/** A promise the test resolves or rejects when it wants. */
function later<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((a, b) => ((resolve = a), (reject = b)));
  return { promise, resolve, reject };
}

beforeEach(() => {
  vi.clearAllMocks();
  api.githubStatus.mockResolvedValue({ configured: true, signed_in: false, remembered: false });
  api.githubSignInStart.mockResolvedValue({ user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device", expires_in: 900 });
  api.githubSignInCancel.mockResolvedValue(undefined);
  api.githubOpen.mockResolvedValue(undefined);
  api.githubOpenIssue.mockResolvedValue(undefined);
  api.copyText.mockResolvedValue(undefined);
  api.githubCreateIssue.mockResolvedValue({ number: 312, url: "https://github.com/hex-dump/perihub/issues/312" });
});
afterEach(cleanup);

describe("Send to GitHub", () => {
  it("shows exactly what is sent, then the code to type, then the issue made", async () => {
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft, fallback, previewOpen: true } });
    await settle();
    expect(document.body.textContent).toContain("Test report: ASUS ROG Keris");
    expect(document.querySelector("pre")?.textContent).toBe(draft.body);
    expect(screen.getByRole("button", { name: "Open the form instead" })).toBeTruthy();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByLabelText("Code to type on GitHub").textContent).toBe("WDJB-MJHT");
    expect(api.githubOpen).toHaveBeenCalledWith("device");
    await click("Copy code");
    expect(api.copyText).toHaveBeenCalledWith("WDJB-MJHT");
    expect(api.githubCreateIssue).not.toHaveBeenCalled();
    wait.resolve();
    await settle();
    await settle();
    expect(api.githubCreateIssue).toHaveBeenCalledWith(draft.title, draft.body);
    expect(document.body.textContent).toContain("Sent: issue #312 is on GitHub");
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    await click("Open issue #312");
    expect(api.githubOpenIssue).toHaveBeenCalledWith(312);
  });

  it("asks for a new code when GitHub no longer takes the sign-in (revoked token)", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubCreateIssue.mockRejectedValueOnce({ code: "signed_out", detail: "Bad credentials (401)" });
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await settle();
    expect(document.body.textContent).toContain("no longer accepts PeriHub's sign-in");
    expect(screen.getByLabelText("Code to type on GitHub").textContent).toBe("WDJB-MJHT");
    wait.resolve();
    await settle();
    await settle();
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(2);
    expect(document.body.textContent).toContain("issue #312");
  });

  it("says what went wrong, and the form is still there", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubCreateIssue.mockRejectedValue({ code: "issues_off", detail: "Issues are disabled for this repo (410)" });
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("Issues are turned off");
    expect(screen.getByRole("alert").textContent).toContain("(410)");
    expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open the form instead" })).toBeTruthy();
  });

  it("cancels the sign-in, without an error", async () => {
    api.githubSignInWait.mockReturnValue(new Promise(() => {}));
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await click("Cancel");
    expect(api.githubSignInCancel).toHaveBeenCalled();
    expect(screen.queryByLabelText("Code to type on GitHub")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("ends a waiting sign-in when the page closes", async () => {
    api.githubSignInWait.mockReturnValue(new Promise(() => {}));
    const view = render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    view.unmount();
    expect(api.githubSignInCancel).toHaveBeenCalled();
  });

  it("offers only the form in a build without the GitHub App", async () => {
    api.githubStatus.mockResolvedValue({ configured: false, signed_in: false, remembered: false });
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    expect(screen.getByRole("button", { name: "Open the form" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });

  it("offers only the form for a report too long for one issue", async () => {
    render(GithubSend, { props: { draft: { ...draft, body: "x".repeat(65537) }, fallback } });
    await settle();
    expect(document.body.textContent).toContain("longer than GitHub takes in one issue");
    expect(screen.getByRole("button", { name: "Open the form" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });
});
