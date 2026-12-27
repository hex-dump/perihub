<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { copyText } from "../lib/clipboard";
  import { api, debounce, errorText, type AppProfiles, type DeviceStatus, type AppKind, type InstalledGame, type ProfilesInfo } from "../lib/api";
    import { t } from "../lib/i18n/index.svelte";
  import { logitechMouseKey, profileName } from "../lib/profileNames.svelte";

  interface Props {
    status: DeviceStatus;
  }

  let { status }: Props = $props();
  let info = $state<ProfilesInfo | null>(null);
  let profiles = $state<AppProfiles>({ enabled: false, rules: [] });
  let focused = $state<string | null>(null);
  let error = $state<string | null>(null);
  let settingUp = $state(false);
  let setupMessage = $state<string | null>(null);
  let copied = $state(false);
  let games = $state<InstalledGame[] | null>(null);
  let pickingGame = $state(false);
  let gameSearch = $state("");
  let gameMessage = $state<string | null>(null);

  let icons = $state<Record<string, string>>({});
  /** The rule whose app is being typed: the others show their icon in its place. */
  let editing = $state<number | null>(null);

  const loadGames = () => api.installedApps().then((found) => (games = found));

  /** What to ask the icon of an installed program by. */
  const iconOf = (game: InstalledGame) => game.exe ?? game.app;

  /** The icon and the game's name are only a help: without an icon, the field with the app stays. */
  function loadIcons(apps: string[]) {
    const wanted = apps.filter((a) => a.trim() && !icons[a]);
    if (!wanted.length) return;
    api.appIcons(wanted).then((found) => Object.assign(icons, found), () => {});
    if (!games) loadGames().catch(() => {});
  }

  /** The name of the game, or of the program when no game or more than one has it. */
  function appName(app: string) {
    const found = (games ?? []).filter((g) => g.app.toLowerCase() === app.toLowerCase());
    return found.length === 1 ? found[0].name : app;
  }

  /** The field that takes the place of an icon is ready to type in. */
  function edit(node: HTMLInputElement) {
    if (untrack(() => editing) === null) return;
    node.focus();
    node.select();
  }

  /** PeriHub's own window: never a useful rule. */
  const SELF = ["perihub", "perihub.exe"];

  const save = debounce((p: AppProfiles) => {
    api.setProfiles(p).then(() => (error = null), (e) => (error = errorText(e)));
  }, 400);

  function changed() {
    save($state.snapshot(profiles));
  }

  function load() {
    return api.profiles().then((i) => {
      info = i;
      profiles = i.profiles;
      focused = i.focused;
      loadIcons(i.profiles.rules.map((r) => r.app));
    }, (e) => (error = errorText(e)));
  }

  /** E.g. on GNOME: installs and enables PeriHub's Shell extension. */
  async function setUp() {
    settingUp = true;
    error = null;
    try {
      setupMessage = await api.setupFocus();
      await load();
    } catch (e) {
      error = errorText(e);
    } finally {
      settingUp = false;
    }
  }

  async function copyCommand(command: string) {
    try {
      await copyText(command);
      error = null;
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      error = t("settings.appProfiles.copyFailed");
    }
  }

  onMount(() => {
    load();
    const unlisten = api.onFocus((app) => {
      focused = app;
      if (info && app && !SELF.includes(app)) info.recent = [app, ...info.recent.filter((a) => a !== app)].slice(0, 12);
    });
    return () => {
      // An edit made just before leaving the page is saved too.
      save.flush();
      unlisten.then((fn) => fn());
    };
  });

  const recentApps = $derived((info?.recent ?? []).filter((a) => !SELF.includes(a)));
  const mouse = $derived(status.mouse);
  const mouseKey = $derived(mouse && typeof mouse.product_id === "number" ? logitechMouseKey(mouse.product_id) : "");
  /** A tested memory format, through any connection: over Bluetooth too, where the core only calls it tested when it
   * changes the mouse (issue #43). */
  const mouseControllable = $derived(!!mouse && mouse.verified);
  const mouseProfiles = $derived(mouseControllable ? mouse!.onboard.profile_count : 0);
  const profileEnabled = (n: number) => mouse?.enabled_profiles?.[n - 1] ?? true;
  const usesDisabledProfile = $derived(
    mouseControllable && profiles.rules.some((r) => r.mouse_profile !== null && !profileEnabled(r.mouse_profile)),
  );

  function addRule() {
    const used = new Set(profiles.rules.map((r) => r.app.toLowerCase()));
    const app = recentApps.find((a) => !used.has(a)) ?? "";
    profiles.rules.push({ app, lighting: null, mouse_profile: null });
    loadIcons([app]);
    changed();
  }

  async function openGames() {
    pickingGame = !pickingGame;
    gameMessage = null;
    if (!pickingGame) return;
    try {
      loadIcons((games ?? (await loadGames())).map(iconOf));
    } catch (e) {
      error = errorText(e);
      pickingGame = false;
    }
  }

  function addGame(game: InstalledGame) {
    if (profiles.rules.some((r) => r.app.toLowerCase() === game.app.toLowerCase())) {
      gameMessage = t("settings.appProfiles.exists", { app: game.app });
      return;
    }
    profiles.rules.push({ app: game.app, lighting: null, mouse_profile: null });
    changed();
    gameMessage = game.certain
            ? t("settings.appProfiles.added", { name: game.name })
      : t("settings.appProfiles.addedGuess", { name: game.name });
  }

    function profileLabel(n: number, customName: string): string {
    const base = customName ? t("settings.appProfiles.profileNamed", { n, name: customName }) : t("settings.appProfiles.profile", { n });
    return profileEnabled(n) ? base : t("settings.appProfiles.profileDisabled", { profile: base });
  }

  function removeRule(i: number) {
    profiles.rules.splice(i, 1);
    editing = null;
    changed();
  }

  const shownGames = $derived.by(() => {
    const q = gameSearch.trim().toLowerCase();
    return (games ?? []).filter((g) => !q || g.name.toLowerCase().includes(q) || g.app.toLowerCase().includes(q));
  });

  const KINDS: Record<AppKind, string> = $derived({
    game: t("settings.appProfiles.kind.game"),
    office: t("settings.appProfiles.kind.office"),
    design: t("settings.appProfiles.kind.design"),
    code: t("settings.appProfiles.kind.code"),
    internet: t("settings.appProfiles.kind.internet"),
    other: t("settings.appProfiles.kind.rest"),
  });

  const value = (e: Event) => (e.target as HTMLInputElement | HTMLSelectElement).value;
</script>

<header class="page-head">
  <h1>{t("settings.appProfiles.title")}</h1>
</header>

<p class="lead">
  {t("settings.appProfiles.lead")}
</p>

<div class="col gap">

  {#if error}<div class="notice error" role="alert">{error}</div>{/if}

  {#if info}
    {#if setupMessage}<div class="notice info">{setupMessage}</div>{/if}
    {#if info.support.kind === "unsupported"}
      {#if !setupMessage}<div class="notice info">{info.support.reason}</div>{/if}
    {:else if info.support.kind === "setup"}
      <div class="card col">
        <p>{info.support.reason}</p>
        <div class="row">
          <button onclick={setUp} disabled={settingUp}>{info.support.action}</button>
        </div>
      </div>
    {:else if info.support.kind === "host_command"}
      {@const command = info.support.command}
      <div class="card col">
        <p>{info.support.reason}</p>
        <code class="command">{command}</code>
        <div class="row">
          <button onclick={() => copyCommand(command)}>{copied ? t("settings.testReport.copied") : t("settings.appProfiles.copyCommand")}</button>
        </div>
      </div>
    {:else}
      <div class="card col">
        <label class="row">
          <input type="checkbox" bind:checked={profiles.enabled} onchange={changed} />
          {t("settings.appProfiles.switch")}
        </label>
        <span class="small muted">
          {t("settings.appProfiles.focus.a")}<code>{focused ?? t("settings.appProfiles.none")}</code>
          {info.support.desktop === "Windows" ? t("settings.appProfiles.exeName") : t("settings.appProfiles.windowClass")}
        </span>
      </div>

      <div class="card col">
        <h2>{t("settings.appProfiles.rules")}</h2>
        {#if profiles.rules.length}
          <div class="rules">
            <span class="small muted">{t("settings.appProfiles.colApp")}</span>
            <span class="small muted">{t("settings.appProfiles.colLighting")}</span>
            <span class="small muted">{t("settings.appProfiles.colMouse")}</span>
            <span></span>
            {#each profiles.rules as rule, i (i)}
              {#if icons[rule.app] && editing !== i}
                {@const name = appName(rule.app)}
                <button class="ghost app" title={rule.app} aria-label={`${t("settings.appProfiles.appOrGame")}: ${name}`} onclick={() => (editing = i)}>
                  <img src={icons[rule.app]} alt="" />
                  <span>{name}</span>
                </button>
              {:else}
              <input {@attach edit} onfocus={() => (editing = i)} onblur={() => { editing = null; loadIcons([rule.app]); }}
                list="recent-apps" aria-label={t("settings.appProfiles.appOrGame")} placeholder={info.support.desktop === "Windows" ? "game.exe" : t("settings.appProfiles.windowClass2")}
                value={rule.app} oninput={(e) => { rule.app = value(e); changed(); }} />
              {/if}
              <select value={rule.lighting ?? ""} onchange={(e) => { rule.lighting = value(e) || null; changed(); }}>
                <option value="">{t("settings.appProfiles.dontChange")}</option>
                {#each info.presets as name (name)}
                  <option value={name}>{name}</option>
                {/each}
              </select>
              <select value={rule.mouse_profile === null ? "" : String(rule.mouse_profile)} disabled={!mouseProfiles}
                onchange={(e) => { rule.mouse_profile = value(e) ? Number(value(e)) : null; changed(); }}>
                <option value="">{t("settings.appProfiles.dontChange")}</option>
                {#each Array.from({ length: mouseProfiles }, (_, n) => n + 1) as n (n)}
                  {@const customName = mouseKey ? profileName(mouseKey, n) : ""}
                  <option value={String(n)} disabled={!profileEnabled(n)}>
                    {profileLabel(n, customName)}
                  </option>
                {/each}
              </select>
              <button class="ghost" aria-label={t("settings.appProfiles.removeRule")} title={t("settings.appProfiles.remove")} onclick={() => removeRule(i)}>×</button>
            {/each}
          </div>
          <datalist id="recent-apps">
            {#each recentApps as app (app)}<option value={app}></option>{/each}
          </datalist>
        {:else}
          <p class="empty">{t("settings.appProfiles.noRules")}</p>
        {/if}
        <div class="row">
          <button onclick={addRule}>{t("settings.appProfiles.addRule")}</button>
          <button onclick={openGames}>{t("settings.appProfiles.addApp")}</button>
          <span class="small muted">{t("settings.appProfiles.newRule")}</span>
        </div>
        {#if pickingGame}
          <div class="col games">
            <input type="search" placeholder={t("settings.appProfiles.search")} aria-label={t("settings.appProfiles.search")} bind:value={gameSearch} />
            {#if gameMessage}<div class="notice info">{gameMessage}</div>{/if}
            {#if !games}
              <p class="loading">{t("settings.appProfiles.looking")}</p>
            {:else if !games.length}
              <p class="muted small">{t("settings.appProfiles.noGames")}</p>
            {:else if !shownGames.length}
              <p class="muted small">{t("settings.appProfiles.noMatch")}</p>
            {:else}
              <ul class="game-list">
                {#each shownGames as game (game)}
                  <li>
                    <button class="ghost game" onclick={() => addGame(game)}>
                      <span class="game-name">
                        {#if icons[iconOf(game)]}<img src={icons[iconOf(game)]} alt="" />{:else}<span class="no-icon"></span>{/if}
                        {game.name}
                      </span>
                      <span class="small muted">{game.launcher || KINDS[game.kind]} · <code>{game.app}</code>{game.certain ? "" : t("settings.appProfiles.notSure")}</span>
                    </button>
                    {#if game.note}<span class="small muted">{game.note}</span>{/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}
        {#if !info.presets.length}
          <p class="muted small">{t("settings.appProfiles.needPreset")}</p>
        {/if}
        {#if usesDisabledProfile}
          <p class="muted small">
            {t("settings.appProfiles.disabledSkipped")}
          </p>
        {/if}
        {#if mouse && !mouseControllable}
          <p class="muted small">
            {#if mouse.bluetooth !== null}
              {t("settings.appProfiles.bluetooth", { model: mouse.model })}
            {:else}
              {t("settings.appProfiles.untested", { model: mouse.model })}
            {/if}
          </p>
        {/if}
      </div>
    {/if}
  {:else if !error}
    <p class="loading">{t("settings.appProfiles.reading")}</p>
  {/if}
</div>

<style>
  .gap {
    gap: 16px;
  }

  .rules {
    display: grid;
    grid-template-columns: minmax(160px, 1.4fr) 1fr 1fr auto;
    gap: 8px;
    align-items: center;
  }

  code {
    color: var(--text);
  }

  .game-list {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 280px;
    overflow-y: auto;
  }

  .app {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 4px;
    text-align: left;
  }

  .app span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .app img {
    width: 40px;
    height: 40px;
    flex: none;
  }

  .game-name {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .game-name img,
  .no-icon {
    width: 24px;
    height: 24px;
    flex: none;
  }

  .game {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    text-align: left;
  }

  .command {
    user-select: all;
    overflow-wrap: anywhere;
  }
</style>
