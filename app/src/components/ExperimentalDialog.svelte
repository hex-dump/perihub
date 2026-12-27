<script lang="ts">
  // Before the first save to a mouse whose memory format nobody has tested yet: what could go
  // wrong, what PeriHub does about it, and the "No warranty" box to tick. Asked once per mouse.
  import { t } from "../lib/i18n/index.svelte";
  import NoWarranty from "./NoWarranty.svelte";
  import { trapFocus } from "../lib/focusTrap";
  interface Props {
    /** The mouse, e.g. "G403 HERO". */
    model: string;
    profileFormat: number;
    sectorSize: number;
    /** The button that goes on with the write, e.g. "Save to mouse". */
    action: string;
    /** Through a LIGHTSPEED receiver, on a memory format saved to with the cable: the radio is what is untested. */
    receiver?: boolean;
    /** A tester saved to this model through a receiver: the dialog says so, the safeguards stay. */
    receiverConfirmed?: boolean;
    /** A tester saved to this model in this memory format with its cable: the dialog says so, the safeguards stay. */
    cableConfirmed?: boolean;
    /** Memory format 10 on that model: the profile list is off with the cable too, and through a receiver new macros
     * longer than a sector (issue #490). */
    listOff?: boolean;
    /** Over Bluetooth, on a tested memory format: the connection is what is untested (issue #43). */
    bluetooth?: boolean;
    /** A tester saved to this model over Bluetooth: the intro says so, the safeguards stay. */
    bluetoothConfirmed?: boolean;
    onconfirm: () => void;
    onclose: () => void;
  }

  let { model, profileFormat, sectorSize, action, receiver = false, receiverConfirmed = false, cableConfirmed = false, listOff = false, bluetooth = false, bluetoothConfirmed = false, onconfirm, onclose }: Props =
    $props();

  let understood = $state(false);

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="backdrop">
  <div class="dialog col" role="dialog" aria-modal="true" aria-labelledby="experimental-title" use:trapFocus>
    <h2 id="experimental-title">{t("dialogs.experimental.title", { model })}</h2>
    {#if bluetooth}
      <p>
        {t(
          bluetoothConfirmed ? "dialogs.experimental.introBluetoothConfirmed" : "dialogs.experimental.introBluetooth",
          { model, profileFormat, sectorSize },
        )}
      </p>
    {:else if receiver}
      <p>{t(receiverConfirmed ? "dialogs.experimental.introReceiverConfirmed" : "dialogs.experimental.introReceiver", { model })}</p>
    {:else}
      <p>{t(cableConfirmed ? "dialogs.experimental.introCableConfirmed" : "dialogs.experimental.introFormat", { model, profileFormat, sectorSize })}</p>
    {/if}
    <ul>
      <li>
        <b>{t("dialogs.experimental.wrongLabel")}</b>
        {bluetooth
          ? t("dialogs.experimental.wrongBluetooth")
          : receiver
            ? t("dialogs.experimental.wrongReceiver")
            : t("dialogs.experimental.wrongFormat")}
      </li>
      <li>
        <b>{t("dialogs.experimental.protectLabel")}</b>
        {bluetooth
          ? t("dialogs.experimental.protectBluetooth")
          : receiver
            ? t("dialogs.experimental.protectReceiver")
            : t("dialogs.experimental.protectFormat")}
      </li>
      <li>
        <b>{t("dialogs.experimental.offLabel")}</b>
        {bluetooth
          ? t("dialogs.experimental.offBluetooth")
          : listOff
            ? receiver
              ? t("dialogs.experimental.offLongMacros", { bytes: sectorSize - 2 })
              : t("dialogs.experimental.offProfileList")
            : receiver
              ? t("dialogs.experimental.offReceiver")
              : t("dialogs.experimental.offFormat")}
      </li>
    </ul>
    <p class="muted small">
      {bluetooth
        ? t(bluetoothConfirmed ? "dialogs.experimental.noteBluetoothConfirmed" : "dialogs.experimental.noteBluetooth", { model })
        : receiver
          ? t(receiverConfirmed ? "dialogs.experimental.noteReceiverConfirmed" : "dialogs.experimental.noteReceiver", { model })
          : t(cableConfirmed ? "dialogs.experimental.noteCableConfirmed" : "dialogs.experimental.noteFormat", { model })}
    </p>
    <NoWarranty device={`Logitech ${model}`} confirmed={receiverConfirmed || cableConfirmed} cable={cableConfirmed} bind:accepted={understood} />
    <div class="row end">
      <button data-autofocus onclick={onclose}>{t("dialogs.cancel")}</button>
      <button class="primary" disabled={!understood} onclick={onconfirm}>{action}</button>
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
