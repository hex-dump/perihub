import { describe, expect, it, vi } from "vitest";
import { MAX_ISSUE_BODY, fitsIssue, githubErrorText, sendToGithub, type GithubIo, type IssueDraft, type SendState } from "./githubSend";

const draft: IssueDraft = { form: "test", title: "Test report: ASUS ROG Keris", body: "### Device type\n\nMouse" };
const createdIssue = { number: 12, url: "https://github.com/hex-dump/perihub/issues/12", commented: false };
const commentedIssue = { number: 42, url: "https://github.com/hex-dump/perihub/issues/42#issuecomment-9", commented: true };

function io(signedIn: boolean, configured = true) {
  return {
    githubStatus: vi.fn().mockResolvedValue({ configured, signed_in: signedIn, remembered: signedIn }),
    githubSignInStart: vi.fn().mockResolvedValue({ user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device", expires_in: 900 }),
    githubSignInWait: vi.fn().mockResolvedValue(undefined),
    githubSubmitReport: vi.fn().mockResolvedValue(createdIssue),
    githubOpen: vi.fn().mockResolvedValue(undefined),
  } satisfies GithubIo;
}

describe("sending to GitHub", () => {
  it("submits at once when signed in and returns a created issue", async () => {
    const app = io(true);
    const states: SendState[] = [];
    expect(await sendToGithub(draft, app, (s) => states.push(s))).toEqual(createdIssue);
    expect(app.githubSubmitReport).toHaveBeenCalledWith(draft.title, draft.body);
    expect(app.githubSignInStart).not.toHaveBeenCalled();
    expect(states.map((s) => s.kind)).toEqual(["checking", "sending", "sent"]);
    expect(states.at(-1)).toEqual({ kind: "sent", issue: createdIssue });
  });

  it("returns a commented result when the backend routes to an existing issue", async () => {
    const app = io(true);
    app.githubSubmitReport.mockResolvedValueOnce(commentedIssue);
    const states: SendState[] = [];
    expect(await sendToGithub(draft, app, (s) => states.push(s))).toEqual(commentedIssue);
    expect(app.githubSubmitReport).toHaveBeenCalledWith(draft.title, draft.body);
    expect(states.at(-1)).toEqual({ kind: "sent", issue: commentedIssue });
  });

  it("shows the code and opens GitHub's page, then submits once the user typed it", async () => {
    const app = io(false);
    const states: SendState[] = [];
    await sendToGithub(draft, app, (s) => states.push(s));
    expect(states[1]).toEqual({ kind: "code", code: "WDJB-MJHT", again: false });
    expect(app.githubOpen).toHaveBeenCalledWith("device");
    expect(app.githubSignInWait).toHaveBeenCalled();
    expect(app.githubSubmitReport).toHaveBeenCalledTimes(1);
    expect(app.githubSubmitReport).toHaveBeenCalledWith(draft.title, draft.body);
  });

  it("signs in again once when GitHub no longer takes the sign-in (revoked token)", async () => {
    const app = io(true);
    app.githubSubmitReport
      .mockRejectedValueOnce({ code: "signed_out", detail: "Bad credentials (401)" })
      .mockResolvedValueOnce(commentedIssue);
    const states: SendState[] = [];
    expect(await sendToGithub(draft, app, (s) => states.push(s))).toEqual(commentedIssue);
    expect(states).toContainEqual({ kind: "code", code: "WDJB-MJHT", again: true });
    expect(app.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(states.at(-1)).toEqual({ kind: "sent", issue: commentedIssue });
  });

  it("does not loop when the new sign-in is refused too", async () => {
    const app = io(true);
    app.githubSubmitReport.mockRejectedValue({ code: "signed_out", detail: "" });
    await expect(sendToGithub(draft, app, () => {})).rejects.toEqual({ code: "signed_out", detail: "" });
    expect(app.githubSubmitReport).toHaveBeenCalledTimes(2);
  });

  it("stops when the user refuses on GitHub", async () => {
    const app = io(false);
    app.githubSignInWait.mockRejectedValue({ code: "denied", detail: "access_denied" });
    await expect(sendToGithub(draft, app, () => {})).rejects.toMatchObject({ code: "denied" });
    expect(app.githubSubmitReport).not.toHaveBeenCalled();
  });

  it("rejects reports that are too long, empty, or from an unconfigured build", async () => {
    const app = io(true);
    const long = { ...draft, body: "x".repeat(MAX_ISSUE_BODY + 1) };
    expect(fitsIssue(long)).toBe(false);
    expect(fitsIssue({ ...draft, body: "é".repeat(MAX_ISSUE_BODY) })).toBe(true);
    await expect(sendToGithub(long, app, () => {})).rejects.toMatchObject({ code: "too_long" });
    await expect(sendToGithub({ ...draft, title: "   " }, app, () => {})).rejects.toMatchObject({ code: "rejected" });
    await expect(sendToGithub({ ...draft, body: "   " }, app, () => {})).rejects.toMatchObject({ code: "rejected" });
    await expect(sendToGithub(draft, io(true, false), () => {})).rejects.toMatchObject({ code: "not_configured" });
    expect(app.githubStatus).not.toHaveBeenCalled();
  });

  it("surfaces backend errors without retrying non-auth failures", async () => {
    const app = io(true);
    app.githubSubmitReport.mockRejectedValueOnce({ code: "forbidden", detail: "rate limit (403)" });
    await expect(sendToGithub(draft, app, () => {})).rejects.toEqual({ code: "forbidden", detail: "rate limit (403)" });
    expect(app.githubSubmitReport).toHaveBeenCalledTimes(1);
    expect(app.githubSignInStart).not.toHaveBeenCalled();
  });

  it("words the errors, with what GitHub said", () => {
    expect(githubErrorText({ code: "issues_off", detail: "Issues are disabled (410)" })).toContain("Issues are turned off");
    expect(githubErrorText({ code: "issues_off", detail: "Issues are disabled (410)" })).toContain("(Issues are disabled (410))");
    expect(githubErrorText({ code: "network", detail: "" })).toContain("could not reach GitHub");
    expect(githubErrorText({ code: "something new", detail: "x" })).toContain("GitHub answered with an error");
    expect(githubErrorText({ code: "not_found", detail: "Not Found (404)" })).toContain("could not be found");
    expect(githubErrorText({ code: "not_configured", detail: "" })).toContain("not set up");
    expect(githubErrorText({ code: "too_long", detail: "" })).toContain("65,536");
    expect(githubErrorText("plain")).toBe("plain");
  });
});
