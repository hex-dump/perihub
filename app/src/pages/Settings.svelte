<script lang="ts">
    import { t } from "../lib/i18n/index.svelte";
  import { deviceLines } from "../lib/deviceLines";
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import WhatsNewDialog from "../components/WhatsNewDialog.svelte";
  import { currentNotes } from "../lib/whatsNew";
  import { api, errorText, type AppSettings, type BatteryAlerts, type DeviceStatus, type GithubStatus, type WriteEntry } from "../lib/api";
  import { githubErrorText } from "../lib/githubSend";
  import { readOnly, setReadOnly, writeTime } from "../lib/readOnly.svelte";
  import UpdateNotice from "../components/UpdateNotice.svelte";
  import { checkForUpdate, installUpdate, installNote, installingText, updates } from "../lib/updates.svelte";
  import Rail, { type RailItem } from "../components/Rail.svelte";
  import TestReport from "../components/TestReport.svelte";
  import SupportedDevices from "../components/SupportedDevices.svelte";
  import More from "../components/More.svelte";
  import { ACCENTS, CORNERS, LAYOUTS, THEMES } from "../lib/theme";
  import { prefs, setAccent, setCorners, setLanguage, setLayout, setTheme } from "../lib/prefs.svelte";
  import { LANGUAGES, type LanguageChoice } from "../lib/i18n/languages";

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
    loadGithub();
  }

  /** The GitHub sign-in used by Send to GitHub; null until known, or when this build cannot send. */
  let github = $state<GithubStatus | null>(null);
  let signingOut = $state(false);

  async function loadGithub() {
    try {
      github = await api.githubStatus();
    } catch {
      github = null;
    }
  }

  async function signOut() {
    signingOut = true;
    try {
      await api.githubSignOut();
      error = null;
    } catch (e) {
      error = githubErrorText(e);
    } finally {
      signingOut = false;
      await loadGithub();
    }
  }

  onMount(() => {
    getVersion().then((v) => (version = v));
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  });

  const uses = $derived(status.uses ?? { mouse: true, keyboard: true });

  async function use(kind: "mouse" | "keyboard", box: HTMLInputElement) {
    try {
      await api.setUses({ ...uses, [kind]: box.checked });
      error = null;
    } catch (e) {
      box.checked = uses[kind];
      error = errorText(e);
    }
  }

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

  let section = $state("appearance");
  const sections: RailItem[] = $derived([
    { id: "appearance", label: t("settings.page.appearance"), icon: "palette" },
    { id: "startup", label: t("settings.page.startup"), icon: "power" },
    { id: "readOnly", label: t("settings.page.readOnly"), icon: "lock" },
    { id: "devices", label: t("settings.page.devices"), icon: "mouse" },
    { id: "about", label: t("settings.page.about"), icon: "info", news: updates.available ? t("shell.nav.update") : undefined },
  ]);
</script>

<header class="page-head">
  <div class="col tight grow">
    <h1>{t("settings.page.title")}</h1>
    <span class="muted small">{t("settings.page.subtitle")}</span>
  </div>
  <button class="danger" onclick={() => api.quit()}>{t("settings.page.quit")}</button>
</header>

{#if error}<div class="notice error" role="alert">{error}</div>{/if}

<Rail label={t("settings.page.title")} items={sections} at={section} onpick={(id) => (section = id)}>
    <section class="panel-group" hidden={section !== "appearance"}>
      <h2>{t("settings.page.appearance")}</h2>
      <div class="col theme-block">
        <span class="label" id="theme-label">{t("settings.page.theme")}</span>
        <div class="theme-grid" role="group" aria-labelledby="theme-label">
          {#each THEMES as theme (theme.id)}
            {@const [bg, side, surface, line, ink] = theme.preview}
            <button
              class="theme-card"
              class:active={prefs.theme === theme.id}
              aria-pressed={prefs.theme === theme.id}
              aria-label={theme.label}
              title={theme.description}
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
            </button>
          {/each}
        </div>
      </div>
      <div class="setting-row">
        <span class="label" id="accent-label">{t("settings.page.accent")}</span>
        <div class="row swatches" role="radiogroup" aria-labelledby="accent-label">
          {#each ACCENTS as accent (accent.id)}
            <input type="radio" name="accent" class="swatch" style:--swatch={accent.swatch} value={accent.id}
              aria-label={accent.label} title={accent.label} checked={prefs.accent === accent.id}
              onchange={() => setAccent(accent.id)} />
          {/each}
        </div>
      </div>
      <!-- Each choice is drawn as it leaves the window: the one in use beside the other. -->
      {#snippet windowOf(layout: string, corners: string)}
        <span class="mini {layout} {corners}" aria-hidden="true">
          <span class="m-nav"><i></i><i></i><i></i></span>
          <span class="m-page"><b></b><b></b><em></em></span>
        </span>
      {/snippet}
      <div class="col theme-block">
        <span class="label" id="layout-label">{t("settings.page.layout")}</span>
        <div class="pair" role="group" aria-labelledby="layout-label">
          {#each LAYOUTS as layout (layout.id)}
            <button class="theme-card" class:active={prefs.layout === layout.id} aria-pressed={prefs.layout === layout.id}
              onclick={() => setLayout(layout.id)}>
              {@render windowOf(layout.id, prefs.corners)}
              <span class="theme-name">{layout.label}</span>
            </button>
          {/each}
        </div>
      </div>
      <div class="col theme-block">
        <span class="label" id="corners-label">{t("settings.page.corners")}</span>
        <div class="pair" role="group" aria-labelledby="corners-label">
          {#each CORNERS as corner (corner.id)}
            <button class="theme-card" class:active={prefs.corners === corner.id} aria-pressed={prefs.corners === corner.id}
              onclick={() => setCorners(corner.id)}>
              {@render windowOf(prefs.layout, corner.id)}
              <span class="theme-name">{corner.label}</span>
            </button>
          {/each}
        </div>
      </div>
      <label class="setting-row">
        <span class="label">{t("settings.page.language")}</span>
        <select value={prefs.language} onchange={(e) => void setLanguage(e.currentTarget.value as LanguageChoice)}>
          <option value="system">{t("settings.page.languageSystem")}</option>
          {#each LANGUAGES as language (language.code)}
            <option value={language.code}>{language.name}</option>
          {/each}
        </select>
      </label>
      <p class="muted small">
        {t("settings.page.appearanceNote")}
      </p>
    </section>

    <section class="panel-group" hidden={section !== "startup"}>
      <h2>{t("settings.page.startup")}</h2>
      {#if settings}
        <label class="setting-row switch-row">
          <span>{t("settings.page.autostart")}</span>
          <input type="checkbox" class="switch" checked={settings.autostart}
            onchange={(e) => update({ autostart: e.currentTarget.checked }, e.currentTarget)} />
        </label>
        <label class="setting-row switch-row">
          <span>{t("settings.page.startHidden")}</span>
          <input type="checkbox" class="switch" checked={settings.start_hidden}
            onchange={(e) => update({ start_hidden: e.currentTarget.checked }, e.currentTarget)} />
        </label>
      {/if}
      {#if settings?.no_tray_reason}
        <p class="notice">{t("settings.page.noTray", { reason: settings.no_tray_reason })}</p>
      {:else}
        <p class="muted small">
          {t("settings.page.trayNote")}
        </p>
      {/if}

      <hr class="sep" />

      <h2>{t("settings.page.battery")}</h2>
      {#if settings}
        <label class="setting-row switch-row">
          <span>{t("settings.page.batteryLow")}</span>
          <input type="checkbox" class="switch" checked={settings.battery.enabled}
            onchange={(e) => updateBattery({ enabled: e.currentTarget.checked }, e.currentTarget)} />
        </label>
        <label class="setting-row">
          <span class="label">{t("settings.page.lowBelow")}</span>
          <select value={settings.battery.low_percent} disabled={!settings.battery.enabled}
            onchange={(e) => updateBattery({ low_percent: Number(e.currentTarget.value) }, e.currentTarget)}>
            {#each lowLevels(settings.battery.low_percent) as level (level)}
              <option value={level}>{level}%</option>
            {/each}
          </select>
        </label>
        <label class="setting-row switch-row">
          <span>{t("settings.page.batteryFull")}</span>
          <input type="checkbox" class="switch" checked={settings.battery.full} disabled={!settings.battery.enabled}
            onchange={(e) => updateBattery({ full: e.currentTarget.checked }, e.currentTarget)} />
        </label>
      {/if}
      <p class="muted small">
        {t("settings.page.batteryNote")}
      </p>
    </section>
    <section class="panel-group" hidden={section !== "readOnly"}>
      <h2>{t("settings.page.readOnly")}</h2>
      <label class="setting-row switch-row">
        <span>{t("settings.page.readOnlyLabel")}</span>
        <input type="checkbox" class="switch" checked={readOnly.on} disabled={switching}
          onchange={(e) => toggleReadOnly(e.currentTarget)} />
      </label>
      <p class="muted small">
        {t("settings.page.readOnlyNote")}
      </p>
      <details ontoggle={(e) => e.currentTarget.open && loadWrites()}>
        <summary class="small">{t("settings.page.writes")}</summary>
        <div class="col writes">
          <p class="muted small">
            {t("settings.page.writesNote")}
          </p>
          {#if writes.length}
            <ol class="small">
              {#each writes as w, i (i)}
                <li>
                  <span class="muted">{writeTime(w.time)}</span> {w.device}: {w.kind}
                  <code>{w.data}</code>
                  <span class:refused={!w.result.startsWith("ok")}>{w.result}</span>
                </li>
              {/each}
            </ol>
          {:else}
            <p class="small">{t("settings.page.writesNone")}</p>
          {/if}
          <div class="row">
            <button class="tiny" onclick={loadWrites}>{t("settings.page.refresh")}</button>
            <button class="tiny" disabled={!writes.length} onclick={clearWrites}>{t("settings.page.clear")}</button>
          </div>
        </div>
      </details>
    </section>

    <section class="panel-group" hidden={section !== "devices"}>
      <h2>{t("settings.page.useWith")}</h2>
      {#each ["mouse", "keyboard"] as const as kind (kind)}
        <label class="setting-row switch-row">
          <span>{t(`devices.kind.${kind}`)}</span>
          <input type="checkbox" class="switch" checked={uses[kind]} onchange={(e) => use(kind, e.currentTarget)} />
        </label>
      {/each}
      <p class="muted small">{t("settings.page.useWithNote")}</p>

      <hr class="sep" />

      <h2>{t("settings.page.devices")}</h2>
      <div class="small">
        {#each lines as line, i (i)}
          <div>{line}</div>
        {/each}
      </div>
      <More label={t("shell.supported.title")}><SupportedDevices /></More>
      <p class="small">{t("settings.page.missing.a")}<a href="#report">{t("settings.page.missing.b")}</a>.</p>
      <p class="muted small">
        {t("settings.page.quitOthers")}
      </p>

      <hr class="sep" />

      <h2>{t("settings.page.problems")}</h2>
      <p class="small">
        {t("settings.page.issue.a")}<code>perihub.log</code>{t("settings.page.issue.b")}
      </p>
      {#if settings}
        <div class="row wrap">
          <code class="small">{settings.log_dir}</code>
          <button onclick={() => api.openLogFolder().catch((e) => (error = errorText(e)))}>{t("settings.page.openLogs")}</button>
        </div>
      {/if}
      {#if status.mouse}
        <p class="small">
          {t("settings.page.testingMouse")}
        </p>
        <TestReport mouse={status.mouse} />
      {/if}

      {#if github?.configured}
        <hr class="sep" />

        <h2>{t("settings.github.title")}</h2>
        <p class="small">
          {github.signed_in
            ? github.remembered
              ? t("settings.github.signedIn")
              : t("settings.github.signedInSession")
            : t("settings.github.signedOut")}
        </p>
        {#if github.signed_in}
          <button class="self-start" disabled={signingOut} onclick={signOut}>{t("settings.github.signOut")}</button>
        {/if}
        <p class="muted small">
          {t("settings.github.revoke.a")}<button class="link" onclick={() => api.githubOpen("applications").catch((e) => (error = githubErrorText(e)))}>github.com/settings/applications</button>{t("settings.github.revoke.b")}
        </p>
      {/if}

      <hr class="sep" />

      <details>
        <summary class="small">{t("settings.page.stored")}</summary>
        <ul class="small storage-list">
          <li><b>{t("settings.page.st.device")}</b>{t("settings.page.st.deviceText")}</li>
          <li>
            <b>{t("settings.page.st.settings")}</b>{t("settings.page.st.colon")} <code>config.json</code>
            {#if settings}<br /><code>{settings.config_dir}</code>{/if}
          </li>
          <li>
            <b>{t("settings.page.st.backups")}</b>{t("settings.page.st.backupsA")}<code>backups</code>{t("settings.page.st.backupsB")}
          </li>
          {#if github?.configured}
            <li><b>{t("settings.github.title")}</b>{t("settings.github.stored")}</li>
          {/if}
          <li>
            <b>{t("settings.page.st.log")}</b>{t("settings.page.st.colon")} <code>perihub.log</code>{t("settings.page.st.rotated")}
          </li>
          <li>
            <b>{t("settings.page.st.start")}</b>{t("settings.page.st.colon")}
            {#if status.sandboxed}
              {t("settings.page.st.flatpak")}<code>autostart-requested</code>).
            {:else if settings?.system.startsWith("windows")}
              <code>HKCU\Software\Microsoft\Windows\CurrentVersion\Run</code>.
            {:else}
              <code>~/.config/autostart</code>.
            {/if}
          </li>
          {#if !settings?.system.startsWith("windows")}
            <li>
              <b>{t("settings.page.st.linux")}</b>{t("settings.page.st.linuxA")}<code>/etc/udev/rules.d</code> (<code>70-perihub.rules</code>{t("settings.page.st.linuxB")}<code>71</code>–<code>73</code>{t("settings.page.st.linuxC")}).
            </li>
          {/if}
        </ul>
      </details>
    </section>

    <section class="panel-group" hidden={section !== "about"}>
      <h2>{t("settings.page.about")}</h2>
      <div class="row wrap about">
        <div class="col about-text">
          <strong>PeriHub {version}</strong>
          {#if settings?.build}<span class="small muted">{t("settings.page.testBuild", { build: settings.build })}</span>{/if}
          <span class="small muted">{t("settings.page.free")}</span>
        </div>
        <div class="row">
          {#if currentNotes && currentNotes.version === version}
            <button onclick={() => (showNotes = true)}>{t("settings.page.whatsNew")}</button>
          {/if}
          <button onclick={() => (showCredits = true)}>{t("settings.page.credits")}</button>
        </div>
      </div>

      {#if settings?.package_manager === "Scoop"}
        <hr class="sep" />
        <h2>{t("settings.page.updates")}</h2>
        <p class="small">{t("settings.page.scoop")}<code>scoop update perihub</code>.</p>
      {:else if settings?.package_manager === "Microsoft Store"}
        <hr class="sep" />
        <h2>{t("settings.page.updates")}</h2>
        <p class="small">{t("settings.page.microsoftStore")}</p>
      {:else if settings?.updates_supported || settings?.update_notice}
        <hr class="sep" />
        <h2>{t("settings.page.updates")}</h2>
        <label class="setting-row switch-row">
          <span>{t("settings.page.checkUpdates")}</span>
          <input type="checkbox" class="switch" checked={settings.check_updates}
            onchange={(e) => update({ check_updates: e.currentTarget.checked }, e.currentTarget)} />
        </label>
        <div class="row wrap">
          {#if updates.available}
            <span>{t("settings.page.available", { version: updates.available.version })}</span>
            {#if settings.updates_supported}
              <button class="primary" disabled={updates.installing} onclick={installUpdate}>
                {updates.installing ? installingText(updates.progress) : t("settings.page.updateRestart")}
              </button>
            {/if}
          {:else}
            <button disabled={updates.checking} onclick={checkForUpdate}>
              {updates.checking ? t("settings.page.checking") : t("settings.page.checkNow")}
            </button>
            {#if updates.checked}<span class="muted small">{t("settings.page.latest", { version })}</span>{/if}
          {/if}
        </div>
        {#if updates.installing}<p class="muted small">{installNote()}</p>{/if}
        {#if updates.error}<div class="notice error" role="alert">{updates.error}</div>{/if}
        {#if !settings.updates_supported && updates.available?.notice}
          <UpdateNotice info={updates.available} />
        {/if}
        <p class="muted small">
          {settings.updates_supported ? t("settings.page.updatesNote") : t("settings.page.noticeOnly")}
        </p>
      {/if}
    </section>
</Rail>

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
  .tight {
    gap: 3px;
  }

  .panel-group {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 760px;
    padding: 24px;
    background: var(--panel);
    border-radius: 14px;
  }
  .panel-group[hidden] { display: none; }

  .switch-row { flex-wrap: nowrap; min-height: 32px; }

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

  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 10px; }
  .mini { --r: 9px; display: grid; height: 84px; overflow: hidden; background: var(--bg); border: 1px solid var(--line-strong); border-radius: var(--r); }
  .mini.sharp { --r: 0; }
  .mini.sidebar { grid-template-columns: 26% 1fr; }
  .mini.topbar { grid-template-rows: 22px 1fr; }
  .m-nav { display: flex; gap: 6px; padding: 8px; background: var(--sidebar); border: 0 solid var(--line); }
  .sidebar .m-nav { flex-direction: column; border-right-width: 1px; }
  .topbar .m-nav { align-items: center; border-bottom-width: 1px; }
  .m-nav i { flex: none; width: 24px; height: 5px; background: var(--line-strong); border-radius: calc(var(--r) / 3); }
  .sidebar .m-nav i { width: 100%; height: 9px; }
  .m-nav i:first-child { background: var(--accent); }
  .m-page { display: grid; grid-template: 1fr 14px / 1fr 1fr; gap: 6px; padding: 8px; }
  .m-page b { background: var(--panel-3); border: 1px solid var(--line-strong); border-radius: var(--r); }
  .m-page em { grid-column: 2; background: var(--accent); border-radius: calc(var(--r) * .7); }

  .theme-name {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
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

  .link {
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    color: var(--accent-2, var(--accent));
    text-decoration: underline;
    cursor: pointer;
  }

  .self-start {
    align-self: flex-start;
  }

  .refused {
    color: var(--warn);
  }

  .panel-group { scroll-margin-top: 12px; }
  .panel-group:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
</style>
