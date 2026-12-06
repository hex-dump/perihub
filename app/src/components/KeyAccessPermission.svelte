<script lang="ts">
  // Linux: permission to read what is typed on the Apex, needed by reactive lighting and by keys that
  // start software macros. It opens the keyboard to every program of the user, so it comes with a
  // full warning and can be removed. Shows nothing on Windows.
  import { onMount } from "svelte";
  import { api, errorText, type KeyAccess } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    /** Why the permission is needed, shown when it is missing. */
    title: string;
    /** Called after the permission was granted and applied. */
    ongranted?: () => void;
  }

  let { title, ongranted }: Props = $props();
  let keyAccess = $state<KeyAccess | null>(null);
  let understood = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  /** The rule was just removed: the access granted to the keyboard ends when it is plugged in again. */
  let revoked = $state(false);

  async function check() {
    try {
      keyAccess = await api.keyAccess();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function change(grant: boolean) {
    busy = true;
    error = null;
    try {
      await (grant ? api.grantKeyAccess() : api.revokeKeyAccess());
      understood = false;
      revoked = !grant;
      // udev applies the new permissions a moment later.
      await new Promise((r) => setTimeout(r, 1500));
      await check();
      if (grant) ongranted?.();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (!navigator.userAgent.includes("Windows")) check();
  });
</script>

{#if keyAccess?.supported && keyAccess.readable === false}
  <div class="notice warn col">
    <strong>{title}</strong>
    <span>{t("settings.keyAccess.before")}</span>
    <ul>
      <li>
        {t("settings.keyAccess.p1.a")}<b>{t("settings.perm.everyProgram")}</b>{t("settings.keyAccess.p1.b")}<b>{t("settings.keyAccess.p1.c")}</b>{t("settings.keyAccess.p1.d")}
      </li>
      <li>
        {t("settings.perm.includes.a")}<b>{t("settings.perm.includes.b")}</b>{t("settings.perm.includes.c")}
      </li>
      <li>
        {t("settings.keyAccess.wayland")}
      </li>
      <li>
        {t("settings.keyAccess.itself")}
      </li>
    </ul>
    <span>{t("settings.perm.trust")}</span>
    <label class="row">
      <input type="checkbox" bind:checked={understood} />
      {t("settings.keyAccess.understand")}
    </label>
    <div class="row">
      <button class="danger" disabled={!understood || busy} onclick={() => change(true)}>
        {busy ? t("settings.perm.waitPassword") : t("settings.keyAccess.allow")}
      </button>
    </div>
  </div>
{:else if keyAccess?.supported && keyAccess.readable && keyAccess.rule_installed}
  <div class="row small muted">
    <span class="grow">
      {t("settings.keyAccess.allowed")}
    </span>
    <button class="danger" disabled={busy} onclick={() => change(false)}>{t("settings.perm.remove")}</button>
  </div>
{:else if keyAccess?.supported && keyAccess.readable && revoked}
  <div class="notice info">
    {t("settings.keyAccess.removed")}
  </div>
{:else if keyAccess?.supported && keyAccess.readable}
  <p class="muted small">
    {t("settings.keyAccess.otherRule")}
  </p>
{/if}
{#if error}
  <div class="notice error col">
    <span>{error}</span>
    {#if keyAccess}
      <span class="small">{t("settings.perm.terminal")}</span>
      <code>{keyAccess.rule_installed ? keyAccess.manual_remove : keyAccess.manual_install}</code>
    {/if}
  </div>
{/if}

<style>
  .notice.warn {
    gap: 8px;
  }

  .notice ul {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  code {
    user-select: all;
    word-break: break-all;
  }
</style>
