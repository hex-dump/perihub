<script lang="ts">
  import { deviceLines } from "../lib/deviceLines";
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import WhatsNewDialog from "../components/WhatsNewDialog.svelte";
  import { currentNotes } from "../lib/whatsNew";
  import { api, errorText, type AppSettings, type BatteryAlerts, type DeviceStatus, type WriteEntry } from "../lib/api";
  import { readOnly, setReadOnly, writeTime } from "../lib/readOnly.svelte";
  import { INSTALL_NOTE, checkForUpdate, installUpdate, installingText, updates } from "../lib/updates.svelte";
  import TestReport from "../components/TestReport.svelte";
  import SupportedDevices from "../components/SupportedDevices.svelte";
  import { ACCENTS, CORNERS, THEMES } from "../lib/theme";
  import { prefs, setAccent, setCorners, setTheme } from "../lib/prefs.svelte";

  interface Props {
    status: DeviceStatus;
  }

  let { status }: Props = $props();
  const lines = $derived(deviceLines(status));
  let settings = $state<AppSettings | null>(null);
  let error = $state<string | null>(null);
  let version = $state("");
  let showCredits = $state(false);
  let showNotes = $state(false);

  // Autostart can also change outside PeriHub, for example in Task Manager.
  async function refresh() {
    settings = await api.appSettings();
  }

  onMount(() => {
    getVersion().then((v) => (version = v));
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  });

  /** The writes of this session, newest first, read when the list is opened. */
  let writes = $state<WriteEntry[]>([]);
  let switching = $state(false);

  async function loadWrites() {
    try {
      writes = (await api.writeLog()).reverse();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function clearWrites() {
    await api.clearWriteLog().catch((e) => (error = errorText(e)));
    await loadWrites();
  }

  async function toggleReadOnly(box: HTMLInputElement) {
    switching = true;
    try {
      await setReadOnly(box.checked);
      error = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      box.checked = readOnly.on;
      switching = false;
    }
  }

  const LOW_LEVELS = [5, 10, 15, 20, 25, 30, 40, 50];

  /** The levels to choose from, with the one in use if it came from the settings file. */
  const lowLevels = (current: number) => (LOW_LEVELS.includes(current) ? LOW_LEVELS : [...LOW_LEVELS, current].sort((a, b) => a - b));

  async function updateBattery(change: Partial<BatteryAlerts>, input: HTMLInputElement | HTMLSelectElement) {
    if (!settings) return;
    const before = settings.battery;
    try {
      settings = await api.setAppSettings({ ...settings, battery: { ...before, ...change } });
      error = null;
    } catch (e) {
      error = errorText(e);
      // Nothing changed, so the control goes back.
      if (input instanceof HTMLInputElement) input.checked = !input.checked;
      else input.value = String(before.low_percent);
    }
  }

  async function update(change: Partial<AppSettings>, box: HTMLInputElement) {
    if (!settings) return;
    try {
      settings = await api.setAppSettings({ ...settings, ...change });
      error = null;
    } catch (e) {
      error = errorText(e);
      // Nothing changed, so the box goes back: `checked` alone would not redo it.
      box.checked = !box.checked;
    }
  }
</script>

<header class="page-head settings-head">
  <div class="col tight grow">
    <h1>Settings</h1>
    <span class="muted small">Appearance, startup, device safety and diagnostics</span>
  </div>
  <button class="danger" onclick={() => api.quit()}>Quit PeriHub</button>
</header>

{#if error}<div class="notice error" role="alert">{error}</div>{/if}

<div class="settings-grid">
  <div class="settings-col">
    <section class="panel-group">
      <h2>Appearance</h2>
      <div class="col theme-block">
        <span class="label" id="theme-label">Theme</span>
        <div class="theme-grid" role="group" aria-labelledby="theme-label">
          {#each THEMES as theme (theme.id)}
            {@const [bg, side, surface, line, ink] = theme.preview}
            <button
              class="theme-card"
              class:active={prefs.theme === theme.id}
              aria-pressed={prefs.theme === theme.id}
              aria-label={theme.label}
              onclick={() => setTheme(theme.id)}
            >
              <span class="theme-preview" style:background={bg} style:border-color={line} aria-hidden="true">
                <span class="tp-side" style:background={side} style:border-right-color={line}>
                  <span class="tp-bar" style:background="var(--accent)"></span>
                  <span class="tp-bar" style:background={line}></span>
                </span>
                <span class="tp-main">
                  <span class="tp-bar" style:background={ink} style:width="56%"></span>
                  <span class="tp-pill" style:background={surface} style:border-color={line}></span>
                </span>
              </span>
              <span class="theme-name">{theme.label}</span>
              <span class="theme-desc muted">{theme.description}</span>
            </button>
          {/each}
        </div>
      </div>
      <div class="setting-row">
        <span class="label" id="accent-label">Accent color</span>
        <div class="row swatches" role="radiogroup" aria-labelledby="accent-label">
          {#each ACCENTS as accent (accent.id)}
            <input type="radio" name="accent" class="swatch" style:--swatch={accent.swatch} value={accent.id}
              aria-label={accent.label} title={accent.label} checked={prefs.accent === accent.id}
              onchange={() => setAccent(accent.id)} />
          {/each}
        </div>
      </div>
      <div class="setting-row">
        <span class="label" id="corners-label">Corners</span>
        <div class="segmented" role="group" aria-labelledby="corners-label">
          {#each CORNERS as corner (corner.id)}
            <button class:active={prefs.corners === corner.id} aria-pressed={prefs.corners === corner.id}
              onclick={() => setCorners(corner.id)}>{corner.label}</button>
          {/each}
        </div>
      </div>
      <p class="muted small">
        System follows your OS theme. Themes, accent colors and corner styles are kept in PeriHub only and never written to your devices.
      </p>
    </section>

    <section class="panel-group">
      <h2>Startup</h2>
      {#if settings}
        <label class="row">
          <input type="checkbox" checked={settings.autostart}
            onchange={(e) => update({ autostart: e.currentTarget.checked }, e.currentTarget)} />
          Start PeriHub when I log in (hidden in the system tray)
        </label>
        <label class="row">
          <input type="checkbox" checked={settings.start_hidden}
            onchange={(e) => update({ start_hidden: e.currentTarget.checked }, e.currentTarget)} />
          Always start hidden
        </label>
      {/if}
      {#if settings?.no_tray_reason}
        <p class="notice">Close to tray is unavailable. {settings.no_tray_reason}</p>
      {:else}
        <p class="muted small">
          Closing the window keeps PeriHub in the tray to animate keyboard lighting and reapply colors when reconnected.
        </p>
      {/if}

      <hr class="sep" />

      <h2>Battery</h2>
      {#if settings}
        <label class="row">
          <input type="checkbox" checked={settings.battery.enabled}
            onchange={(e) => updateBattery({ enabled: e.currentTarget.checked }, e.currentTarget)} />
          Tell me when the battery of a wireless device is low
        </label>
        <label class="setting-row">
          <span class="label">Low below</span>
          <select value={settings.battery.low_percent} disabled={!settings.battery.enabled}
            onchange={(e) => updateBattery({ low_percent: Number(e.currentTarget.value) }, e.currentTarget)}>
            {#each lowLevels(settings.battery.low_percent) as level (level)}
              <option value={level}>{level}%</option>
            {/each}
          </select>
        </label>
        <label class="row">
          <input type="checkbox" checked={settings.battery.full} disabled={!settings.battery.enabled}
            onchange={(e) => updateBattery({ full: e.currentTarget.checked }, e.currentTarget)} />
          Also tell me when it is fully charged
        </label>
      {/if}
      <p class="muted small">
        One notification per low-battery cycle; tray icon shows wireless battery levels.
      </p>

      {#if settings?.package_manager === "Scoop"}
        <hr class="sep" />
        <h2>Updates</h2>
        <p class="small">PeriHub was installed with Scoop, which also updates it: <code>scoop update perihub</code>.</p>
      {:else if settings?.package_manager === "Microsoft Store"}
        <hr class="sep" />
        <h2>Updates</h2>
        <p class="small">PeriHub was installed from the Microsoft Store, which also updates it.</p>
      {:else if settings?.updates_supported}
        <hr class="sep" />
        <h2>Updates</h2>
        <label class="row">
          <input type="checkbox" checked={settings.check_updates}
            onchange={(e) => update({ check_updates: e.currentTarget.checked }, e.currentTarget)} />
          Look for a new version when PeriHub starts and once a day
        </label>
        <div class="row wrap">
          {#if updates.available}
            <span>PeriHub {updates.available.version} is available.</span>
            <button class="primary" disabled={updates.installing} onclick={installUpdate}>
              {updates.installing ? installingText(updates.progress) : "Update and restart"}
            </button>
          {:else}
            <button disabled={updates.checking} onclick={checkForUpdate}>
              {updates.checking ? "Checking…" : "Check now"}
            </button>
            {#if updates.checked}<span class="muted small">PeriHub {version} is the latest version.</span>{/if}
          {/if}
        </div>
        {#if updates.installing}<p class="muted small">{INSTALL_NOTE}</p>{/if}
        {#if updates.error}<div class="notice error" role="alert">{updates.error}</div>{/if}
        <p class="muted small">
          Updates are verified by signature before install and never touch your settings or devices' memory.
        </p>
      {/if}
    </section>
  </div>

  <div class="settings-col">
    <section class="panel-group">
      <h2>Read-only mode</h2>
      <label class="row">
        <input type="checkbox" checked={readOnly.on} disabled={switching}
          onchange={(e) => toggleReadOnly(e.currentTarget)} />
        Read-only mode: PeriHub reads your devices but sends them no changes
      </label>
      <p class="muted small">
        Use it to inspect a device without any risk. Saving, lighting, DPI previews, undo and app profiles pause until
        turned off. Software macros still run on your computer.
      </p>
      <details ontoggle={(e) => e.currentTarget.open && loadWrites()}>
        <summary class="small">Writes sent this session</summary>
        <div class="col writes">
          <p class="muted small">
            Every change PeriHub sent to a device since it started, and every one read-only mode refused. Kept in memory
            only, and added to test reports without the bytes.
          </p>
          {#if writes.length}
            <ol class="small">
              {#each writes as w, i (i)}
                <li>
                  <span class="muted">{writeTime(w.time)}</span> {w.device}: {w.kind}
                  <code>{w.data}</code>
                  <span class:refused={w.result !== "ok"}>{w.result}</span>
                </li>
              {/each}
            </ol>
          {:else}
            <p class="small">Nothing was sent to a device yet.</p>
          {/if}
          <div class="row">
            <button class="tiny" onclick={loadWrites}>Refresh</button>
            <button class="tiny" disabled={!writes.length} onclick={clearWrites}>Clear</button>
          </div>
        </div>
      </details>
    </section>

    <section class="panel-group">
      <h2>Devices</h2>
      <div class="small">
        {#each lines as line, i (i)}
          <div>{line}</div>
        {/each}
      </div>
      <SupportedDevices />
      <p class="small">Is your mouse or keyboard missing? <a href="#report">Send a report for it</a>.</p>
      <p class="muted small">
        Quit SteelSeries GG, Logitech G HUB and Logitech Gaming Software while using PeriHub: two programs talking to the same device get in each other's way.
      </p>

      <hr class="sep" />

      <h2>Problems &amp; logs</h2>
      <p class="small">
        If something does not work, open an issue on GitHub and attach <code>perihub.log</code>. It never records key presses or apps.
      </p>
      {#if settings}
        <div class="row wrap">
          <code class="small">{settings.log_dir}</code>
          <button onclick={() => api.openLogFolder().catch((e) => (error = errorText(e)))}>Open log folder</button>
        </div>
      {/if}
      {#if status.mouse}
        <p class="small">
          Testing a mouse? The report below has what the test form asks about it: no key presses, apps or log lines.
        </p>
        <TestReport mouse={status.mouse} />
      {/if}

      <hr class="sep" />

      <details>
        <summary class="small">Where settings are stored</summary>
        <ul class="small storage-list">
          <li><b>In the device</b>: a mouse keeps its DPI, polling, buttons, macros and lighting in its own memory, and the Apex keeps its key mapping. They work without PeriHub.</li>
          <li>
            <b>PeriHub's settings</b>: <code>config.json</code>
            {#if settings}<br /><code>{settings.config_dir}</code>{/if}
          </li>
          <li>
            <b>Backups</b>: before every write to a device, PeriHub saves what it is about to replace in the <code>backups</code> folder.
          </li>
          <li>
            <b>Log</b>: <code>perihub.log</code> (rotated at 1 MB).
          </li>
          <li>
            <b>Start with the system</b>:
            {#if status.sandboxed}
              Flatpak portal (<code>autostart-requested</code>).
            {:else if settings?.system.startsWith("windows")}
              <code>HKCU\Software\Microsoft\Windows\CurrentVersion\Run</code>.
            {:else}
              <code>~/.config/autostart</code>.
            {/if}
          </li>
          {#if !settings?.system.startsWith("windows")}
            <li>
              <b>Linux permissions</b>: udev rules in <code>/etc/udev/rules.d</code> (<code>70-perihub.rules</code>; optional <code>71</code>–<code>73</code> only when allowed).
            </li>
          {/if}
        </ul>
      </details>
    </section>

    <section class="panel-group">
      <h2>About</h2>
      <div class="row wrap about">
        <div class="col about-text">
          <strong>PeriHub {version}</strong>
          {#if settings?.build}<span class="small muted">Test build {settings.build}: its test reports say so.</span>{/if}
          <span class="small muted">Free and open source (MIT). Credits lists every project it builds on.</span>
        </div>
        <div class="row">
          {#if currentNotes && currentNotes.version === version}
            <button onclick={() => (showNotes = true)}>What's new</button>
          {/if}
          <button onclick={() => (showCredits = true)}>Credits</button>
        </div>
      </div>
    </section>
  </div>
</div>

{#if showNotes && currentNotes}
  <WhatsNewDialog notes={currentNotes} onclose={() => (showNotes = false)} />
{/if}

<!-- Loaded when first opened: most people never open the credits. -->
{#if showCredits}
  {#await import("../components/CreditsDialog.svelte") then { default: CreditsDialog }}
    <CreditsDialog onclose={() => (showCredits = false)} />
  {/await}
{/if}

<style>
  .settings-head {
    padding-bottom: 16px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 20px;
    align-items: flex-end;
    flex-wrap: wrap;
  }

  .tight {
    gap: 3px;
  }

  .settings-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(380px, 100%), 1fr));
    gap: 20px 28px;
    align-items: start;
  }

  .settings-col {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }

  .panel-group {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px 20px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .setting-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 16px;
  }

  .sep {
    border: none;
    border-top: 1px solid var(--line);
    margin: 6px 0 2px;
  }

  .storage-list {
    margin: 10px 0 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .about { justify-content: space-between; align-items: center; }
  .about-text { gap: 2px; flex: 1 1 220px; }

  .label {
    min-width: 110px;
  }

  .theme-block {
    gap: 8px;
  }

  .theme-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 10px;
  }

  .theme-card {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
    padding: 8px;
    background: var(--panel-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    text-align: left;
  }

  .theme-card:hover:not(:disabled) {
    border-color: var(--line-hover);
    background: var(--panel-3);
  }

  .theme-card.active {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .theme-preview {
    height: 44px;
    border-radius: calc(var(--radius-sm) - 2px);
    border: 1px solid transparent;
    display: grid;
    grid-template-columns: 28px 1fr;
    overflow: hidden;
  }

  .tp-side {
    padding: 5px;
    border-right: 1px solid transparent;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .tp-main {
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .tp-bar {
    height: 4px;
    border-radius: 2px;
    width: 72%;
    display: block;
  }

  .tp-pill {
    height: 10px;
    border-radius: 3px;
    border: 1px solid transparent;
    width: 85%;
    display: block;
  }

  .theme-name {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }

  .theme-desc {
    font-size: 12px;
    font-weight: 400;
  }

  .swatches {
    gap: 12px;
  }

  /* A round swatch of the accent; the ring says which one is in use, and the keyboard focus has its own. */
  .swatch {
    appearance: none;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--swatch);
    cursor: pointer;
    box-shadow: 0 0 0 1px var(--line-strong);
  }

  .swatch:checked {
    box-shadow: 0 0 0 2px var(--panel), 0 0 0 4px var(--text);
  }

  ul {
    margin: 0;
    padding-left: 18px;
    line-height: 1.7;
  }

  .writes {
    margin-top: 10px;
  }

  .writes ol {
    margin: 0;
    padding-left: 0;
    list-style: none;
    max-height: 260px;
    overflow: auto;
    line-height: 1.7;
  }

  .refused {
    color: var(--warn);
  }
</style>
