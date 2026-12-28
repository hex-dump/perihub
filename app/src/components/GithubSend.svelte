<script module lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import type { GithubIssue } from "../lib/api";
  import type { SendState } from "../lib/githubSend";

  // Closing a panel cannot cancel a POST already on the wire. Share its progress
  // and remember issues already sent in this session across reopened panels for
  // the same payload. Never persist report contents.
  const RESEND_DELAY = 2000;
  class Submission {
    state = $state<SendState | null>(null);
    error = $state<string | null>(null);
    uncertain = $state(false);
    cancelled = false;
    readonly key: string;

    constructor(key: string) {
      this.key = key;
    }

    release() {
      if (pending.get(this.key) === this) pending.delete(this.key);
    }
  }
  const pending = new SvelteMap<string, Submission>();
  const sentIssues = new SvelteMap<string, GithubIssue>();

  export function resetGithubSendForTest() {
    pending.clear();
    sentIssues.clear();
  }
</script>

<script lang="ts">
  // "Send to GitHub": the report goes to PeriHub's repository in the user's name through the single
  // authenticated route (github_submit_report), after signing in with a code typed on github.com
  // (the first time, or when GitHub no longer takes the old sign-in).
  import { onDestroy, onMount, tick } from "svelte";
  import { api } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { copyText } from "../lib/clipboard";
  import {
    EXACT_MODEL_MAX_LENGTH,
    errorCode,
    fitsIssue,
    githubErrorText,
    needsExactModel,
    sendToGithub,
    validateExactModel,
    withExactModel,
    withUserNote,
    type IssueDraft,
  } from "../lib/githubSend";

  interface Props {
    /** The issue exactly as it is sent; null while it is not ready. */
    draft: IssueDraft | null;
    /** Optional device key used to reset the optional note when switching devices. */
    deviceKey?: string;
    /** Whether sending from the app is possible here, for the page's own notices. */
    available?: boolean;
    onsent?: (issue: GithubIssue) => void;
  }

  const COPIED_MS = 3000;

  const uid = $props.id();
  let { draft, deviceKey, available = $bindable(false), onsent }: Props = $props();
  let configured = $state<boolean | null>(null);
  let noteOpen = $state(false);
  let userNote = $state("");
  let exactModelNeeded = $state(false);
  let exactModel = $state("");
  let loadedDeviceKey: string | undefined = undefined;
  $effect(() => {
    if (deviceKey !== loadedDeviceKey) {
      loadedDeviceKey = deviceKey;
      noteOpen = false;
      userNote = "";
      exactModelNeeded = false;
      exactModel = "";
    }
  });
  const validExactModel = $derived(exactModelNeeded ? validateExactModel(exactModel) : null);
  const draftWithModel = $derived(draft && validExactModel ? withExactModel(draft, validExactModel) : draft);
  const effectiveDraft = $derived(draftWithModel ? withUserNote(draftWithModel, userNote) : null);
  // Key by draft payload so reopening the panel with the exact same report still shows it as sent.
  const key = $derived(effectiveDraft ? JSON.stringify([effectiveDraft.title, effectiveDraft.body]) : "");
  let last = $state.raw<Submission | null>(null);
  const active = $derived(pending.get(key));
  const submission = $derived(active ?? (last?.key === key ? last : null));
  const sendState = $derived(submission?.state);
  // Keep the result visible here after the shared double-click guard expires.
  $effect(() => {
    if (active) last = active;
  });
  let own: Submission | undefined;
  let error = $state<string | null>(null);
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  let alive = true;
  let codeEl = $state<HTMLElement | null>(null);
  let sendBtnEl = $state<HTMLButtonElement | null>(null);
  let noteEl = $state<HTMLTextAreaElement | null>(null);
  let exactModelEl = $state<HTMLInputElement | null>(null);
  let lastFocusedCode: string | null = null;
  let wasCode = false;

  const fits = $derived(effectiveDraft ? fitsIssue(effectiveDraft) : false);
  const busy = $derived(active !== undefined);
  const sent = $derived(sendState?.kind === "sent" ? sendState.issue : (key ? (sentIssues.get(key) ?? null) : null));
  const signingIn = $derived(sendState?.kind === "code");
  $effect(() => {
    available = configured === true && fits;
  });

  $effect(() => {
    const code = sendState?.kind === "code" ? sendState.code : null;
    if (code && codeEl) {
      if (lastFocusedCode !== code) {
        lastFocusedCode = code;
        codeEl.focus({ preventScroll: true });
        codeEl.scrollIntoView?.({ block: "nearest" });
      }
    } else if (!code) {
      lastFocusedCode = null;
    }
  });

  $effect(() => {
    if (signingIn) {
      wasCode = true;
    } else if (wasCode) {
      wasCode = false;
      if (!sent && sendBtnEl && (!document.activeElement || document.activeElement === document.body)) {
        sendBtnEl.focus({ preventScroll: true });
      }
    }
  });

  onMount(() => {
    Promise.resolve()
      .then(() => api.githubStatus())
      .then(
        (s) => (configured = s.configured),
        () => (configured = false),
      );
  });

  onDestroy(() => {
    alive = false;
    if (copyTimer) clearTimeout(copyTimer);
    if (own?.state?.kind === "code" || own?.state?.kind === "checking") cancel(own);
  });

  async function openNote() {
    noteOpen = true;
    await tick();
    noteEl?.focus();
  }

  async function send() {
    if (
      !effectiveDraft ||
      !configured ||
      !fits ||
      (exactModelNeeded && !validExactModel) ||
      pending.has(key) ||
      sentIssues.has(key)
    ) {
      return;
    }
    const sendKey = key;
    const attempt = new Submission(sendKey);
    own = attempt;
    pending.set(sendKey, attempt);
    error = null;
    copied = false;
    if (copyTimer) clearTimeout(copyTimer);
    let issue: GithubIssue;
    try {
      issue = await sendToGithub(
        $state.snapshot(effectiveDraft),
        api,
        (state) => {
          // A cancelled sign-in can still resolve while the next attempt is starting.
          if (attempt.cancelled || (!alive && state.kind === "code")) throw { code: "cancelled" };
          attempt.state = state;
        },
      );
    } catch (e) {
      if (attempt.cancelled) return;
      const code = errorCode(e);
      const requireModel = needsExactModel(e);
      const uncertain = attempt.state?.kind === "sending" && (code === "network" || code === "github");
      attempt.state = null;
      attempt.uncertain = uncertain;
      if (code !== "cancelled") attempt.error = uncertain ? t("settings.github.uncertain") : githubErrorText(e);
      if (requireModel) exactModelNeeded = true;
      if (uncertain) setTimeout(() => attempt.release(), RESEND_DELAY);
      else attempt.release();
      if (requireModel && alive) {
        await tick();
        exactModelEl?.focus();
      }
      return;
    }
    sentIssues.set(sendKey, issue);
    attempt.release();
    if (alive) onsent?.(issue);
  }

  function cancel(attempt: Submission) {
    attempt.cancelled = true;
    if (attempt.state?.kind === "code") api.githubSignInCancel().catch(() => {});
    attempt.state = null;
    error = null;
    copied = false;
    if (copyTimer) clearTimeout(copyTimer);
    attempt.release();
  }

  async function copyCode(code: string) {
    try {
      await copyText(code);
      copied = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), COPIED_MS);
    } catch {
      // The code is on screen, large enough to type.
    }
  }

  const openDevicePage = () => api.githubOpen("device").catch((e) => (error = githubErrorText(e)));
  const openIssue = (issue: GithubIssue) => api.githubOpenIssue(issue.number).catch((e) => (error = githubErrorText(e)));
</script>

{#snippet exactPreview(item: IssueDraft)}
  <details class="issue">
    <summary class="small muted">{t("settings.github.preview")}</summary>
    <div class="col">
      <span class="small muted">{t("settings.github.previewTitle")}</span>
      <b class="title">{item.title}</b>
      <pre class="body">{item.body}</pre>
    </div>
  </details>
{/snippet}

{#if configured === null}
  <!-- Asked at once; nothing to show for that moment. -->
{:else if !configured}
  <div class="col send">
    <div class="notice error" role="alert">{t("settings.github.error.notConfigured")}</div>
  </div>
{:else if effectiveDraft}
  <div class="col send">
    {#if sendState?.kind === "code"}
      <p class="small muted intro">{t("settings.github.intro")}</p>
      <div class="col code-panel" role="region" aria-labelledby={`github-code-lead-${uid}`}>
        <p id={`github-code-lead-${uid}`} class="code-lead">
          {sendState.again ? t("settings.github.code.again") : t("settings.github.code.lead")}
        </p>
        <div class="row wrap code-row">
          <code
            bind:this={codeEl}
            class="code"
            tabindex="-1"
            aria-label={t("settings.github.code.label")}
          >{sendState.code}</code>
          <div class="row wrap code-actions">
            <button
              type="button"
              class="primary"
              onclick={() => sendState?.kind === "code" && copyCode(sendState.code)}
            >
              {copied ? t("settings.testReport.copied") : t("settings.github.code.copy")}
            </button>
            <button type="button" onclick={openDevicePage}>{t("settings.github.code.open")}</button>
            <button type="button" class="ghost" onclick={() => active && cancel(active)}>{t("settings.github.cancel")}</button>
          </div>
        </div>
        <p class="small muted code-waiting" role="status">{t("settings.github.code.waiting")}</p>
        {#if error}<div class="notice error" role="alert">{error}</div>{/if}
      </div>
      {@render exactPreview(effectiveDraft)}
    {:else if sent}
      <div class="notice ok" role="status">
        {sent.commented ? t("settings.github.sentComment", { number: sent.number }) : t("settings.github.sent", { number: sent.number })}
      </div>
      {#if error}<div class="notice error" role="alert">{error}</div>{/if}
      <div class="row wrap actions">
        <button type="button" class="primary" onclick={() => openIssue(sent)}>
          {t("settings.github.openIssue", { number: sent.number })}
        </button>
      </div>
      {@render exactPreview(effectiveDraft)}
    {:else}
      <div class="col small muted intro">
        <span>{t("settings.github.intro")}</span>
        <span>{t("settings.github.routing")}</span>
      </div>
      {@render exactPreview(effectiveDraft)}
      {#if !fits}
        <div class="notice error" role="alert">{t("settings.github.error.tooLong")}</div>
      {:else}
        {#if error || submission?.error}<div class="notice error" role="alert">{error ?? submission?.error}</div>{/if}
        <div class="row wrap actions">
          <button
            bind:this={sendBtnEl}
            type="button"
            class="primary send-btn"
            disabled={busy || (exactModelNeeded && !validExactModel)}
            onclick={send}
            onkeydown={(e) => { if (e.key === "Enter" && e.repeat) e.preventDefault(); }}
          >
            {busy
              ? t("settings.github.sending")
              : submission?.uncertain
                ? t("settings.github.resend")
                : t("settings.github.send")}
          </button>
          {#if !noteOpen}
            <button type="button" class="ghost tiny note-toggle" disabled={busy} onclick={openNote}>
              {t("settings.github.addNote")}
            </button>
          {/if}
        </div>
      {/if}
      {#if exactModelNeeded}
        <div class="col model-box">
          <label class="small muted" for={`github-exact-model-${uid}`}>{t("settings.report.exactModel")}</label>
          <input
            bind:this={exactModelEl}
            id={`github-exact-model-${uid}`}
            type="text"
            class="model-input"
            maxlength={EXACT_MODEL_MAX_LENGTH}
            disabled={busy}
            aria-invalid={exactModel.trim() !== "" && !validExactModel ? "true" : undefined}
            bind:value={exactModel}
            placeholder={t("settings.report.exactModelPlaceholder")}
          />
        </div>
      {/if}
      {#if noteOpen}
        <div class="col note-box">
          <div class="row note-head">
            <label class="small muted grow" for={`github-note-${uid}`}>{t("settings.github.noteLabel")}</label>
            {#if !userNote.trim()}
              <button type="button" class="link-btn" disabled={busy} onclick={() => { userNote = ""; noteOpen = false; }}>
                {t("settings.github.hideNote")}
              </button>
            {/if}
          </div>
          <textarea
            bind:this={noteEl}
            id={`github-note-${uid}`}
            class="note-input"
            rows="3"
            disabled={busy}
            bind:value={userNote}
            placeholder={t("settings.github.notePlaceholder")}
          ></textarea>
        </div>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .send {
    gap: var(--space-3);
  }

  .intro {
    gap: var(--space-1);
    line-height: 1.4;
  }

  .issue summary {
    cursor: pointer;
    width: fit-content;
    border-radius: var(--radius-sm);
  }

  .issue summary:hover {
    color: var(--text);
  }

  .issue summary:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .issue .col {
    gap: var(--space-1);
    margin-top: var(--space-2);
  }

  .title {
    overflow-wrap: anywhere;
  }

  .body {
    margin: 0;
    max-height: 320px;
    overflow: auto;
    padding: var(--space-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--field);
    font-size: 12.5px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .code-panel {
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--panel-2);
  }

  .code-lead {
    color: var(--text);
  }

  .code-row {
    gap: var(--space-2) var(--space-3);
    align-items: center;
  }

  .code {
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: 28px;
    font-weight: 700;
    letter-spacing: 0.12em;
    padding: 5px 12px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text);
    user-select: all;
  }

  .code:focus,
  .code:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .code-actions {
    gap: var(--space-2);
  }

  .code-waiting {
    line-height: 1.35;
  }

  .actions {
    gap: var(--space-2);
    align-items: center;
  }

  .send-btn {
    padding: 8px 18px;
  }

  .tiny {
    padding: 4px 10px;
    font-size: 13px;
  }

  .model-box {
    gap: var(--space-1);
  }

  .model-input {
    width: 100%;
  }

  .note-box {
    gap: var(--space-1);
  }

  .note-head {
    gap: var(--space-2);
  }

  .note-input {
    width: 100%;
    resize: vertical;
  }

  .link-btn {
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 13px;
    color: var(--accent-2);
    text-decoration: underline;
    cursor: pointer;
  }
</style>
