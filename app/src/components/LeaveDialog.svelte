<script lang="ts">
  // Asked before a page with unsaved changes is left. Escape and Enter both stay.
  import { t } from "../lib/i18n/index.svelte";
  import { trapFocus } from "../lib/focusTrap";

  let { onstay, onleave }: { onstay: () => void; onleave: () => void } = $props();
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onstay()} />

<div class="backdrop">
  <div class="dialog col" role="alertdialog" aria-modal="true" aria-labelledby="leave-title" aria-describedby="leave-text" use:trapFocus>
    <h2 id="leave-title">{t("mouse.page.unsaved")}</h2>
    <p id="leave-text">{t("shell.unsaved.text")}</p>
    <div class="row end">
      <button class="danger" onclick={onleave}>{t("mouse.page.discard")}</button>
      <button class="primary" data-autofocus onclick={onstay}>{t("shell.unsaved.stay")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--scrim);
  }

  .dialog {
    width: min(440px, 100%);
    gap: 12px;
    padding: 24px;
    border-radius: 14px;
    background: var(--panel);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-modal);
  }

  h2, p { margin: 0; }
  h2 { font-size: 1.15rem; }
  .end { justify-content: flex-end; gap: 8px; }
</style>
