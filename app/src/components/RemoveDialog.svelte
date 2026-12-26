<script lang="ts">
  // Asked twice before the profile of an app is removed. The buttons change places the second time, so that a
  // double click never confirms. Escape and Enter both cancel.
  import { t } from "../lib/i18n/index.svelte";
  import { trapFocus } from "../lib/focusTrap";

  let { name, oncancel, onremove }: { name: string; oncancel: () => void; onremove: () => void } = $props();
  let again = $state(false);
</script>

{#snippet cancel()}<button data-autofocus onclick={oncancel}>{t("dialogs.cancel")}</button>{/snippet}

<div class="backdrop">
  {#key again}
    <div class="dialog" role="alertdialog" aria-modal="true" aria-labelledby="remove-title" aria-describedby="remove-text" use:trapFocus>
      <h2 id="remove-title">{again ? t("settings.appProfiles.removeSure") : t("settings.appProfiles.removeAsk", { name })}</h2>
      <p id="remove-text">{again ? t("settings.appProfiles.removeLost") : t("settings.appProfiles.removeText")}</p>
      <div class="choice">
        {#if again}
          <button class="danger" onclick={onremove}>{t("settings.appProfiles.removeYes")}</button>{@render cancel()}
        {:else}
          {@render cancel()}<button class="danger" onclick={() => (again = true)}>{t("settings.appProfiles.remove")}</button>
        {/if}
      </div>
    </div>
  {/key}
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 60; display: grid; place-items: center; padding: 24px; background: var(--scrim); }
  /* The same height both times: the buttons only trade places. */
  .dialog { display: flex; flex-direction: column; gap: 12px; width: min(440px, 100%); min-height: 196px; padding: 24px; border: 1px solid var(--line-strong); border-radius: 14px; background: var(--panel); box-shadow: var(--shadow-modal); }
  h2, p { margin: 0; overflow-wrap: anywhere; }
  h2 { font-size: 1.15rem; }
  p { color: var(--muted); }
  .choice { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-top: auto; }
</style>
