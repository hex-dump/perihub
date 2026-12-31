<script lang="ts" module>
  export type Page =
    | "devices"
    | "keyboard"
    | "mouse"
    | "g300"
    | "corsair"
    | "logitech"
    | "peripheral"
    | "qmk"
    | "report"
    | "wizard"
    | "tester"
    | "profiles"
    | "game-lighting"
    | "settings";
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { currentLanguage, t } from "./lib/i18n/index.svelte";
  import { api, errorText, type DeviceStatus } from "./lib/api";
  import { uniqueBy } from "./lib/unique";
  import { dismissNotice, openNotice, updates } from "./lib/updates.svelte";
  import UpdateNotice from "./components/UpdateNotice.svelte";
  import { followReadOnly, readOnly, setReadOnly } from "./lib/readOnly.svelte";
  import { unsaved } from "./lib/unsaved.svelte";
  import LeaveDialog from "./components/LeaveDialog.svelte";
  import Devices from "./pages/Devices.svelte";
  import Keyboard from "./pages/Keyboard.svelte";
  import AppProfiles from "./pages/AppProfiles.svelte";
  import GameLighting from "./pages/GameLighting.svelte";
  import BriefNotice from "./components/BriefNotice.svelte";
  import Mouse from "./pages/Mouse.svelte";
  import CorsairDevice from "./pages/CorsairDevice.svelte";
  import LogitechDevice from "./pages/LogitechDevice.svelte";
  import type { ReceiverReport, UnsupportedReceiverDevice } from "./lib/api";
  import G300 from "./pages/G300.svelte";
  import Peripheral from "./pages/Peripheral.svelte";
  import QmkKeyboards from "./pages/QmkKeyboards.svelte";
  import Settings from "./pages/Settings.svelte";
  import DeviceReport from "./pages/DeviceReport.svelte";
  import TestWizard from "./pages/TestWizard.svelte";
  import MouseTester from "./pages/MouseTester.svelte";
  import Icon from "./components/Icon.svelte";
  import { prefs } from "./lib/prefs.svelte";
  import Menu from "./components/Menu.svelte";
  import Community from "./components/Community.svelte";
  import WhatsNewDialog from "./components/WhatsNewDialog.svelte";
  import NewYearLetter from "./components/NewYearLetter.svelte";
  import type { ReleaseNotes } from "./lib/changelog";
  import {
    commitStartupDialog,
    isNonStoreInstall,
    needsStoreCheckForNewYearLetter,
    peekStartupDialog,
  } from "./lib/whatsNew";
  import { getVersion } from "@tauri-apps/api/app";
  import { type Unconfirmed, markPrompted, nextToPrompt, unconfirmedDevices } from "./lib/confirmPrompt";
  import type { MissingStep } from "./lib/testHistory";
  import logo from "../icon.svg";
  import { logInterfaceError } from "./lib/interfaceErrors";
  import { handOverUnfinished, unfinishedText, valueText, type UnfinishedResult } from "./lib/saveTest";

  const PAGES: Page[] = [
    "devices",
    "keyboard",
    "mouse",
    "g300",
    "corsair",
    "logitech",
    "peripheral",
    "qmk",
    "report",
    "wizard",
    "tester",
    "profiles",
    "game-lighting",
    "settings",
  ];

  // Navigation through the URL hash (#page or #page:tab), so a page can be opened directly. Without
  // one, the devices are shown.
  function fromHash(): [Page, string | undefined] {
    const [p, tab] = location.hash.slice(1).split(":");
    return [PAGES.includes(p as Page) ? (p as Page) : "devices", tab || undefined];
  }

  /** Why the settings file was not used at start-up, until the user closes the message. */
  let configProblem = $state<string | null>(null);
  /** A USB recording did not finish and left USBPcap installed (Windows): it is offered for removal. */
  let usbLeftover = $state(false);
  let usbCleanup = $state<string | null>(null);
  let usbCleaning = $state(false);

  async function removeUsbPcap() {
    usbCleaning = true;
    usbCleanup = null;
    const unlisten = await api.onUsbRecord((p) => {
      if (p.state === "cleanup") usbCleanup = p.text;
      if (p.state === "failed") usbCleanup = p.text;
      if (p.state === "ended" || p.state === "failed") {
        usbCleaning = false;
        usbLeftover = false;
        unlisten();
        api.usbRecordInfo().then((i) => (usbLeftover = i.leftover), () => {});
      }
    });
    api.usbRecordCleanLeftover().catch((e) => {
      usbCleanup = errorText(e);
      usbCleaning = false;
      unlisten();
    });
  }
  /** Why read-only mode could not be turned off from the bar. */
  let readOnlyError = $state<string | null>(null);

  async function turnOffReadOnly() {
    readOnlyError = null;
    try {
      await setReadOnly(false);
    } catch (e) {
      readOnlyError = errorText(e);
    }
  }

  let [initialPage, initialTab] = fromHash();
  let page = $state<Page>(initialPage);
  let tab = $state<string | undefined>(initialTab);

  /** The device the "Test my device" wizard starts with, when the prompt for an unconfirmed device opened it. */
  let wizardStart = $state<string | null>(null);
  /** And the step the prompt asks for: what this computer has not sent for that device yet. */
  let wizardStartAt = $state<MissingStep | null>(null);

  /** The app whose mouse profile was opened from the list of apps. */
  let openedApp = $state<string | null>(null);
  function openProfile(section: string, n: number, app?: string) {
    openedApp = app ?? null;
    go("mouse", `${section}-${n}`);
  }

  /** Where the user asked to go while the page had unsaved changes. */
  let leaving = $state<{ page: Page; tab?: string } | null>(null);
  /** The address of the page on screen, to go back to it when leaving is refused. */
  let address = location.hash;

  /** Whether the page shown now is the one asked for, also when it was opened without an address. */
  const isHere = (next: Page, nextTab?: string) =>
    next === page &&
    nextTab === (tab ?? (page === "peripheral" && peripheralShown ? peripheralTab(peripheralShown.key) : undefined));

  function go(next: Page, nextTab?: string) {
    if (unsaved.on && !isHere(next, nextTab)) {
      leaving = { page: next, tab: nextTab };
      return;
    }
    if (next !== "wizard") wizardStart = wizardStartAt = null;
    page = next;
    tab = nextTab;
    address = nextTab ? `#${next}:${nextTab}` : `#${next}`;
    // Each page is a step of the history: Back, also the mouse's own button, returns to the one before.
    if (address !== location.hash) history.pushState(null, "", address);
  }

  function leave() {
    const to = leaving!;
    leaving = null;
    unsaved.on = false;
    go(to.page, to.tab);
  }

  let status = $state<DeviceStatus>({
    keyboard: null,
    mouse: null,
    keyboard_error: null,
    mouse_error: null,
    mouse_asleep: null,
    unsupported_keyboard: null,
    conflicts: [],
    corsair: [],
    g300: null,
    g300_error: null,
    corsair_error: null,
    peripherals: [],
    peripheral_error: null,
    qmk: [],
    receivers: [],
    logitech_programs: [],
    sandboxed: false,
    scanned: false,
  });

  const hex = (id: number) => id.toString(16).padStart(4, "0");
  /** Logitech devices behind a receiver that PeriHub only reads, each with a page of its own, and those
   * on their own USB connection (`direct`). */
  const logitechKey = (receiver: ReceiverReport, device: UnsupportedReceiverDevice) =>
    `${hex(receiver.product_id)}-${device.slot}`;
  const logitechDevices = $derived(
    uniqueBy(
      status.receivers.flatMap((receiver) => receiver.unsupported.map((device) => ({ receiver, device }))),
      (d) => logitechKey(d.receiver, d.device),
    ),
  );
  /** The one on screen: the one in the address, or the first one. */
  const logitechShown = $derived(
    logitechDevices.find((d) => logitechKey(d.receiver, d.device) === tab) ??
      (page === "logitech" ? logitechDevices[0] : undefined) ??
      null,
  );

  /** The Corsair device on screen: the one in the address, or the first one. */
  const corsairShown = $derived(
    status.corsair.find((d) => hex(d.product_id) === tab) ?? (page === "corsair" ? status.corsair[0] : undefined) ?? null,
  );

  /** The device of another brand on screen: the one in the address ("vvvv-pppp"), or the first one. */
  const peripheralTab = (key: string) => key.replace(":", "-");
  const peripheralShown = $derived(
    status.peripherals.find((d) => peripheralTab(d.key) === tab) ??
      (page === "peripheral" ? status.peripherals[0] : undefined) ??
      null,
  );

  // Only the devices that are there have a card: connected, asleep, or there but not opened (the error
  // says why, such as a missing permission). With none, the first screen offers a report instead.
  const keyboardThere = $derived(!!(status.keyboard || status.keyboard_error || status.unsupported_keyboard));
  // A receiver without a device page of its own is there too: the mouse page says what it answered,
  // with a test report. Not a Unifying receiver Linux keeps closed: its rule is optional, for those
  // who look for it.
  const uses = $derived(status.uses ?? { mouse: true, keyboard: true });
  const receiverAlone = $derived(
    uses.mouse && status.receivers.some((r) => r.unsupported.length === 0 && !(r.unifying && r.denied)),
  );
  const mouseThere = $derived(!!(status.mouse || status.mouse_error || status.mouse_asleep || receiverAlone));
  const g300There = $derived(!!(status.g300 || status.g300_error));
  const corsairThere = $derived(status.corsair.length > 0 || !!status.corsair_error);
  const peripheralThere = $derived(status.peripherals.length > 0 || !!status.peripheral_error);
  const anyDevice = $derived(
    keyboardThere ||
      mouseThere ||
      g300There ||
      logitechDevices.length > 0 ||
      corsairThere ||
      peripheralThere ||
      status.qmk.length > 0,
  );
  /** A device's own page, or the list of them. */
  const onDevice = $derived(!["wizard", "tester", "profiles", "game-lighting", "settings"].includes(page));
  /** Until the first detection pass is over, nothing is listed: no report offered for devices not looked at yet. */
  let loaded = $state(false);

  function received(next: DeviceStatus) {
    status = next;
    // The backend answers at once, with empty lists, before its first pass has looked at the devices.
    loaded = next.scanned;
  }

  // A one-time prompt for a device nobody has confirmed yet: one at a time, remembered as soon as it
  // is shown. It stays until dismissed or used, and goes away if the device does. Not before the first
  // scan is over (see `unconfirmedDevices`).
  let promptKey = $state<string | null>(null);
  const seenPrompts = new Set<string>();
  /** The device whose own page is open says it is unconfirmed itself (its notice has the same button). */
  const promptPageOpen = (d: Unconfirmed): boolean => {
    const t = d.candidate.target;
    switch (t.type) {
      case "mouse":
        return page === "mouse";
      case "corsair":
        return page === "corsair" && corsairShown?.product_id === t.info.product_id;
      case "peripheral":
        return page === "peripheral" && peripheralShown?.key === t.info.key;
      case "logitech":
        return page === "logitech" && logitechShown?.device.slot === t.device.slot && logitechShown.receiver.product_id === t.receiver.product_id;
      default:
        return false;
    }
  };
  const promptKnown = $derived(unconfirmedDevices(status).find((d) => d.key === promptKey) ?? null);
  // Hidden, not dropped, while that device's page is open: it is back on any other page.
  const prompt = $derived(promptKnown && !promptPageOpen(promptKnown) ? promptKnown : null);
  $effect(() => {
    if (promptKnown) return;
    const next = nextToPrompt(status, seenPrompts, promptPageOpen);
    promptKey = next?.key ?? null;
    if (next) {
      seenPrompts.add(next.key);
      markPrompted(next.key);
    }
  });

  /** What the prompt asks for: the whole report the first time, then only the one thing still missing. */
  function promptText(d: Unconfirmed): string {
    switch (d.missing) {
      case "questions":
        return t("shell.prompt.questions", { name: d.name });
      case "save":
        return t("shell.prompt.save", { name: d.name });
      case "replug":
        return t("shell.prompt.replug", { name: d.name });
      case "undo":
        return t("shell.prompt.undo", { name: d.name });
      default:
        return t("shell.prompt.text", { name: d.name });
    }
  }

  /** The wizard is the guided way to send the report: it opens with the device picked and read. */
  function testPrompted() {
    if (!prompt) return;
    wizardStart = prompt.candidate.id;
    wizardStartAt = prompt.missing;
    promptKey = null;
    go("wizard");
  }

  // A save test that did not finish (PeriHub closed while it waited for the unplugging, say): PeriHub puts its old
  // value back as soon as its device is there, also with no window (save_test.rs), and keeps what it did for this
  // window to say, in a notice each, until it is closed.
  type Recovery = {
    id: number;
    result: UnfinishedResult;
    busy: boolean;
    error: string | null;
  };
  let unfinished = $state<Recovery[]>([]);
  let unfinishedId = 0;
  function showUnfinished(results: UnfinishedResult[]) {
    for (const result of results) {
      // A reconnect can replace a pending decision with an automatic recovery.
      unfinished = unfinished.filter((n) => n.result.test.at !== result.test.at ||
        JSON.stringify(n.result.test.change) !== JSON.stringify(result.test.change));
      unfinished.push({ id: ++unfinishedId, result, busy: false, error: null });
    }
  }

  async function resolveTest(n: Recovery, restore: boolean) {
    if (n.busy || n.result.kind !== "failed" || !n.result.held) return;
    if (restore && (readOnly.on || n.result.held.reason === "otherUnit")) return;
    n.busy = true;
    n.error = null;
    try {
      const change = $state.snapshot(n.result.test.change);
      const result = restore ? await api.saveTestRestore(change) : await api.saveTestDrop(change);
      if (!unfinished.some((x) => x.id === n.id)) return;
      unfinished = unfinished.filter((x) => x.id !== n.id);
      if (result) showUnfinished([result]);
    } catch (e) {
      n.error = errorText(e);
    } finally {
      n.busy = false;
    }
  }

  // The tray and the notifications have no window of their own to read the language from: tell them
  // at start and whenever it changes (they keep it for the next start).
  $effect(() => {
    api.setLanguage(currentLanguage()).catch(() => {});
  });

  /** The one-time New Year 2027 letter replacing automatic What's New on update to 0.21.0. */
  let newYearLetter = $state(false);
  /** The release notes of a version that just replaced another, until the dialog is closed. */
  let whatsNew = $state<ReleaseNotes | null>(null);

  /** The dialog says what the "PeriHub was updated" notice says, so closing it closes the notice too. */
  function closeWhatsNew() {
    whatsNew = null;
    updates.installed = null;
  }

  function closeNewYearLetter() {
    newYearLetter = false;
    updates.installed = null;
  }

  onMount(() => {
    let disposed = false;
    let stopStartupWait: (() => void) | null = null;

    const hasBlockingDialog = () =>
      !!leaving ||
      !!whatsNew ||
      newYearLetter ||
      !!document.querySelector('[role="dialog"], [role="alertdialog"], dialog[open]');

    const canShowStartupDialog = () =>
      !disposed &&
      document.visibilityState === "visible" &&
      !document.hidden &&
      document.hasFocus() &&
      !hasBlockingDialog();

    function scheduleStartupDialog(version: string, nonStore: boolean) {
      if (disposed) return;

      const present = () => {
        if (!canShowStartupDialog()) return false;
        stopStartupWait?.();
        stopStartupWait = null;
        const dialog = commitStartupDialog(version, { nonStore });
        if (dialog.kind === "newYearLetter") {
          whatsNew = null;
          newYearLetter = true;
        } else if (dialog.kind === "whatsNew") {
          newYearLetter = false;
          whatsNew = dialog.notes;
        }
        return true;
      };

      if (peekStartupDialog(version, { nonStore }).kind === "none") {
        commitStartupDialog(version, { nonStore });
        return;
      }

      if (present()) return;

      const onReady = () => {
        present();
      };
      document.addEventListener("visibilitychange", onReady);
      window.addEventListener("focus", onReady);
      const observer = typeof MutationObserver !== "undefined" ? new MutationObserver(onReady) : null;
      observer?.observe(document.body, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["role", "open", "aria-modal"],
      });
      stopStartupWait = () => {
        document.removeEventListener("visibilitychange", onReady);
        window.removeEventListener("focus", onReady);
        observer?.disconnect();
      };
    }

    void getVersion()
      .then(async (version) => {
        if (disposed) return;
        let nonStore = false;
        if (needsStoreCheckForNewYearLetter(version)) {
          try {
            const settings = await api.appSettings();
            nonStore = isNonStoreInstall(settings);
          } catch {
            nonStore = false;
          }
        }
        if (disposed) return;
        scheduleStartupDialog(version, nonStore);
      })
      .catch(() => {});
    api.status().then(received);
    api.configProblem().then((p) => (configProblem = p), () => {});
    api.usbRecordInfo().then((i) => (usbLeftover = i.leftover), () => {});
    // PeriHub checks for updates in the background, also while this window is closed.
    api.updateAvailable().then((u) => u && (updates.available = u));
    api.updateJustInstalled().then((v) => v && (updates.installed = v));
    const unlistenUpdate = api.onUpdate((u) => (updates.available = u));
    const unlistenProgress = api.onUpdateProgress((p) => (updates.progress = p));
    // The notes an older PeriHub kept here go to PeriHub first, then what it did while there was no window.
    handOverUnfinished(api)
      .catch(() => {})
      .then(() => api.saveTestWindowOpen())
      .then(showUnfinished, () => {});
    const unlistenSaveTest = api.onSaveTestResults(() => void api.saveTestResults().then(showUnfinished, () => {}));
    const onHash = () => {
      const [next, nextTab] = fromHash();
      // A page asking whether to keep a save counts down to its undo: Back must not close it.
      const asking = !!document.querySelector('[role="alertdialog"]');
      if (!isHere(next, nextTab) && (asking || unsaved.on)) {
        history.pushState(null, "", address || location.pathname + location.search);
        if (!asking) leaving = { page: next, tab: nextTab };
        return;
      }
      address = location.hash;
      page = next;
      tab = nextTab;
    };
    window.addEventListener("hashchange", onHash);
    const unlisten = api.onStatus(received);
    const stopReadOnly = followReadOnly();
    return () => {
      disposed = true;
      stopStartupWait?.();
      stopStartupWait = null;
      stopReadOnly();
      unlistenUpdate.then((fn) => fn());
      unlistenProgress.then((fn) => fn());
      unlistenSaveTest.then((fn) => fn());
      unlisten.then((fn) => fn());
      window.removeEventListener("hashchange", onHash);
    };
  });
  /** Smooth wheel scrolling on <main> (WebKitGTK's default wheel step is choppy). Respects prefers-reduced-motion. */
  function smoothWheel(node: HTMLElement, _route: string) {
    let target = node.scrollTop;
    let current = node.scrollTop;
    let raf = 0;
    let lastTime = 0;
    const reduced = () => typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

    function tick(now: number) {
      const dt = Math.min(0.05, lastTime ? (now - lastTime) / 1000 : 0.016);
      lastTime = now;
      const diff = target - current;
      if (Math.abs(diff) < 0.5) {
        current = target;
        node.scrollTop = target;
        raf = 0;
        lastTime = 0;
        return;
      }
      // Frame-rate independent exponential easing (smooth at 60Hz, 120Hz, 144Hz+).
      current += diff * (1 - Math.exp(-dt * 14));
      node.scrollTop = current;
      raf = requestAnimationFrame(tick);
    }

    function onWheel(e: WheelEvent) {
      if (e.ctrlKey || e.metaKey || e.shiftKey || e.deltaY === 0 || reduced()) return;
      // Let inner scrollable areas (e.g. dialogs, textareas, selects) handle their own wheel.
      let el = e.target as HTMLElement | null;
      while (el && el !== node) {
        const style = getComputedStyle(el);
        if ((style.overflowY === "auto" || style.overflowY === "scroll") && el.scrollHeight > el.clientHeight) return;
        el = el.parentElement;
      }
      if (node.scrollHeight <= node.clientHeight) return;
      e.preventDefault();
      if (!raf) {
        current = node.scrollTop;
        target = current;
        lastTime = 0;
      }
      const step = e.deltaMode === 1 ? e.deltaY * 36 : e.deltaMode === 2 ? e.deltaY * node.clientHeight : e.deltaY;
      const max = node.scrollHeight - node.clientHeight;
      target = Math.max(0, Math.min(max, target + step));
      if (!raf) raf = requestAnimationFrame(tick);
    }

    function onScroll() {
      // If the user drags the scrollbar directly while not animating, keep target in sync.
      if (!raf) {
        current = node.scrollTop;
        target = current;
      }
    }

    node.addEventListener("wheel", onWheel, { passive: false });
    node.addEventListener("scroll", onScroll, { passive: true });
    return {
      // A new page starts at its title, even during a wheel animation.
      update(_nextRoute: string) {
        if (raf) cancelAnimationFrame(raf);
        raf = lastTime = target = current = 0;
        node.scrollTop = 0;
      },
      destroy() {
        node.removeEventListener("wheel", onWheel);
        node.removeEventListener("scroll", onScroll);
        if (raf) cancelAnimationFrame(raf);
      },
    };
  }
</script>

<div class="shell">
  <nav aria-label={t("shell.nav.label")}>
    <div class="brand">
      <img class="logo" src={logo} alt="" />
      <span>PeriHub</span>
    </div>

    <button class:active={onDevice} aria-current={page === "devices" ? "page" : onDevice ? "true" : undefined} onclick={() => go("devices")}>{t("shell.nav.devices")}</button>
    <button class:active={page === "profiles"} aria-current={page === "profiles" ? "page" : undefined} onclick={() => go("profiles")}>{t("shell.nav.appProfiles")}</button>
    {#if uses.keyboard}<button class:active={page === "game-lighting"} aria-current={page === "game-lighting" ? "page" : undefined} onclick={() => go("game-lighting")}>{t("gameLighting.nav")}</button>{/if}
    <Menu id="tools" label={t("shell.nav.tools")} active={page === "wizard" || page === "tester"}>
      {#snippet children(close)}
        <button class:active={page === "wizard"} aria-current={page === "wizard" ? "page" : undefined}
          onclick={() => {
            close();
            wizardStart = wizardStartAt = null;
            go("wizard");
          }}><Icon name="report" />{t("shell.nav.testDevice")}</button>
        {#if uses.mouse}<button class:active={page === "tester"} aria-current={page === "tester" ? "page" : undefined}
          onclick={() => {
            close();
            go("tester");
          }}><Icon name="mouse" />{t("shell.nav.mouseTester")}</button>{/if}
      {/snippet}
    </Menu>
    <Community />
    <button class="settings" class:active={page === "settings"} aria-current={page === "settings" ? "page" : undefined}
      title={t("shell.nav.settings")} onclick={() => go("settings")}>
      <span class="sr-only">{t("shell.nav.settings")}</span>
      {#if updates.available}<span class="chip accent">{t("shell.nav.update")}</span>{/if}
      <Icon name="gear" size={22} />
    </button>
  </nav>

  <main use:smoothWheel={page + ":" + (tab ?? "")}>
    <div class="content">
      {#if prompt}
        <div class="notice info row confirm" role="region" aria-label={t("shell.prompt.region")}>
          <span class="grow">
            {promptText(prompt)}
          </span>
          <button class="tiny" onclick={testPrompted}>{prompt.missing === "all" ? t("shell.prompt.send") : t("shell.prompt.continue")}</button>
          <button class="ghost tiny" aria-label={t("shell.prompt.dismiss")} onclick={() => (promptKey = null)}><Icon name="close" /></button>
        </div>
      {/if}
      {#each unfinished as n (n.id)}
        {@const r = n.result}
        {@const held = r.kind === "failed" && r.held}
        {@const kind = r.kind === "restored" || r.kind === "already" ? "ok" : r.kind === "failed" && !held ? "error" : "warn"}
        <div class="notice row save-test-unfinished {kind}" role={kind === "ok" ? "status" : "alert"}>
          <span class="grow">{unfinishedText(r)}{#if n.error} {n.error}{/if}</span>
          {#if held}
            {#if held.reason !== "otherUnit"}
              <button class="tiny" disabled={n.busy || readOnly.on} onclick={() => resolveTest(n, true)}>
                {t("shell.saveTest.putBack", { from: valueText({ change: r.test.change, visual: false }, r.test.from) })}
              </button>
            {/if}
            <button class="tiny" disabled={n.busy} onclick={() => resolveTest(n, false)}>{t("shell.saveTest.leave")}</button>
          {/if}
          <button class="tiny" disabled={n.busy} onclick={() => (unfinished = unfinished.filter((x) => x.id !== n.id))}>{t("shell.close")}</button>
        </div>
      {/each}
      {#if openNotice()}
        {@const found = openNotice()!}
        <UpdateNotice info={found} ondismiss={() => dismissNotice(found.version)} />
      {/if}
      {#if updates.installed && !whatsNew && !newYearLetter}
        <div class="notice ok row updated">
          <span>{t("shell.updated", { version: updates.installed })}</span>
          <button class="tiny" onclick={() => (updates.installed = null)}>{t("shell.close")}</button>
        </div>
      {/if}
      {#if usbLeftover}
        <div class="notice warn row usb-leftover" role="alert">
          <span class="grow">
            {t("shell.usb.leftover")}
          </span>
          <button class="tiny" disabled={usbCleaning} onclick={removeUsbPcap}>{usbCleaning ? t("shell.usb.removing") : t("shell.usb.remove")}</button>
        </div>
      {/if}
      {#if usbCleanup}
        <div class="notice row" class:ok={usbCleanup.startsWith("USBPcap was removed:")} class:warn={!usbCleanup.startsWith("USBPcap was removed:")}>
          <span class="grow">{usbCleanup}</span>
          <button class="tiny" onclick={() => (usbCleanup = null)}>{t("shell.close")}</button>
        </div>
      {/if}
      {#if configProblem}
        <div class="notice warn row config-problem" role="alert">
          <span>{configProblem}</span>
          <button class="tiny" onclick={() => (configProblem = null)}>{t("shell.close")}</button>
        </div>
      {/if}
      {#if readOnly.on}
        <div class="notice warn row read-only">
          <span><b>{t("shell.readOnly.title")}</b> {t("shell.readOnly.text")}</span>
          <button class="tiny" onclick={turnOffReadOnly}>{t("shell.readOnly.turnOff")}</button>
        </div>
        {#if readOnlyError}<div class="notice error" role="alert">{t("shell.readOnly.offFailed", { error: readOnlyError })}</div>{/if}
      {/if}
      {#each status.conflicts as name (name)}
        <BriefNotice title={t("shell.conflict.title", { name })} hint={t("shell.conflict.hint")}>
          {name === "Logitech Gaming Software" ? t("shell.conflict.lgs") : t("shell.conflict.generic")}
        </BriefNotice>
      {/each}
      <!-- A page that throws says so here, and the others still open (issue #40). -->
      {#key page}<svelte:boundary onerror={(e) => logInterfaceError(`page ${page}`, e)}>
      {#if page === "devices" && anyDevice}
        <Devices {status} {mouseThere} onopen={go}
          logitech={logitechDevices.map((d) => ({ ...d, tab: logitechKey(d.receiver, d.device) }))} />
      {:else if page === "keyboard"}
        {#key tab}<Keyboard
            info={status.keyboard}
            error={status.keyboard_error}
            unsupported={status.unsupported_keyboard}
            initialTab={tab}
          />{/key}
      {:else if page === "mouse" && tab === "choose" && status.mouse}
        <AppProfiles {status} choosing onslot={(n, app) => openProfile("buttons", n, app)} />
      {:else if page === "mouse"}
        {#key tab}<Mouse
            info={status.mouse}
            error={status.mouse_error}
            asleep={status.mouse_asleep}
            receivers={status.receivers.filter((r) => !r.direct)}
            unopened={status.mouse_unopened}
            initialTab={tab}
            {openedApp}
            onapps={status.mouse?.verified ? () => go("mouse", "choose") : undefined}
          />{/key}
      {:else if page === "g300"}
        <G300 info={status.g300} error={status.g300_error} />
      {:else if page === "logitech"}
        {#key logitechShown ? logitechKey(logitechShown.receiver, logitechShown.device) : null}<LogitechDevice
            receiver={logitechShown?.receiver ?? null}
            device={logitechShown?.device ?? null}
            programs={status.logitech_programs}
            sandboxed={status.sandboxed}
          />{/key}
      {:else if page === "corsair"}
        {#key corsairShown?.product_id}<CorsairDevice
            info={corsairShown}
            error={status.corsair_error}
            sandboxed={status.sandboxed}
          />{/key}
      {:else if page === "peripheral"}
        {#key peripheralShown?.key}<Peripheral info={peripheralShown} error={status.peripheral_error} sandboxed={status.sandboxed} />{/key}
      {:else if page === "qmk"}
        <QmkKeyboards keyboards={status.qmk} onopen={(key) => go("peripheral", peripheralTab(key))} />
      {:else if page === "report" || page === "devices"}
        <!-- Until the devices were looked at, "no device found" would be a guess. -->
        {#if loaded && !(uses.mouse && uses.keyboard)}
          <div class="notice info row off">
            <span class="grow">{t(uses.mouse ? "shell.off.keyboard" : uses.keyboard ? "shell.off.mouse" : "shell.off.both")}</span>
            <button class="tiny" onclick={() => go("settings")}>{t("shell.nav.settings")}</button>
          </div>
        {/if}
        {#if loaded && (uses.mouse || uses.keyboard)}<DeviceReport
            alone={!anyDevice}
            shown={[
              ...status.qmk.map((k) => k.key),
              ...status.receivers.filter((r) => r.direct).map((r) => `046d:${hex(r.product_id)}`),
            ]}
          />{/if}
      {:else if page === "wizard"}
        {#key wizardStart}<TestWizard {status} start={wizardStart} startAt={wizardStartAt} />{/key}
      {:else if page === "tester"}
        <MouseTester />
      {:else if page === "profiles"}
        <AppProfiles {status} onslot={(n, app) => openProfile("buttons", n, app)} />
      {:else if page === "game-lighting"}
        <GameLighting />
      {:else if page === "settings"}
        <Settings {status} />
      {/if}
      {#snippet failed(error, reset)}
        <div class="notice error row page-error" role="alert">
          <span class="grow">{t("shell.pageError", { error: errorText(error) })}</span>
          <button class="tiny" onclick={reset}>{t("shell.tryAgain")}</button>
        </div>
      {/snippet}
      </svelte:boundary>{/key}
    </div>
  </main>
</div>

{#if leaving}
  <LeaveDialog onstay={() => (leaving = null)} onleave={leave} />
{/if}

{#if newYearLetter}
  <NewYearLetter onclose={closeNewYearLetter} />
{:else if whatsNew}
  <WhatsNewDialog notes={whatsNew} onclose={closeWhatsNew} />
{/if}

<style>
  .shell {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    height: 100vh;
  }

  nav {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 10px clamp(20px, 3vw, 44px);
    background: var(--bar);
    border-bottom: 1px solid var(--line);
  }

  nav > button, nav :global(.toggle) {
    padding: 9px 13px;
    background: transparent;
    border: none;
    border-radius: 8px;
    font-weight: 500;
    color: var(--muted);
    white-space: nowrap;
  }
  nav > button:hover:not(:disabled), nav :global(.toggle:hover), nav :global(.toggle[aria-expanded="true"]) {
    background: var(--panel-2);
    color: var(--text);
  }
  nav > button.active, nav :global(.toggle.active) { color: var(--accent); }

  .settings { display: flex; align-items: center; gap: 10px; margin-left: auto; }

  .read-only {
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    margin-bottom: 18px;
  }

  .confirm, .off {
    align-items: center;
    gap: 10px;
    margin-bottom: 18px;
  }

  .updated {
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    margin-bottom: 18px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 700;
    font-size: 19px;
    letter-spacing: -0.04em;
    margin-right: 18px;
  }

  .logo {
    width: 28px;
    height: 28px;
  }

  main {
    scroll-padding-bottom: var(--action-space, 12px);
    --pad-x: clamp(20px, 3vw, 44px);
    --pad-y: clamp(18px, 2.4vw, 32px);
    overflow-y: auto;
    overflow-x: hidden;
    scroll-behavior: auto;
    padding: var(--pad-y) var(--pad-x);
  }

  .content {
    width: 100%;
    max-width: 1720px;
    min-height: 100%;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
  }

  @media (max-width: 1100px) {
    .brand { margin-right: 6px; }
    .brand span { display: none; }
  }

  @media (max-height: 740px) {
    nav { padding-block: 6px; }
    main { --pad-y: 14px; }
  }
</style>
