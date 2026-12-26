<script lang="ts">
  // The pages of PeriHub at the side: a line for each device, with its state, and the tools.
  import { t } from "../lib/i18n/index.svelte";
  import type { CorsairInfo, DeviceStatus, PeripheralInfo, ReceiverReport, UnsupportedReceiverDevice } from "../lib/api";
  import { kindIcon, kindName } from "../lib/logitechFeatures";
  import { updates } from "../lib/updates.svelte";
  import Community from "./Community.svelte";
  import Icon from "./Icon.svelte";
  import Status from "./Status.svelte";
  import logo from "../../icon.svg";
  import type { Page } from "../App.svelte";

  interface LogitechEntry { receiver: ReceiverReport; device: UnsupportedReceiverDevice }
  interface Props {
    status: DeviceStatus;
    page: Page;
    /** The devices were looked at once. */
    loaded: boolean;
    anyDevice: boolean;
    keyboardThere: boolean;
    mouseThere: boolean;
    logitechDevices: LogitechEntry[];
    logitechShown: LogitechEntry | null;
    corsairShown: CorsairInfo | null;
    peripheralShown: PeripheralInfo | null;
    /** The address of each device that shares a page with others. */
    logitechKey: (receiver: ReceiverReport, device: UnsupportedReceiverDevice) => string;
    peripheralTab: (key: string) => string;
    hex: (id: number) => string;
    onopen: (page: Page, tab?: string) => void;
  }

  let { status, page, loaded, anyDevice, keyboardThere, mouseThere, logitechDevices, logitechShown, corsairShown, peripheralShown,
    logitechKey, peripheralTab, hex, onopen }: Props = $props();
  const uses = $derived(status.uses ?? { mouse: true, keyboard: true });
</script>

<nav aria-label={t("shell.nav.label")}>
  <div class="brand">
    <img class="logo" src={logo} alt="" />
    <span>PeriHub</span>
  </div>

  <h3>{t("shell.nav.devices")}</h3>
  {#if loaded && !anyDevice && (uses.mouse || uses.keyboard)}
    <button class:active={page === "report"} aria-current={page === "report" ? "page" : undefined} onclick={() => onopen("report")}>
      <Icon name="report" />
      <span class="col tight">
        <span class="name">{t("shell.nav.sendReport")}</span>
        <Status kind="idle" label={t("shell.nav.noDevice")} />
      </span>
    </button>
  {/if}
  {#if keyboardThere || page === "keyboard"}
    <button class:active={page === "keyboard"} aria-current={page === "keyboard" ? "page" : undefined} onclick={() => onopen("keyboard")}>
      <Icon name="keyboard" />
      <span class="col tight">
        <span class="name">{!status.keyboard && status.unsupported_keyboard ? status.unsupported_keyboard : "Apex 3 TKL"}</span>
        {#if status.keyboard}
          <Status kind="ok" label={t("shell.status.connected")} />
        {:else if status.unsupported_keyboard}
          <Status kind="idle" label={t("shell.status.notSupportedYet")} />
        {:else if status.keyboard_error}
          <Status kind="warn" label={t("shell.status.notOpened")} />
        {:else}
          <Status kind="idle" label={t("shell.status.notConnected")} />
        {/if}
      </span>
    </button>
  {/if}
  {#if mouseThere || page === "mouse"}
    <button class:active={page === "mouse"} aria-current={page === "mouse" ? "page" : undefined} onclick={() => onopen("mouse")}>
      <Icon name="mouse" />
      <span class="col tight">
        <span class="name">{status.mouse?.model ?? status.mouse_asleep ?? t("shell.nav.logitechMouse")}</span>
        {#if status.mouse}
          <Status kind="ok" label={t("shell.status.connected")} />
        {:else if status.mouse_asleep}
          <Status kind="asleep" label={t("shell.status.asleep")} />
        {:else if status.mouse_error}
          <Status kind="warn" label={t("shell.status.notOpened")} />
        {:else}
          <Status kind="idle" label={t("shell.status.notConnected")} />
        {/if}
      </span>
    </button>
  {/if}

  {#if status.g300 || status.g300_error || page === "g300"}
    <button class:active={page === "g300"} aria-current={page === "g300" ? "page" : undefined} onclick={() => onopen("g300")}>
      <Icon name="mouse" />
      <span class="col tight">
        <span class="name">Logitech G300</span>
        <Status kind={status.g300 ? "ok" : "idle"} label={status.g300 ? t("shell.status.connected") : t("shell.status.notConnected")} />
      </span>
    </button>
  {/if}
  {#each logitechDevices as { receiver, device } (logitechKey(receiver, device))}
    <button
      class:active={page === "logitech" && logitechShown?.device === device}
      aria-current={page === "logitech" && logitechShown?.device === device ? "page" : undefined}
      onclick={() => onopen("logitech", logitechKey(receiver, device))}
    >
      <Icon name={kindIcon(device.kind)} />
      <span class="col tight">
        <span class="name">Logitech {device.name ?? kindName(device.kind)}</span>
        {#if !receiver.open_slots.includes(device.slot)}
          <!-- A device on its own connection that PeriHub never opened (its node carries typing) is not faulty: it is closed on purpose. -->
          {#if receiver.direct && !receiver.reachable}
            <Status kind="readonly" label={t("shell.status.closedTyping")} />
          {:else}
            <Status kind="asleep" label={receiver.direct ? t("shell.status.notAnswering") : t("shell.status.asleep")} />
          {/if}
        {:else if device.dpi && !device.onboard && !device.read_only}
          <Status kind="experimental" label={t("shell.status.experimental")} />
        {:else}
          <Status kind="readonly" label={t("shell.status.readOnly")} />
        {/if}
      </span>
    </button>
  {/each}
  {#each status.corsair as device (device.product_id)}
    <button
      class:active={page === "corsair" && corsairShown?.product_id === device.product_id}
      aria-current={page === "corsair" && corsairShown?.product_id === device.product_id ? "page" : undefined}
      onclick={() => onopen("corsair", hex(device.product_id))}
    >
      <Icon name={device.kind} />
      <span class="col tight">
        <span class="name">Corsair {device.model}</span>
        <Status
          kind={device.tested ? "ok" : "experimental"}
          label={device.receiver
            ? device.tested ? t("shell.status.testedWireless") : t("shell.status.experimentalWireless")
            : device.tested ? t("shell.status.tested") : t("shell.status.experimental")}
        />
      </span>
    </button>
  {/each}
  {#each status.peripherals as device (device.key)}
    <button
      class:active={page === "peripheral" && peripheralShown?.key === device.key}
      aria-current={page === "peripheral" && peripheralShown?.key === device.key ? "page" : undefined}
      onclick={() => onopen("peripheral", peripheralTab(device.key))}
    >
      <Icon name={device.kind} />
      <span class="col tight">
        <span class="name">{device.brand} {device.model}</span>
        {#if device.tested}
          <Status kind="ok" label={t("shell.status.tested")} />
        {:else}
          <Status kind={device.editable ? "experimental" : "readonly"} label={device.editable ? t("shell.status.experimental") : t("shell.status.readOnly")} />
        {/if}
      </span>
    </button>
  {/each}
  {#if status.qmk.length > 0}
    <button class:active={page === "qmk"} aria-current={page === "qmk" ? "page" : undefined} onclick={() => onopen("qmk")}>
      <Icon name="keyboard" />
      <span class="col tight">
        <span class="name">{t("devices.qmk.title")}</span>
        <Status kind="ok" label={t("shell.status.found", { count: status.qmk.length })} />
      </span>
    </button>
  {/if}
  {#if status.peripherals.length === 0 && status.peripheral_error}
    <button class:active={page === "peripheral"} aria-current={page === "peripheral" ? "page" : undefined} onclick={() => onopen("peripheral")}>
      <Icon name="mouse" />
      <span class="col tight">
        <span class="name">{t("shell.nav.otherDevice")}</span>
        <Status kind="warn" label={t("shell.status.notOpened")} />
      </span>
    </button>
  {/if}
  {#if status.corsair.length === 0 && (status.corsair_error || page === "corsair")}
    <button class:active={page === "corsair"} aria-current={page === "corsair" ? "page" : undefined} onclick={() => onopen("corsair")}>
      <Icon name="mouse" />
      <span class="col tight">
        <span class="name">Corsair</span>
        <Status kind="idle" label={t("shell.status.notConnected")} />
      </span>
    </button>
  {/if}

  {#if anyDevice && page === "report"}
    <button class="active" aria-current="page">
      <Icon name="report" />
      <span class="name">{t("shell.nav.sendReport")}</span>
    </button>
  {/if}

  <h3>{t("shell.nav.tools")}</h3>
  <button
    class:active={page === "wizard"}
    aria-current={page === "wizard" ? "page" : undefined}
    onclick={() => onopen("wizard")}
  >
    <Icon name="report" />
    <span class="name">{t("shell.nav.testDevice")}</span>
  </button>
  {#if uses.mouse}<button class:active={page === "tester"} aria-current={page === "tester" ? "page" : undefined} onclick={() => onopen("tester")}>
    <Icon name="mouse" />
    <span class="name">{t("shell.nav.mouseTester")}</span>
  </button>{/if}
  <button class:active={page === "profiles"} aria-current={page === "profiles" ? "page" : undefined} onclick={() => onopen("profiles")}>
    <Icon name="profiles" />
    <span class="name">{t("shell.nav.appProfiles")}</span>
  </button>
  {#if uses.keyboard}<button class:active={page === "game-lighting"} aria-current={page === "game-lighting" ? "page" : undefined} onclick={() => onopen("game-lighting")}>
    <Icon name="star" />
    <span class="name">{t("gameLighting.nav")}</span>
  </button>{/if}
  <div class="grow"></div>
  <button class:active={page === "settings"} aria-current={page === "settings" ? "page" : undefined} onclick={() => onopen("settings")}>
    <Icon name="settings" />
    <!-- The update chip goes under the name: next to it, a long word (Aggiornamento, Atualização) ran out of the
         sidebar at its narrowest. -->
    <span class="col tight settings-label">
      <span class="name">{t("shell.nav.settings")}</span>
      {#if updates.available}<span class="chip accent update">{t("shell.nav.update")}</span>{/if}
    </span>
  </button>
  <Community icon="chat" />
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 20px 14px 16px;
    background: var(--sidebar);
    border-right: 1px solid var(--line);
    overflow-y: auto;
    scroll-behavior: smooth;
  }

  nav h3 {
    margin: 24px 10px 6px;
    color: var(--accent-2);
  }

  nav .brand + h3 {
    margin-top: 12px;
    padding-top: 0;
    border-top: none;
  }

  nav button {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    padding: 10px;
    font-weight: 500;
    color: var(--muted);
  }

  nav button:hover:not(:disabled),
  nav button:focus-visible {
    background: var(--panel-2);
    border-color: transparent;
    color: var(--text);
  }

  nav button.active,
  nav button.active:hover:not(:disabled) {
    background: var(--panel-2);
    border-color: var(--line-strong);
    color: var(--text);
  }

  nav button.active > :global(svg) {
    color: var(--accent);
  }

  nav button :global(svg) {
    flex: none;
  }

  .name {
    font-weight: 600;
    color: var(--text);
  }

  .tight {
    gap: 1px;
  }

  .settings-label {
    min-width: 0;
    align-items: flex-start;
  }

  .update {
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 700;
    font-size: 22px;
    letter-spacing: -0.04em;
    margin-bottom: 10px;
    padding: 0 10px;
  }

  .logo {
    width: 30px;
    height: 30px;
  }

  /* The list opens upwards, inside the sidebar. */
  nav :global(.menu .pop) { top: auto; right: 0; bottom: calc(100% + 6px); width: auto; min-width: 0; }
  nav :global(.menu .toggle) { gap: 12px; width: 100%; padding: 8px 10px; font-size: 13px; text-align: left; color: var(--muted); background: transparent; border-color: transparent; }
  nav :global(.menu .toggle:is(:hover, [aria-expanded="true"])) { background: var(--panel-2); color: var(--text); }
  nav :global(.menu .toggle > svg:first-child) { color: var(--accent); }
  nav :global(.menu .toggle > svg:last-child) { margin-left: auto; }

  @media (max-height: 740px) {
    nav { padding: 10px; gap: 2px; }
    nav h3, nav .brand + h3 { margin-top: 8px; padding-top: 6px; }
    nav button { padding-block: 6px; }
  }
</style>
