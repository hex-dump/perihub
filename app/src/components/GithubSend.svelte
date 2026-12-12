<script lang="ts">
  // "Send to GitHub": the issue goes to PeriHub's repository in the user's name, after a sign-in with a code typed on
  // github.com (the first time, or when GitHub no longer takes the old one). The page's own way, the form in the
  // browser, stays next to it, and is all there is when this build cannot send (no GitHub App) or the report is too
  // long for one issue.
  import { onDestroy, onMount, type Snippet } from "svelte";
  import { api, type GithubIssue } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { copyText } from "../lib/clipboard";
  import { errorCode, fitsIssue, githubErrorText, sendToGithub, type IssueDraft, type SendState } from "../lib/githubSend";

  interface Props {
    /** The issue exactly as it is sent; null while it is not ready. */
    draft: IssueDraft | null;
    /** The page's way through the form. `primary`: it is the only way here, so it is the main button. */
    fallback: Snippet<[primary: boolean]>;
    /** The text of the issue shown open from the start (a page with no other preview of it). */
    previewOpen?: boolean;
    /** Whether sending from the app is possible here, for the page's own notices. */
    available?: boolean;
    onsent?: (issue: GithubIssue) => void;
  }

  const COPIED_MS = 3000;

  let { draft, fallback, previewOpen = false, available = $bindable(false), onsent }: Props = $props();
  let configured = $state<boolean | null>(null);
  let sendState = $state<SendState | null>(null);
  let error = $state<string | null>(null);
  let copied = $state(false);
  let alive = true;

  const fits = $derived(draft ? fitsIssue(draft) : false);
  const busy = $derived(sendState !== null && sendState.kind !== "sent");
  const sent = $derived(sendState?.kind === "sent" ? sendState.issue : null);
  $effect(() => {
    available = configured === true && fits;
  });

  onMount(() => {
    Promise.resolve()
      .then(() => api.githubStatus())
      .then(
        (s) => (configured = s.configured),
        () => (configured = false),
      );
  });

  // Leaving the page ends a sign-in that waits for the code.
  onDestroy(() => {
    alive = false;
    if (sendState?.kind === "code") api.githubSignInCancel().catch(() => {});
  });

  async function send() {
    if (!draft) return;
    error = null;
    try {
      const issue = await sendToGithub($state.snapshot(draft), api, (s) => alive && (sendState = s));
      onsent?.(issue);
    } catch (e) {
      if (!alive) return;
      sendState = null;
      // Cancelled here: nothing to say.
      if (errorCode(e) !== "cancelled") error = githubErrorText(e);
    }
  }

  function cancel() {
    api.githubSignInCancel().catch(() => {});
    sendState = null;
  }

  async function copyCode(code: string) {
    try {
      await copyText(code);
      copied = true;
      setTimeout(() => (copied = false), COPIED_MS);
    } catch {
      // The code is on screen, large enough to type.
    }
  }

  const openDevicePage = () => api.githubOpen("device").catch((e) => (error = githubErrorText(e)));
  const openIssue = (issue: GithubIssue) => api.githubOpenIssue(issue.number).catch((e) => (error = githubErrorText(e)));
</script>

{#if configured === null}
  <!-- Asked at once; nothing to show for that moment. -->
{:else if !configured || !draft}
  {@render fallback(true)}
{:else}
  <div class="col send">
    <div class="notice info">{t("settings.github.intro")}</div>
    <details class="issue" open={previewOpen}>
      <summary class="small">{t("settings.github.preview")}</summary>
      <div class="col">
        <span class="small muted">{t("settings.github.previewTitle")}</span>
        <b class="title">{draft.title}</b>
        <pre class="body">{draft.body}</pre>
      </div>
    </details>
    {#if !fits}
      <div class="notice warn">{t("settings.github.error.tooLong")}</div>
      {@render fallback(true)}
    {:else}
      {#if sendState?.kind === "code"}
        <div class="card col code-card" role="status">
          <span>{sendState.again ? t("settings.github.code.again") : t("settings.github.code.lead")}</span>
          <code class="code" aria-label={t("settings.github.code.label")}>{sendState.code}</code>
          <div class="row wrap">
            <button type="button" onclick={() => sendState?.kind === "code" && copyCode(sendState.code)}>
              {copied ? t("settings.testReport.copied") : t("settings.github.code.copy")}
            </button>
            <button type="button" onclick={openDevicePage}>{t("settings.github.code.open")}</button>
            <button type="button" onclick={cancel}>{t("settings.github.cancel")}</button>
          </div>
          <span class="small muted">{t("settings.github.code.waiting")}</span>
        </div>
      {/if}
      {#if error}<div class="notice error" role="alert">{error}</div>{/if}
      {#if sent}
        <div class="notice ok row wrap" role="status">
          <span class="grow">{t("settings.github.sent", { number: sent.number })}</span>
          <button type="button" class="tiny" onclick={() => openIssue(sent)}>{t("settings.github.openIssue", { number: sent.number })}</button>
        </div>
      {/if}
      <div class="row wrap actions">
        {#if !sent}
          <button type="button" class="primary" disabled={busy} onclick={send}>
            {sendState?.kind === "sending" || sendState?.kind === "checking" ? t("settings.github.sending") : t("settings.github.send")}
          </button>
        {/if}
        {@render fallback(false)}
      </div>
    {/if}
  </div>
{/if}

<style>
  .send {
    gap: 12px;
  }

  .issue summary {
    cursor: pointer;
  }

  .issue .col {
    gap: 4px;
    margin-top: 8px;
  }

  .title {
    overflow-wrap: anywhere;
  }

  .body {
    margin: 0;
    max-height: 320px;
    overflow: auto;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--field);
    font-size: 12.5px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .code-card {
    gap: 10px;
    align-items: flex-start;
  }

  .code {
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: 30px;
    font-weight: 700;
    letter-spacing: 0.12em;
    padding: 6px 14px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--field);
    user-select: all;
  }

  .actions {
    gap: 10px;
  }
</style>
