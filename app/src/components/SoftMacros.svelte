<script lang="ts">
  import { t } from "../lib/i18n/index.svelte";
  // Macros run by PeriHub: the list, the Stop button and, on Linux, the permission to simulate input.
  import { api, errorText, type SoftMacrosInfo } from "../lib/api";
  import { keyLabel } from "../lib/keys";
  import { softSummary } from "../lib/macros";
  import ConfirmButton from "./ConfirmButton.svelte";
  import Status from "./Status.svelte";
  import More from "./More.svelte";
  import KeyAccessPermission from "./KeyAccessPermission.svelte";

  interface Props {
    info: SoftMacrosInfo;
    onchange: () => void;
  }

  let { info, onchange }: Props = $props();
  let understood = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function run(task: () => Promise<unknown>) {
    busy = true;
    error = null;
    try {
      await task();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
      onchange();
    }
  }

  async function changeAccess(grant: boolean) {
    await run(async () => {
      await (grant ? api.grantSoftAccess() : api.revokeSoftAccess());
      understood = false;
      // udev applies the new permission a moment later.
      await new Promise((r) => setTimeout(r, 1500));
    });
  }
</script>

<div class="soft col">
  <h2>{t("mouse.action.software")}</h2>
  <More>{t("mouse.soft.intro")}</More>

  {#if error}<div class="notice error" role="alert">{error}</div>{/if}

  {#if !info.status.available}
    <div class="notice error" role="alert">{t("mouse.soft.unavailable")}</div>
    {#if info.rule_supported}
      <div class="warning col">
        <b>{t("mouse.soft.before")}</b>
        <ul>
          <li>{t("mouse.soft.rule")}</li>
          <li>
            <b>{t("mouse.soft.everyTitle")}</b>{t("mouse.soft.everyBody")}
          </li>
          <li>{t("mouse.soft.without")}</li>
          <li>{t("mouse.soft.remove")}</li>
        </ul>
        <label class="row small"><input type="checkbox" bind:checked={understood} /> {t("mouse.soft.understand")}</label>
        <div class="row">
          <button class="danger" disabled={!understood || busy} onclick={() => changeAccess(true)}>
            {t("mouse.soft.allow")}
          </button>
        </div>
      </div>
    {/if}
  {:else if info.rule_supported && !info.rule_installed}
    <p class="muted small">
      {t("mouse.soft.already")}
    </p>
  {/if}
  {#if info.rule_installed}
    <div class="row small">
      <span class="muted">{t("mouse.soft.installed")}</span>
      <button class="ghost" disabled={busy} onclick={() => changeAccess(false)}>{t("mouse.soft.removePermission")}</button>
    </div>
  {/if}

  {#if info.status.keyboard_error}
    <div class="notice error" role="alert">
      {t("mouse.soft.keyboardError", { error: info.status.keyboard_error })}
    </div>
    <KeyAccessPermission
      title={t("mouse.soft.keyboardPermission")}
      ongranted={onchange}
    />
  {:else if info.status.keyboard_read}
    <p class="muted small">
      {t("mouse.soft.keyboardRead")}
    </p>
  {/if}

  {#if info.macros.length}
    <div class="list">
      {#each info.macros as m (m.key)}
        <div class="row item">
          <span class="chip">{keyLabel(m.key)}</span>
          <div class="col grow tight">
            <strong>{m.name}</strong>
            <span class="small muted">{softSummary(m)}</span>
          </div>
          {#if info.status.running.includes(m.key)}<Status kind="ok" label={t("mouse.soft.running")} chip />{/if}
          <ConfirmButton class="ghost" disabled={busy} onconfirm={() => run(() => api.deleteSoftMacro(m.key))} confirmLabel={t("mouse.soft.deleteConfirm")}>
            {t("mouse.soft.delete")}
          </ConfirmButton>
        </div>
      {/each}
    </div>
    <div class="row">
      <button disabled={!info.status.running.length} onclick={() => run(api.stopSoftMacros)}>{t("mouse.soft.stop")}</button>
      <span class="muted small">{t("mouse.soft.deletedNote")}</span>
    </div>
  {:else}
    <p class="muted small">{t("mouse.soft.none")}</p>
  {/if}
</div>

<style>
  .soft { padding-top: 16px; border-top: 1px solid var(--line); }

  .tight {
    gap: 2px;
  }

  .warning {
    gap: 8px;
    padding: 12px 14px;
    border: 1px solid rgb(var(--bad-rgb) / 0.3);
    border-left: 3px solid var(--bad);
    border-radius: var(--radius-sm);
    background: var(--bad-soft);
  }

  .warning ul {
    margin: 0;
    padding-left: 18px;
    line-height: 1.6;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .item {
    gap: 12px;
  }</style>
