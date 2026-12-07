<script lang="ts">
  // After a save to an untested mouse: keep the changes, or the backup goes back by itself, like a
  // screen resolution change. The countdown needs no click, in case the mouse stopped clicking.
  import { onDestroy, onMount } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { trapFocus } from "../lib/focusTrap";

  interface Props {
    model: string;
    /** Seconds before the changes are undone. */
    seconds?: number;
    /** What happens without an answer, instead of putting the backup back. */
    undoText?: string;
    /** What to check, instead of the buttons that were changed. */
    checkText?: string;
    onkeep: () => void;
    onundo: () => void;
  }

  let {
    model,
    seconds = 15,
    undoText,
    checkText,
    onkeep,
    onundo,
  }: Props = $props();

  let left = $state(0);
  let done = false;
  let timer: ReturnType<typeof setInterval> | undefined;
  let undoButton: HTMLButtonElement | undefined = $state();

  function finish(keep: boolean) {
    if (done) return;
    done = true;
    clearInterval(timer);
    if (keep) onkeep();
    else onundo();
  }

  onMount(() => {
    left = seconds;
    // The keyboard works even if the mouse does not. Enter and Escape both undo: keeping
    // needs a deliberate choice.
    undoButton?.focus();
    timer = setInterval(() => {
      left -= 1;
      if (left <= 0) finish(false);
    }, 1000);
  });

  onDestroy(() => clearInterval(timer));

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") finish(false);
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="backdrop">
  <div class="dialog col" role="alertdialog" aria-modal="true" aria-labelledby="keep-title" aria-describedby="keep-text" use:trapFocus>
    <h2 id="keep-title">{t("dialogs.keep.title")}</h2>
    <p id="keep-text">
      {t("dialogs.keep.text", {
        model,
        check: checkText ?? t("dialogs.keep.checkDefault"),
        undo: undoText ?? t("dialogs.keep.undoDefault"),
        seconds: left,
      })}
    </p>
    <div class="row end">
      <button data-autofocus bind:this={undoButton} onclick={() => finish(false)}>{t("dialogs.keep.undoNow")}</button>
      <button class="primary" onclick={() => finish(true)}>{t("dialogs.keep.keep")}</button>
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
    backdrop-filter: blur(3px);
  }

  .dialog {
    width: min(520px, 100%);
    gap: 12px;
    padding: 24px;
    border-radius: 14px;
    background: var(--panel);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-modal);
  }

  h2 {
    margin: 0;
    font-size: 1.15rem;
  }

  p {
    margin: 0;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
  }
</style>
