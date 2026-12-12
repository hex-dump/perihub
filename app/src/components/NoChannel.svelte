<script lang="ts">
  // Said instead of the request buttons for a device that shows only standard interfaces (see requestFilter.ts): it works
  // as a plain mouse or keyboard, and there is nothing to configure. The way to go on anyway is small on purpose: a user
  // who knows its software changes settings says which program, and the request opens with that.
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    /** The user said its software changes settings, and which program. */
    onsure: (software: string) => void;
  }

  let { onsure }: Props = $props();
  let asking = $state(false);
  let software = $state("");
  const named = $derived(software.trim());

  function allow(event: Event) {
    event.preventDefault();
    if (named) onsure(named);
  }
</script>

<div class="col notice-text">
  <span class="muted small">{t("settings.report.noChannel")}</span>
  {#if !asking}
    <button type="button" class="sure" onclick={() => (asking = true)}>{t("settings.report.sure")}</button>
  {:else}
    <form class="row ask" onsubmit={allow}>
      <label class="col grow">
        <span class="small">{t("settings.report.software")}</span>
        <input type="text" bind:value={software} placeholder={t("settings.report.softwarePlaceholder")} maxlength="80" />
      </label>
      <button type="submit" class="tiny" disabled={!named}>{t("settings.report.allow")}</button>
    </form>
  {/if}
</div>

<style>
  .notice-text {
    gap: 4px;
  }

  .sure {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 13px;
    color: var(--accent-2);
    text-decoration: underline;
    cursor: pointer;
  }

  .ask {
    align-items: flex-end;
    gap: 10px;
  }

  .ask label {
    gap: 4px;
  }
</style>
