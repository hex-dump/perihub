<script lang="ts">
  // Before the first save to the memory of a device of another brand: what could go wrong, what
  // PeriHub does about it, and the "No warranty" box to tick. Asked once per device.
  import { t } from "../lib/i18n/index.svelte";
  import NoWarranty from "./NoWarranty.svelte";
  import { trapFocus } from "../lib/focusTrap";

  interface Props {
    /** e.g. "ASUS ROG Keris". */
    device: string;
    /** Where PeriHub knows the protocol from. */
    source: string;
    /** A setting the device keeps and cannot report: nothing can be backed up, read back or undone by PeriHub. */
    unreadable?: boolean;
    /** Session-only lighting that takes control of the keyboard in software mode (not saved to memory). */
    takesOver?: boolean;
    /** PeriHub runs as a Flatpak and cannot see whether another Corsair program runs. */
    sandboxed?: boolean;
    onconfirm: () => void;
    onclose: () => void;
  }

  let { device, source, unreadable = false, takesOver = false, sandboxed = false, onconfirm, onclose }: Props = $props();

  let understood = $state(false);

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="backdrop">
  <div class="dialog col" role="dialog" aria-modal="true" aria-labelledby="save-title" use:trapFocus>
    <h2 id="save-title">{t(takesOver ? "dialogs.peripheral.titleTakeover" : "dialogs.peripheral.title", { device })}</h2>
    <p>{t(takesOver ? "dialogs.peripheral.introTakeover" : "dialogs.peripheral.intro", { device, source })}</p>
    {#if takesOver}
      <ul>
        <li>
          <b>{t("dialogs.peripheral.wrongLabel")}</b>
          {t("dialogs.peripheral.wrongTakeover")}
        </li>
        <li>
          <b>{t("dialogs.peripheral.protectLabel")}</b>
          {t("dialogs.peripheral.protectTakeover")}
        </li>
      </ul>
      {#if sandboxed}
        <p><b>{t("devices.corsair.flatpakLead")}</b> {t("devices.corsair.flatpakBody")}</p>
      {/if}
    {:else if unreadable}
      <ul>
        <li>
          <b>{t("dialogs.peripheral.wrongLabel")}</b>
          {t("dialogs.peripheral.wrongUnreadable")}
        </li>
        <li>
          <b>{t("dialogs.peripheral.protectLabel")}</b>
          {t("dialogs.peripheral.protectUnreadable1")}
          <b>{t("dialogs.peripheral.putBack")}</b>
          {t("dialogs.peripheral.protectUnreadable2")}
        </li>
      </ul>
    {:else}
      <ul>
        <li>
          <b>{t("dialogs.peripheral.wrongLabel")}</b>
          {t("dialogs.peripheral.wrong")}
        </li>
        <li>
          <b>{t("dialogs.peripheral.protectLabel")}</b>
          {t("dialogs.peripheral.protect")}
        </li>
      </ul>
    {/if}
    <p class="muted small">{t(takesOver ? "dialogs.peripheral.noteTakeover" : "dialogs.peripheral.note", { device })}</p>
    <NoWarranty {device} bind:accepted={understood} />
    <div class="row end">
      <button data-autofocus onclick={onclose}>{t("dialogs.cancel")}</button>
      <button class="primary" disabled={!understood} onclick={onconfirm}>{t(takesOver ? "devices.corsair.turnOn" : "dialogs.peripheral.save")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--scrim);
    backdrop-filter: blur(3px);
  }

  .dialog {
    width: min(620px, 100%);
    max-height: 100%;
    overflow-y: auto;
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

  p,
  ul {
    margin: 0;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-left: 20px;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
  }
</style>
