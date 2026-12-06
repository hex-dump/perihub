<script lang="ts">
  // Linux: permission to open a Unifying receiver. In DJ mode the typing of the keyboards paired with
  // it comes through the same interface as HID++, so the permission opens that typing to every program
  // of the user: it comes with a full warning and can be removed. Shows nothing on Windows.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { api, errorText, type ReceiverReport, type UnifyingAccess } from "../lib/api";

  interface Props {
    receiver: ReceiverReport;
  }

  let { receiver }: Props = $props();
  let access = $state<UnifyingAccess | null>(null);
  let understood = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  /** Just granted: PeriHub opens the receiver at its next look, a few seconds later. */
  let granted = $state(false);
  /** Just removed: the access already given to the receiver ends when it is plugged in again. */
  let revoked = $state(false);

  async function check() {
    try {
      access = await api.unifyingAccess();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function change(grant: boolean) {
    busy = true;
    error = null;
    try {
      await (grant ? api.grantUnifyingAccess() : api.revokeUnifyingAccess());
      understood = false;
      granted = grant;
      revoked = !grant;
      await check();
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

{#if access?.supported && receiver.denied && granted}
  <div class="notice info">
    {t("settings.unifying.given", { name: receiver.name })}
  </div>
{:else if access?.supported && receiver.denied}
  <div class="notice warn col">
    <strong>{t("settings.unifying.cannot", { name: receiver.name })}</strong>
    <span>
      {t("settings.unifying.why")}
    </span>
    <ul>
      <li>
        {t("settings.keyAccess.p1.a")}<b>{t("settings.perm.everyProgram")}</b>{t("settings.keyAccess.p1.b")}<b>{t("settings.unifying.p1.c")}</b>{t("settings.unifying.p1.d")}
      </li>
      <li>
        {t("settings.perm.includes.a")}<b>{t("settings.perm.includes.b")}</b>{t("settings.perm.includes.c")}
      </li>
      <li>
        {t("settings.unifying.itself")}
      </li>
      <li>{t("settings.unifying.solaar")}</li>
    </ul>
    <span>{t("settings.perm.trust")}</span>
    <label class="row">
      <input type="checkbox" bind:checked={understood} />
      {t("settings.unifying.understand")}
    </label>
    <div class="row">
      <button class="danger" disabled={!understood || busy} onclick={() => change(true)}>
        {busy ? t("settings.perm.waitPassword") : t("settings.unifying.allow")}
      </button>
    </div>
  </div>
{:else if access?.supported && revoked}
  <div class="notice info">
    {t("settings.unifying.removed", { name: receiver.name })}
  </div>
{:else if access?.supported && access.rule_installed}
  <div class="row small muted">
    <span class="grow">
      {t("settings.unifying.allowed", { name: receiver.name })}
    </span>
    <button class="danger" disabled={busy} onclick={() => change(false)}>{t("settings.perm.remove")}</button>
  </div>
{/if}
{#if error}
  <div class="notice error col">
    <span>{error}</span>
    {#if access}
      <span class="small">{t("settings.perm.terminal")}</span>
      <code>{access.rule_installed ? access.manual_remove : access.manual_install}</code>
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
