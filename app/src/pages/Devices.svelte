<script lang="ts">
  // The first screen: a card for each device that is there, drawn as it is. A click opens its page.
  import { api, type Battery, type DeviceStatus, type ReceiverReport, type UnsupportedReceiverDevice } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { corsairSize, logitechLayoutKey, logitechSize, peripheralSize, qmkSize } from "../lib/keyboardColors";
  import { detectSize, type DetectedSize } from "../lib/keyboardFormFactor";
  import { keyboardCaps } from "../lib/keyboardGeometry";
  import { APEX_3_TKL, keyboardLayout, keyboardSize } from "../lib/keyboardLayout.svelte";
  import { kindIcon, kindName } from "../lib/logitechFeatures";
  import type { StatusKind } from "../lib/status";
  import Icon from "../components/Icon.svelte";
  import KeyboardView from "../components/KeyboardView.svelte";
  import MouseDrawing from "../components/MouseDrawing.svelte";
  import Status from "../components/Status.svelte";

  type DevicePage = "keyboard" | "mouse" | "g300" | "logitech" | "corsair" | "peripheral" | "qmk";
  interface Card {
    page: DevicePage;
    tab?: string;
    name: string;
    kind: StatusKind;
    state: string;
    battery?: Battery | null;
    /** What is drawn; without either, an icon. */
    mouse?: { id: number; model?: string };
    keyboard?: { key: string; size: DetectedSize };
  }

  interface Props {
    status: DeviceStatus;
    /** The Logitech devices with a page of their own, and the address of each. */
    logitech: { receiver: ReceiverReport; device: UnsupportedReceiverDevice; tab: string }[];
    /** A Logitech mouse, or a receiver nothing answered through. */
    mouseThere: boolean;
    onopen: (page: DevicePage, tab?: string) => void;
  }

  let { status, logitech, mouseThere, onopen }: Props = $props();

  // shortcut: read when the devices change, not every few seconds; the mouse's own page follows it live.
  let battery = $state<Battery | null>(null);
  $effect(() => {
    if (status.mouse) api.mouseLive().then((live) => (battery = live.battery), () => {});
  });
  const batteryText = (b: Battery) =>
    b.state === "full" ? t("mouse.battery.charged") : b.estimated ? t("mouse.battery.about", { percent: b.percent }) : `${b.percent}%`;

  const hex = (id: number) => id.toString(16).padStart(4, "0");

  function logitechState({ receiver, device }: Props["logitech"][number]): [StatusKind, string] {
    // A device on its own connection that PeriHub never opened (its node carries typing) is not faulty: it is closed on purpose.
    if (!receiver.open_slots.includes(device.slot))
      return receiver.direct && !receiver.reachable
        ? ["readonly", t("shell.status.closedTyping")]
        : ["asleep", receiver.direct ? t("shell.status.notAnswering") : t("shell.status.asleep")];
    return device.dpi && !device.onboard && !device.read_only
      ? ["experimental", t("shell.status.experimental")]
      : ["readonly", t("shell.status.readOnly")];
  }

  const cards = $derived.by(() => {
    const list: Card[] = [];
    if (status.keyboard || status.keyboard_error || status.unsupported_keyboard) {
      const [kind, state]: [StatusKind, string] = status.keyboard
        ? ["ok", t("shell.status.connected")]
        : status.unsupported_keyboard
          ? ["idle", t("shell.status.notSupportedYet")]
          : ["warn", t("shell.status.notOpened")];
      const name = (!status.keyboard && status.unsupported_keyboard) || "Apex 3 TKL";
      list.push({ page: "keyboard", name, kind, state, keyboard: { key: APEX_3_TKL, size: detectSize(name) } });
    }
    if (mouseThere) {
      const [kind, state]: [StatusKind, string] = status.mouse
        ? ["ok", t("shell.status.connected")]
        : status.mouse_asleep
          ? ["asleep", t("shell.status.asleep")]
          : status.mouse_error
            ? ["warn", t("shell.status.notOpened")]
            : ["idle", t("shell.status.notConnected")];
      const name = status.mouse?.model ?? status.mouse_asleep ?? t("shell.nav.logitechMouse");
      list.push({ page: "mouse", name, kind, state, battery: status.mouse && battery, mouse: { id: status.mouse?.product_id ?? 0, model: name } });
    }
    if (status.g300 || status.g300_error)
      list.push({
        page: "g300", name: "Logitech G300", mouse: { id: 0 },
        kind: status.g300 ? "ok" : "warn", state: status.g300 ? t("shell.status.connected") : t("shell.status.notOpened"),
      });
    for (const l of logitech) {
      const [kind, state] = logitechState(l);
      list.push({
        page: "logitech", tab: l.tab, name: `Logitech ${l.device.name ?? kindName(l.device.kind)}`, kind, state, battery: l.device.battery,
        ...(kindIcon(l.device.kind) === "keyboard"
          ? { keyboard: { key: logitechLayoutKey(l.receiver, l.device), size: logitechSize(l.device) } }
          : { mouse: { id: l.device.wireless_id ?? 0, model: l.device.name ?? undefined } }),
      });
    }
    for (const d of status.corsair)
      list.push({
        page: "corsair", tab: hex(d.product_id), name: `Corsair ${d.model}`,
        kind: d.tested ? "ok" : "experimental",
        state: d.receiver
          ? d.tested ? t("shell.status.testedWireless") : t("shell.status.experimentalWireless")
          : d.tested ? t("shell.status.tested") : t("shell.status.experimental"),
        ...(d.kind === "keyboard" ? { keyboard: { key: `1b1c:${hex(d.product_id)}`, size: corsairSize(d) } } : { mouse: { id: 0, model: d.model } }),
      });
    if (!status.corsair.length && status.corsair_error)
      list.push({ page: "corsair", name: "Corsair", kind: "warn", state: t("shell.status.notOpened") });
    for (const d of status.peripherals)
      list.push({
        page: "peripheral", tab: d.key.replace(":", "-"), name: `${d.brand} ${d.model}`,
        kind: d.tested ? "ok" : d.editable ? "experimental" : "readonly",
        state: d.tested ? t("shell.status.tested") : d.editable ? t("shell.status.experimental") : t("shell.status.readOnly"),
        ...(d.kind === "keyboard" ? { keyboard: { key: d.key, size: peripheralSize(d) } } : { mouse: { id: 0, model: d.model } }),
      });
    if (!status.peripherals.length && status.peripheral_error)
      list.push({ page: "peripheral", name: t("shell.nav.otherDevice"), kind: "warn", state: t("shell.status.notOpened") });
    // One that PeriHub opened has its own page, and its card above.
    for (const k of status.qmk.filter((k) => !status.peripherals.some((d) => d.key === k.key))) {
      const size = qmkSize({ brand: k.brand, model: k.name });
      const known = keyboardSize(k.key, size).from !== "guess";
      list.push({
        page: "qmk", name: `${k.brand} ${k.name}`, kind: known ? "ok" : "idle",
        state: known ? t("shell.status.connected") : t("devices.qmk.chooseSize"), keyboard: { key: k.key, size },
      });
    }
    return list;
  });
</script>

<h1 class="sr-only">{t("shell.nav.devices")}</h1>
<div class="devices">
  {#each cards as card (card.page + (card.tab ?? card.keyboard?.key ?? ""))}
    <button class="device" onclick={() => onopen(card.page, card.tab)}>
      <span class="name">{card.name}</span>
      <span class="now">
        <Status kind={card.kind} label={card.state} />
        {#if card.battery}
          <span class:low={card.battery.percent <= 15 && card.battery.state === "discharging"} title={t("mouse.page.battery")}>{batteryText(card.battery)}</span>
        {/if}
      </span>
      <span class="picture" aria-hidden="true">
        {#if card.mouse}
          <MouseDrawing productId={card.mouse.id} model={card.mouse.model} />
        {:else if card.keyboard && keyboardSize(card.keyboard.key, card.keyboard.size).from === "guess"}
          <Icon name="keyboard" size={96} />
        {:else if card.keyboard}
          {@const layout = keyboardLayout(card.keyboard.key, null)}
          <span class="board">
            <KeyboardView caps={keyboardCaps(keyboardSize(card.keyboard.key, card.keyboard.size).size, layout.physical)}
              legends={layout.legends} physical={layout.physical} label="" />
          </span>
        {:else}
          <Icon name="mouse" size={96} />
        {/if}
      </span>
    </button>
  {/each}
</div>

<style>
  .devices {
    display: flex;
    flex-wrap: wrap;
    align-content: center;
    justify-content: center;
    gap: 20px;
    flex: 1;
  }

  .device {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
    width: 340px;
    padding: 24px;
    text-align: left;
    background: var(--panel);
    border: 1px solid transparent;
    border-radius: 14px;
  }
  .device:hover, .device:focus-visible { background: var(--panel-2); border-color: var(--line-strong); }

  .name { font-size: 21px; font-weight: 600; line-height: 1.25; letter-spacing: -0.02em; overflow-wrap: anywhere; }
  .now { display: flex; flex-wrap: wrap; gap: 4px 14px; font-size: 13px; font-weight: 500; color: var(--muted); }
  .low { color: var(--warn); }

  .picture { display: grid; place-items: center; height: 300px; margin-top: 10px; color: var(--faint); }
  .picture > :global(svg[viewBox="0 0 316 420"]) { width: auto; height: 280px; }
  /* The board is drawn at its full size and made smaller whole, with its keys' corners and letters. */
  .board { display: block; width: 760px; zoom: 0.38; }
</style>
