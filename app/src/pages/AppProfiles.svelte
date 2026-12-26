<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import Back from "../components/Back.svelte";
  import Icon from "../components/Icon.svelte";
  import Menu from "../components/Menu.svelte";
  import { appList, saveAppList } from "../lib/appList.svelte";
  import { copyText } from "../lib/clipboard";
  import RemoveDialog from "../components/RemoveDialog.svelte";
  import { trapFocus } from "../lib/focusTrap";
  import { iconPicture } from "../lib/iconPicture";
  import { api, debounce, errorText, type AppKind, type AppProfiles, type AppRule, type DeviceStatus, type IconChange, type InstalledGame, type MouseProfile, type MouseState, type ProfilesInfo } from "../lib/api";
  import { currentLanguage, t } from "../lib/i18n/index.svelte";
  import { logitechMouseKey, profileName } from "../lib/profileNames.svelte";

  interface Props {
    status: DeviceStatus;
    /** Opens the page of the mouse on one of its profiles. */
    onslot?: (n: number, app?: string) => void;
    /** Opened from the page of the mouse: only to choose an app, which gets a profile and goes back there. */
    choosing?: boolean;
  }

  let { status, onslot, choosing = false }: Props = $props();
  let info = $state<ProfilesInfo | null>(null);
  let profiles = $state<AppProfiles>({ enabled: false, rules: [] });
  let focused = $state<string | null>(null);
  let error = $state<string | null>(null);
  let settingUp = $state(false);
  let setupMessage = $state<string | null>(null);
  let copied = $state(false);
  /** What is installed here; null while it is being looked for. */
  let found = $state<InstalledGame[] | null>(null);
  const idOf = (a: InstalledGame) => a.launcher + a.app + a.name;
  /** The same with what the user changed; `id` stays the one of what was found. */
  const apps = $derived(found?.map((a) => {
    const now = { ...a, ...appList.edits[idOf(a)], id: idOf(a) };
    return { ...now, kind: appList.kinds[now.app.toLowerCase()] ?? now.kind };
  }));
  type Listed = NonNullable<typeof apps>[number];
  let icons = $state<Record<string, string>>({});
  /** The category on screen, once one is chosen. "hidden" is what was taken off the list. */
  let tab = $state<AppKind | "hidden" | null>(null);
  let search = $state("");
  /** What the dialog is about: a rule, an app without one, or the desktop. Nothing while it is closed. */
  let picked = $state<{ rule: number } | { id: string } | "desktop" | null>(null);
  /** The mouse has no profile left for the app in the dialog: which one to take over is asked. */
  let full = $state(false);
  /** The programs open now, while another program is being chosen. */
  let openNow = $state<InstalledGame[] | null>(null);
  /** What changing the icon did on the Windows desktop. */
  let iconChange = $state<IconChange | null>(null);
  /** The programs used lately, as Windows knows them. */
  let seen = $state<InstalledGame[]>([]);

  const KINDS: Record<AppKind, string> = $derived({
    game: t("settings.appProfiles.kind.game"),
    office: t("settings.appProfiles.kind.office"),
    design: t("settings.appProfiles.kind.design"),
    code: t("settings.appProfiles.kind.code"),
    internet: t("settings.appProfiles.kind.internet"),
    other: t("settings.appProfiles.kind.rest"),
  });
  const ORDER: AppKind[] = ["game", "office", "design", "code", "internet", "other"];

  /** An icon is only a help: without one, the name is enough. */
  function loadIcons(wanted: string[]) {
    const missing = wanted.filter((a) => a.trim() && !icons[a]);
    if (missing.length) api.appIcons(missing).then((found) => Object.assign(icons, found), () => {});
  }

  /** PeriHub's own window and the Windows desktop: never a useful rule. */
  const isSelf = (app: string) => /^(perihub.*|explorer\.exe)$/i.test(app);

  const save = debounce((p: AppProfiles) => {
    api.setProfiles(p).then(() => (error = null), (e) => (error = errorText(e)));
  }, 400);

  function changed() {
    if (profiles.pinned && !pinnedRule) profiles.pinned = null;
    save($state.snapshot(profiles));
  }

  function load() {
    return api.profiles().then((i) => {
      info = i;
      profiles = i.profiles;
      focused = i.focused;
      if (i.support.kind !== "supported") return;
      loadIcons(i.profiles.rules.map((r) => r.app));
      look();
    }, (e) => (error = errorText(e)));
  }

  function look() {
    found = null;
    return api.installedApps([...appList.programs, ...appList.folders]).then((all) => {
      found = all.filter((a) => !isSelf(a.app));
      loadIcons(found.map((a) => a.app));
    }, () => (found = []));
  }

  async function scan() {
    try {
      const folder = await api.chooseFolder();
      if (!folder) return;
      if (!appList.folders.includes(folder)) appList.folders.push(folder);
      saveAppList();
      await look();
    } catch (e) {
      error = errorText(e);
    }
  }

  function forget(folder: string) {
    appList.folders = appList.folders.filter((f) => f !== folder);
    saveAppList();
    look();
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
      // Back from a game: whether its profile was used shows at once.
      if (app && isSelf(app)) api.profiles().then((i) => info && (info.activated = i.activated), () => {});
      if (info && app && !isSelf(app)) info.recent = [app, ...info.recent.filter((a) => a !== app)].slice(0, 12);
    });
    return () => {
      // An edit made just before leaving the page is saved too.
      save.flush();
      unlisten.then((fn) => fn());
    };
  });

  const recentApps = $derived((info?.recent ?? []).filter((a) => !isSelf(a)));
  const mouse = $derived(status.mouse);
  const mouseKey = $derived(mouse && typeof mouse.product_id === "number" ? logitechMouseKey(mouse.product_id) : "");
  /** A tested memory format, through any connection: over Bluetooth too, where the core only calls it tested when it
   * changes the mouse (issue #43). */
  const mouseControllable = $derived(!!mouse && mouse.verified);
  const mouseProfiles = $derived(mouseControllable ? mouse!.onboard.profile_count : 0);
  const profileEnabled = (n: number) => slots.find((p) => p.number === n)?.enabled ?? mouse?.enabled_profiles?.[n - 1] ?? true;
  let slots = $state<MouseProfile[]>([]);
  let active = $state<number | null>(null);
  const read = (m: MouseState) => { slots = m.profiles; active = m.active_profile; };
  $effect(() => {
    if (mouseKey && mouseProfiles) api.mouseState().then(read, () => (slots = []));
  });
  const usesDisabledProfile = $derived(
    mouseControllable && [profiles.other_mouse_profile, ...profiles.rules.map((r) => r.mouse_profile)].some((n) => n && !profileEnabled(n)),
  );

  const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();
  const ruleOf = (app: string) => profiles.rules.findIndex((r) => same(r.app, app));

  /** The installed app of a rule, unless two share its program. */
  function installed(app: string) {
    const found = (apps ?? []).filter((a) => same(a.app, app));
    return found.length === 1 ? found[0] : undefined;
  }
  /** The rule whose profile stays on. */
  const pinnedRule = $derived(profiles.rules.find((r) => !!profiles.pinned && same(r.app, profiles.pinned) && !!r.mouse_profile));
  const nameOf = (rule: AppRule) => rule.name || installed(rule.app)?.name || rule.app || t("settings.appProfiles.appOrGame");
  const kindOf = (rule: AppRule): AppKind => rule.kind ?? installed(rule.app)?.kind ?? "other";

  const byName = (a: InstalledGame, b: InstalledGame) => a.name.localeCompare(b.name);
  const withoutRule = $derived((apps ?? []).filter((a) => ruleOf(a.app) < 0).sort(byName));
  const isHidden = (a: InstalledGame) => !!appList.hidden[a.app.toLowerCase()];
  const free = $derived(withoutRule.filter((a) => !isHidden(a)));
  const hiddenApps = $derived(withoutRule.filter(isHidden));
  /** The apps with a rule are with the others while one is being chosen. */
  const given = $derived(choosing ? profiles.rules : []);
  const countOf = (k: AppKind) => free.filter((a) => a.kind === k).length + given.filter((r) => kindOf(r) === k).length;
  const kinds = $derived(ORDER.filter(countOf));
  const at = $derived(tab === "hidden" ? (hiddenApps.length ? tab : kinds[0]) : tab && kinds.includes(tab) ? tab : kinds[0]);
  const query = $derived(search.trim().toLowerCase());
  const matches = (name: string, app: string) => name.toLowerCase().includes(query) || app.toLowerCase().includes(query);
  /** A search looks in every category. */
  const shown = $derived(query ? free.filter((a) => matches(a.name, a.app)) : at === "hidden" ? hiddenApps : free.filter((a) => a.kind === at));
  const shownGiven = $derived(given.filter((r) => (query ? matches(nameOf(r), r.app) : at === kindOf(r))));
  /** Used lately, and in no list: the way to add an app that nothing here finds. */
  const unlisted = $derived(recentApps.filter((a) => ruleOf(a) < 0 && !withoutRule.some((w) => same(w.app, a))).slice(0, 3));

  $effect(() => {
    const wanted = unlisted;
    if (wanted.length) untrack(() => { loadIcons(wanted); api.appsSeen(wanted).then((all) => (seen = all), () => {}); });
  });

  const rule = $derived(picked && typeof picked === "object" && "rule" in picked ? profiles.rules[picked.rule] : undefined);
  const app = $derived.by(() => {
    const id = picked && typeof picked === "object" && "id" in picked ? picked.id : null;
    return id === null ? undefined : withoutRule.find((a) => a.id === id);
  });
  const title = $derived(rule ? nameOf(rule) : (app?.name ?? t("settings.appProfiles.outside")));
  const slot = $derived(rule ? rule.mouse_profile : app ? null : profiles.other_mouse_profile);

  /** The other apps on the profile of this one. */
  const sharing = $derived(rule?.mouse_profile ? profiles.rules.filter((r) => r !== rule && r.mouse_profile === rule.mouse_profile) : []);
  /** The profile of the mouse outside these apps. Not known: its first one, which is the one mice start on. */
  const desktopSlot = $derived(profiles.other_mouse_profile ?? active ?? 1);
  const usedAt = $derived(rule && info?.activated?.[rule.app.trim().toLowerCase()]);

  // What was asked in the dialog is over once it is about something else.
  const about = $derived(rule?.app ?? app?.id ?? picked);
  $effect(() => {
    void about;
    full = false;
    openNow = null;
  });
  $effect(() => {
    if (!picked) iconChange = null;
  });

  function hide(a: InstalledGame, hidden: boolean) {
    if (hidden) appList.hidden[a.app.toLowerCase()] = true;
    else delete appList.hidden[a.app.toLowerCase()];
    saveAppList();
    if (hidden) picked = null;
  }

  /** What is typed is kept when its field loses the focus. */
  function close() {
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    picked = null;
  }

  /** What a rule keeps of an installed app. */
  const keep = (a: InstalledGame) => ({ app: a.app, name: a.name, kind: a.kind, path: a.exe ?? undefined, folder: a.folder ?? undefined });

  /** The rule of an app, made if it has none, and shown in the dialog. */
  function ruleFor(program: string, from?: InstalledGame): AppRule {
    let i = ruleOf(program);
    if (i < 0) i = profiles.rules.push({ ...(from ? keep(from) : { app: program }), lighting: null, mouse_profile: null }) - 1;
    loadIcons([program]);
    picked = { rule: i };
    return profiles.rules[i];
  }

  function setMouse(n: number) {
    full = false;
    (rule ?? ruleFor(app!.app, app!)).mouse_profile = n;
    changed();
  }

  /** Takes the mouse profile from a rule. An app of the list with nothing left to do goes back to it, as the user
   * named it, and is returned. */
  function letGo(r: AppRule) {
    r.mouse_profile = null;
    const back = installed(r.app);
    if (r.lighting || !back) return;
    const { name, kind } = r;
    profiles.rules.splice(profiles.rules.indexOf(r), 1);
    if (name) edit(back, { name });
    if (kind) {
      appList.kinds[r.app.trim().toLowerCase()] = kind;
      saveAppList();
    }
    return back;
  }

  /** Changes the rules of other apps: the one in the dialog may be at another place afterwards. */
  function changeOthers(act: () => void) {
    const mine = rule;
    act();
    if (mine) picked = { rule: profiles.rules.indexOf(mine) };
    changed();
  }

  /** A profile no other app has: the one the user named after this app first, one turned on before one that is off. */
  function own() {
    const taken = [desktopSlot, ...profiles.rules.map((r) => r.mouse_profile)];
    const left = Array.from({ length: mouseProfiles }, (_, i) => i + 1).filter((n) => !taken.includes(n));
    const named = suggested(title, rule ? kindOf(rule) : app!.kind);
    const n = left.find((n) => n === named) ?? left.find(profileEnabled) ?? left[0];
    if (n) setMouse(n);
    else full = true;
  }

  /** Gives the profile of these apps to the one in the dialog. */
  function takeOver(n: number) {
    const before = profiles.rules.filter((r) => r.mouse_profile === n);
    setMouse(n);
    changeOthers(() => before.forEach(letGo));
    if (profileEnabled(n)) configure(n);
  }

  function share(id: string) {
    const other = free.find((a) => a.id === id);
    if (other && rule) changeOthers(() => profiles.rules.push({ ...keep(other), lighting: null, mouse_profile: rule.mouse_profile }));
  }

  function pin(on: boolean) {
    profiles.pinned = on && rule ? rule.app : null;
    changed();
  }

  /** To the page of the mouse, which reads the rules: they are saved first. */
  async function configure(n: number, program = rule?.app) {
    try {
      save.cancel();
      await api.setProfiles($state.snapshot(profiles));
      close();
      onslot?.(n, program);
    } catch (e) {
      error = errorText(e);
    }
  }

  /** To the profile of an app, or to a new one. The dialog only stays, or opens, when something has to be
   * answered: which profile to take over, or to turn on the one that is off. */
  async function give(to: typeof picked) {
    picked = to;
    // What the dialog asked about another app is cleared first.
    await tick();
    if (!slot) own();
    if (slot && profileEnabled(slot)) await configure(slot);
  }

  async function turnOn(n: number) {
    try {
      read(await api.setProfileEnabled(n, true));
      error = null;
      if (choosing) await configure(n);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function setIcon(picture: Blob | null) {
    const program = rule?.app ?? app?.app;
    if (!program) return;
    const names = [title, ...(found ?? []).filter((a) => (app ? idOf(a) === app.id : same(a.app, program))).map((a) => a.name)];
    try {
      const change = await api.setAppIcon(program, (rule ? rule.path : app?.exe) ?? null, names, picture && (await iconPicture(picture)));
      const icon = (await api.appIcons([program]))[program];
      if (icon) icons[program] = icon;
      else delete icons[program];
      const key = program.trim().toLowerCase();
      if (info) info.custom_icons = [...(info.custom_icons ?? []).filter((a) => a !== key), ...(picture ? [key] : [])];
      iconChange = change;
      error = null;
    } catch (e) {
      error = errorText(e);
    }
  }

  function edit(a: Listed, change: (typeof appList.edits)[string]) {
    appList.edits[a.id] = { ...appList.edits[a.id], ...change };
    saveAppList();
  }

  function setName(name: string) {
    if (app) return edit(app, { name });
    if (!rule) return;
    rule.name = name;
    changed();
  }

  /** Another program, typed: its file is not known. */
  function setProgram(program: string) {
    if (app && program.trim()) edit(app, { app: program, exe: null, folder: null });
    if (rule) replace(rule, { app: program, path: undefined, folder: undefined });
    loadIcons([program]);
  }

  /** Another program for a rule; what stays on follows it. */
  function replace(r: AppRule, change: Pick<AppRule, "app" | "path" | "folder">) {
    if (r === pinnedRule) profiles.pinned = change.app;
    Object.assign(r, change);
    changed();
  }

  function setLighting(preset: string | null) {
    const target = rule ?? (app && ruleFor(app.app, app));
    if (!target) return;
    target.lighting = preset;
    changed();
  }

  function setKind(to: AppKind) {
    if (rule) {
      rule.kind = to;
      changed();
    } else if (app) {
      appList.kinds[app.app.toLowerCase()] = to;
      saveAppList();
    }
  }

  /** Adds a program to the list and opens it. One the list cannot show gets a rule at once. */
  async function add(program: string, from?: InstalledGame) {
    if (from?.exe && ruleOf(program) < 0) {
      if (!appList.programs.includes(from.exe)) appList.programs.push(from.exe);
      delete appList.hidden[program.toLowerCase()];
      saveAppList();
      await look();
      const listed = withoutRule.find((a) => same(a.app, program));
      if (listed) {
        picked = { id: listed.id };
        if (choosing) await give(picked);
        return;
      }
    }
    ruleFor(program, from);
    changed();
    if (choosing) await give(picked);
  }

  function escape() {
    if (removing) removing = null;
    else if (picked) close();
    else if (choosing && search) search = "";
    else if (choosing) location.hash = "#mouse";
  }

  /** Asks for a program's file: to add it, or to change the one of what is open. */
  async function choose(adding: boolean) {
    try {
      const chosen = await api.chooseApp(adding ? null : (rule?.path ?? app?.exe));
      if (!chosen) return;
      if (adding) await add(chosen.app, chosen);
      else useProgram(chosen);
    } catch (e) {
      error = errorText(e);
    }
  }

  function useProgram({ app: program, exe, folder }: InstalledGame) {
    if (app) edit(app, { app: program, exe, folder });
    else if (rule) replace(rule, { app: program, path: exe ?? undefined, folder: folder ?? undefined });
    openNow = null;
    loadIcons([program]);
  }

  function showPrograms() {
    if (openNow) return void (openNow = null);
    api.openApps().then((all) => {
      openNow = all.filter((a) => !isSelf(a.app));
      loadIcons(openNow.map((a) => a.app));
    }, () => (openNow = []));
  }

  const letters = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  /** The mouse profile the user named after this game. */
  function suggested(title: string, kind: AppKind) {
    if (kind !== "game" || !mouseKey) return undefined;
    const game = letters(title);
    return Array.from({ length: mouseProfiles }, (_, i) => i + 1).find((n) => {
      const name = letters(profileName(mouseKey, n));
      return profileEnabled(n) && name.length > 3 && game.length > 3 && (game.includes(name) || name.includes(game));
    });
  }

  function profileLabel(n: number): string {
    const base = (mouseKey && profileName(mouseKey, n)) || t("settings.appProfiles.profile", { n });
    return profileEnabled(n) ? base : t("settings.appProfiles.profileDisabled", { profile: base });
  }

  /** The app whose profile is about to be removed. */
  let removing = $state.raw<AppRule | null>(null);

  function removeRule() {
    profiles.rules.splice(profiles.rules.indexOf(removing!), 1);
    picked = removing = null;
    changed();
  }

  const value = (e: Event) => (e.target as HTMLInputElement | HTMLSelectElement).value;
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") escape(); }} />

{#snippet picture(app: string, name: string)}
  {#if icons[app]}<img class="icon" src={icons[app]} alt="" />{:else}<span class="icon none" aria-hidden="true">{name[0]?.toUpperCase()}</span>{/if}
{/snippet}

{#snippet tile(program: string, name: string, open: () => void, note: string | null, remove?: string, onremove?: () => void, onconfigure?: (() => void) | null)}
  <li class="tile">
    <button class="open" aria-haspopup={choosing ? undefined : "dialog"} title={program} onclick={open}>
      {@render picture(program, name)}
      <span class="name">{name}</span>
      {#if note}<span class="slot">{note}</span>{/if}
    </button>
    {#if onconfigure}<button class="configure" aria-label={`${t("settings.appProfiles.configure")}: ${name}`} onclick={onconfigure}>{t("settings.appProfiles.configureShort")}</button>{/if}
    {#if remove}<button class="ghost off" aria-label={remove} title={remove} onclick={onremove}><Icon name="close" size={14} /></button>{/if}
  </li>
{/snippet}

<header class="page-head">
  {#if choosing}<Back href="#mouse" label={mouse?.model} />{/if}
  <h1 class="grow">{choosing ? t("mouse.page.chooseApp") : t("settings.appProfiles.title")}</h1>
  {#if info?.support.kind === "supported"}
    <label class="master">
      <span>{t("settings.appProfiles.switch")}</span>
      <input type="checkbox" class="switch big" bind:checked={profiles.enabled} onchange={changed} />
    </label>
  {/if}
</header>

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
      {@const windows = info.support.desktop === "Windows"}
      <div class="main">
          {#if !choosing}
          <section>
            <h2>{t("settings.appProfiles.withProfile")}</h2>
            <ul class="grid">
              <li class="tile">
                <button class="open" aria-haspopup="dialog" onclick={() => (picked = "desktop")}>
                  <span class="icon none"><Icon name="mouse" /></span>
                  <span class="name">{t("settings.appProfiles.outside")}</span>
                  {#if !profiles.other_mouse_profile}<span class="slot">{t("settings.appProfiles.goBack")}</span>{/if}
                </button>
              </li>
              {#each profiles.rules as r, i (i)}
                {@const name = nameOf(r)}
                {@const n = r.mouse_profile}
                {@const direct = onslot && n && n <= mouseProfiles ? () => configure(n, r.app) : null}
                {@render tile(r.app, name, () => (picked = { rule: i }), r === pinnedRule ? t("settings.appProfiles.pinned") : direct ? null : n ? t("settings.appProfiles.ownProfile") : (r.lighting ?? t("settings.appProfiles.dontChange")),
                  `${t("settings.appProfiles.removeRule")}: ${name}`, () => (removing = r), direct)}
              {/each}
            </ul>
            {#if usesDisabledProfile}<p class="note muted small">{t("settings.appProfiles.disabledSkipped")}</p>{/if}
            {#if mouse && !mouseControllable}
              <p class="note muted small">
                {mouse.bluetooth !== null ? t("settings.appProfiles.bluetooth", { model: mouse.model }) : t("settings.appProfiles.untested", { model: mouse.model })}
              </p>
            {/if}
          </section>
          {/if}

          <section>
            <div class="bar" class:choosing>
              {#if !choosing}<h2>{t("settings.appProfiles.addProfile")}</h2>{/if}
              <input type="search" {@attach (field) => { if (choosing) field.focus(); }} placeholder={t("settings.appProfiles.search")} aria-label={t("settings.appProfiles.search")} bind:value={search} />
              <Menu id="add-app" label={t("settings.appProfiles.addApp")}>
                {#snippet children(close)}
                  {#if windows}
                    <button onclick={() => { close(); choose(true); }}>{t("settings.appProfiles.browse")}</button>
                    <button onclick={() => { close(); scan(); }}>{t("settings.appProfiles.scan")}</button>
                  {:else if !choosing}
                    <button onclick={() => { close(); add(""); }}>{t("settings.appProfiles.appOrGame")}</button>
                  {/if}
                  <button onclick={() => { close(); look(); }}>{t("settings.appProfiles.again")}</button>
                  {#if unlisted.length}
                    <div class="recent" role="group" aria-labelledby="recent-title">
                      <span id="recent-title" class="muted small">{t("settings.appProfiles.recent")}</span>
                      {#each unlisted as recent (recent)}
                        {@const known = seen.find((a) => same(a.app, recent))}
                        <button onclick={() => { close(); add(known?.app ?? recent, known); }}>{@render picture(recent, known?.name ?? recent)}{known?.name ?? recent}</button>
                      {/each}
                    </div>
                  {/if}
                {/snippet}
              </Menu>
            </div>
            {#if !apps}
              <p class="loading">{t("settings.appProfiles.looking")}</p>
            {:else}
              <div class="tabs" role="group" aria-label={t("settings.appProfiles.category")}>
                {#each kinds as k (k)}
                  <button aria-pressed={!query && at === k} onclick={() => { tab = k; search = ""; }}>{KINDS[k]} <span>{countOf(k)}</span></button>
                {/each}
                {#if hiddenApps.length}
                  <button aria-pressed={!query && at === "hidden"} onclick={() => { tab = "hidden"; search = ""; }}>{t("settings.appProfiles.hidden")} <span>{hiddenApps.length}</span></button>
                {/if}
              </div>
              {#if shown.length || shownGiven.length}
                <ul class="grid">
                  {#each shownGiven as r (r.app)}
                    {@render tile(r.app, nameOf(r), () => give({ rule: profiles.rules.indexOf(r) }), r.mouse_profile ? t("settings.appProfiles.withProfile") : null)}
                  {/each}
                  {#each shown as a (a.id)}
                    {#if isHidden(a)}
                      <li class="tile">
                        <button class="open" aria-label={`${t("settings.appProfiles.show")}: ${a.name}`} onclick={() => hide(a, false)}>
                          {@render picture(a.app, a.name)}<span class="name">{a.name}</span><span class="slot">{t("settings.appProfiles.show")}</span>
                        </button>
                      </li>
                    {:else if choosing}
                      {@render tile(a.app, a.name, () => give({ id: a.id }), null)}
                    {:else}
                      {@render tile(a.app, a.name, () => (picked = { id: a.id }), null, t("settings.appProfiles.hide", { name: a.name }), () => hide(a, true))}
                    {/if}
                  {/each}
                </ul>
              {:else}
                <p class="muted small">{t("settings.appProfiles.noMatch")}</p>
              {/if}
            {/if}
            {#if appList.folders.length}
              <p class="folders muted small">{t("settings.appProfiles.folders")}
                {#each appList.folders as folder (folder)}
                  <span>{folder}<button class="ghost" aria-label={t("settings.appProfiles.forget", { folder })} title={t("settings.appProfiles.forget", { folder })} onclick={() => forget(folder)}><Icon name="close" size={12} /></button></span>
                {/each}
              </p>
            {/if}
          </section>
        </div>

      {#if removing}
        <RemoveDialog name={nameOf(removing)} oncancel={() => (removing = null)} onremove={removeRule} />
      {:else if choosing ? full || (slot && !profileEnabled(slot)) : picked === "desktop" || rule || app}
        {@const open = rule ?? app}
        {@const file = rule ? rule.path : app?.exe}
        <!-- Everything is kept as it is changed, so a click outside only closes. -->
        <div class="backdrop" role="presentation" onpointerdown={(e) => { if (e.target === e.currentTarget) close(); }}>
          <div class="dialog" class:one={!open} role="dialog" aria-modal="true" aria-label={t("settings.appProfiles.edit", { name: title })} use:trapFocus>
            <button class="ghost x" aria-label={t("dialogs.close")} title={t("dialogs.close")} onclick={close}><Icon name="close" /></button>
            <div class="body">
              {#if open}
                <div class="who">
                  {@render picture(open.app, title)}
                  <div class="change">
                    <label class="pick">{t("settings.appProfiles.icon")}
                      <input type="file" accept="image/png,image/jpeg,image/webp,.ico" onchange={(e) => { const file = e.currentTarget.files?.[0]; e.currentTarget.value = ""; if (file) setIcon(file); }} />
                    </label>
                    {#if info.custom_icons?.includes(open.app.trim().toLowerCase())}
                      <button class="ghost" onclick={() => setIcon(null)}>{t("settings.appProfiles.iconBack")}</button>
                    {/if}
                  </div>
                  {#if windows && iconChange}
                    <p class="small" role="status">
                      {iconChange.refused.length
                        ? t("settings.appProfiles.iconRefused", { names: iconChange.refused.join(", ") })
                        : iconChange.shortcuts.length ? t("settings.appProfiles.iconDesktop") : t("settings.appProfiles.iconNone")}
                    </p>
                  {/if}
                  <label class="field">{t("settings.appProfiles.name")}
                    <input value={rule ? nameOf(rule) : app!.name} oninput={(e) => setName(value(e))} />
                  </label>
                  <label class="field">{t("settings.appProfiles.category")}
                    <select value={rule ? kindOf(rule) : app!.kind} onchange={(e) => setKind(value(e) as AppKind)}>
                      {#each ORDER as k (k)}<option value={k}>{KINDS[k]}</option>{/each}
                    </select>
                  </label>
                </div>
              {/if}

              <div class="what">
                {#if error}<div class="notice error" role="alert">{error}</div>{/if}
                {#if !open}
                  <h2>{title}</h2>
                  <p class="muted small">{t("settings.appProfiles.outsideNote")}</p>
                  {#if mouseProfiles}
                    <label class="field">{t("settings.appProfiles.colMouse")}
                      <select value={String(slot ?? "")} onchange={(e) => { profiles.other_mouse_profile = Number(value(e)) || null; changed(); }}>
                        <option value="">{t("settings.appProfiles.goBack")}</option>
                        {#each { length: mouseProfiles }, i (i)}<option value={String(i + 1)} disabled={!profileEnabled(i + 1)}>{profileLabel(i + 1)}</option>{/each}
                      </select>
                    </label>
                    {#if onslot}<button class="primary wide" onclick={() => configure(desktopSlot)}>{t("settings.appProfiles.configure")}</button>{/if}
                  {/if}
                {:else if mouseProfiles}
                  <h2>{t("settings.appProfiles.colMouse")}</h2>
                  {#if full}
                    <div class="menu" role="group" aria-labelledby="full-title">
                      <span id="full-title" class="small">{t("settings.appProfiles.full")}</span>
                      {#each profiles.rules.filter((r) => r !== rule && r.mouse_profile) as r (r.app)}
                        <button onclick={() => takeOver(r.mouse_profile!)}>{@render picture(r.app, nameOf(r))}{nameOf(r)}</button>
                      {/each}
                    </div>
                  {:else}
                    <button class="primary wide" onclick={() => (slot ? configure(slot) : give(picked))}>{t("settings.appProfiles.configure")}</button>
                  {/if}
                  {#if slot && !full}
                    {#if !profileEnabled(slot)}
                      <div class="notice warn ask"><span>{t("settings.appProfiles.slotOff")}</span><button onclick={() => turnOn(slot!)}>{t("settings.appProfiles.turnOn")}</button></div>
                    {:else if pinnedRule && pinnedRule !== rule}
                      <div class="notice warn ask"><span>{t("settings.appProfiles.otherPinned", { name: nameOf(pinnedRule) })}</span><button onclick={() => pin(false)}>{t("settings.appProfiles.unpin")}</button></div>
                    {:else if !profiles.enabled && !pinnedRule}
                      <div class="notice warn ask"><span>{t("settings.appProfiles.autoOff")}</span><button onclick={() => { profiles.enabled = true; changed(); }}>{t("settings.appProfiles.turnOn")}</button></div>
                    {/if}

                    <div class="line">
                      <div>
                        <b id="also">{t("settings.appProfiles.alsoIn")}</b>
                        {#if sharing.length}
                          <div class="chips">
                            {#each sharing as r (r.app)}
                              <span>{@render picture(r.app, nameOf(r))}{nameOf(r)}<button class="ghost" aria-label={t("settings.appProfiles.stop", { name: nameOf(r) })} title={t("settings.appProfiles.stop", { name: nameOf(r) })} onclick={() => changeOthers(() => letGo(r))}><Icon name="close" size={12} /></button></span>
                            {/each}
                          </div>
                        {/if}
                      </div>
                      <select aria-labelledby="also" value="" onchange={(e) => { share(value(e)); e.currentTarget.value = ""; }}>
                        <option value="" disabled>{t("settings.appProfiles.addOne")}</option>
                        {#each ORDER.filter((k) => free.some((a) => a.kind === k)) as k (k)}
                          <optgroup label={KINDS[k]}>{#each free.filter((a) => a.kind === k) as a (a.id)}<option value={a.id}>{a.name}</option>{/each}</optgroup>
                        {/each}
                      </select>
                    </div>
                    <label class="line">
                      <div><b>{t("settings.appProfiles.pin")}</b><span class="small muted">{t("settings.appProfiles.pinNote")}</span></div>
                      <input type="checkbox" class="switch big" aria-label={t("settings.appProfiles.pin")} checked={rule === pinnedRule} onchange={(e) => pin(e.currentTarget.checked)} />
                    </label>
                  {/if}
                {/if}

                {#if open}
                  {#if windows}
                    <div class="line" role="group" aria-label={t("settings.appProfiles.program")}>
                      <div>
                        <b>{t("settings.appProfiles.program")}</b>
                        <span class="small muted" title={file?.replace(/^\\\\\?\\/, "")}>{open.app}</span>
                        {#if slot}
                          <span class="small" class:good={usedAt} class:muted={!usedAt}>
                            {usedAt ? t("settings.appProfiles.used", { time: new Date(usedAt).toLocaleTimeString(currentLanguage(), { hour: "2-digit", minute: "2-digit" }) }) : t("settings.appProfiles.unused")}
                          </span>
                        {/if}
                        {#if found && installed(open.app)?.certain === false && !(app && appList.edits[app.id]?.app)}
                          <span class="small muted">{t("settings.appProfiles.biggest")}</span>
                        {/if}
                      </div>
                      <button aria-expanded={!!openNow} onclick={showPrograms}>{t("settings.appProfiles.change")}</button>
                    </div>
                    {#if openNow}
                      <div class="programs">
                        <span id="open-title" class="small muted">{#if openNow.length}{t("settings.appProfiles.openNow")}{/if}</span>
                        <button onclick={() => choose(false)}>{t("settings.appProfiles.browse")}</button>
                        {#if openNow.length}
                          <div class="menu" role="group" aria-labelledby="open-title">
                            {#each openNow as a (a.exe ?? a.app)}
                              <button title={a.exe} onclick={() => useProgram(a)}>{@render picture(a.app, a.name)}{a.app}</button>
                            {/each}
                          </div>
                        {/if}
                      </div>
                    {/if}
                  {:else}
                    <label class="field">{t("settings.appProfiles.program")}
                      <input list="recent-apps" placeholder={t("settings.appProfiles.windowClass2")} value={open.app} onchange={(e) => setProgram(value(e))} />
                    </label>
                    <datalist id="recent-apps">
                      {#each recentApps as recent (recent)}<option value={recent}></option>{/each}
                    </datalist>
                    <p class="muted small">{t("settings.appProfiles.focus.a")}<code>{focused ?? t("settings.appProfiles.none")}</code> {t("settings.appProfiles.windowClass")}</p>
                    {#if installed(open.app)?.note}<p class="muted small">{installed(open.app)?.note}</p>{/if}
                  {/if}
                  {#if status.uses?.keyboard !== false && (info.presets.length || rule?.lighting)}
                    <label class="field">{t("settings.appProfiles.colLighting")}
                      <select value={rule?.lighting ?? ""} onchange={(e) => setLighting(value(e) || null)}>
                        <option value="">{t("settings.appProfiles.dontChange")}</option>
                        {#each info.presets as preset (preset)}<option value={preset}>{preset}</option>{/each}
                      </select>
                    </label>
                  {/if}
                {/if}
              </div>
            </div>

            <footer>
              {#if rule}
                {@const edited = rule}
                <button class="ghost" onclick={() => (removing = edited)}>{t("settings.appProfiles.removeRule")}</button>
              {:else if app}
                {@const a = app}
                <button class="ghost" onclick={() => hide(a, true)}>{t("settings.appProfiles.hide", { name: a.name })}</button>
              {/if}
              <button class="done" data-autofocus onclick={close}>{t("settings.appProfiles.done")}</button>
            </footer>
          </div>
        </div>
      {/if}
    {/if}
  {:else if !error}
    <p class="loading">{t("settings.appProfiles.reading")}</p>
  {/if}
</div>

<style>
  .gap { gap: 16px; }
  .command { user-select: all; overflow-wrap: anywhere; }
  code { color: var(--text); overflow-wrap: anywhere; }

  .main { display: flex; flex-direction: column; gap: 32px; min-width: 0; }
  h2 { margin: 0; font-size: 17px; }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(124px, 1fr)); gap: 10px; margin: 12px 0 0; padding: 0; list-style: none; }
  .tile { position: relative; display: flex; }
  .configure { position: absolute; right: 10px; bottom: 10px; left: 10px; min-height: 32px; padding: 4px 8px; font-size: 13px; }
  .tile:has(.configure) .open { padding-bottom: 52px; }
  .open {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 128px;
    padding: 16px 8px 12px;
    border-color: transparent;
    border-radius: var(--radius);
    background: var(--panel);
    font-weight: 500;
    text-align: center;
  }
  .open:hover { background: var(--panel-2); }
  .icon { width: 44px; height: 44px; flex: none; }
  .icon.none { display: grid; place-items: center; border-radius: var(--radius-sm); background: var(--panel-3); font-size: 18px; }
  .name { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; font-size: 13px; line-height: 1.3; overflow-wrap: anywhere; }
  .slot { max-width: 100%; margin-top: auto; overflow: hidden; color: var(--accent-2); font-size: 12px; text-overflow: ellipsis; white-space: nowrap; }

  /* The cross waits until the app is pointed at or reached with the keyboard: there are dozens. */
  .off { position: absolute; top: 4px; right: 4px; padding: 6px; }
  @media (hover: hover) {
    .off { opacity: 0; }
    .tile:is(:hover, :focus-within) .off { opacity: 1; }
  }

  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; }
  .bar input { flex: 1; min-width: 150px; max-width: 340px; margin-left: auto; }
  .bar.choosing input { max-width: none; min-height: 46px; margin: 0; font-size: 16px; }
  .bar :global(.pop) { right: 0; left: auto; }
  .recent { display: flex; flex-direction: column; margin-top: 6px; padding-top: 10px; border-top: 1px solid var(--line-strong); }
  .recent > span { padding: 0 10px 4px; }
  .recent .icon { width: 24px; height: 24px; font-size: 13px; }
  .note { margin: 12px 0 0; }

  .tabs { display: flex; flex-wrap: wrap; gap: 0 15px; margin-top: 10px; border-bottom: 1px solid var(--line); }
  .tabs button { padding: 10px 0; border: none; border-bottom: 2px solid transparent; border-radius: 0; background: none; color: var(--muted); font-size: 13px; }
  .tabs button[aria-pressed="true"] { border-color: var(--accent); color: var(--text); }
  .tabs span { color: var(--faint); font-size: 12px; font-weight: 400; }

  .folders { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; margin: 16px 0 0; }
  .folders span { display: inline-flex; align-items: center; color: var(--text); overflow-wrap: anywhere; }
  .folders button { padding: 6px; }

  .backdrop { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; padding: 24px; background: var(--scrim); backdrop-filter: blur(3px); }
  .dialog { display: flex; flex-direction: column; width: min(860px, 100%); max-height: 100%; min-height: 0; border: 1px solid var(--line-strong); border-radius: 14px; background: var(--panel); box-shadow: var(--shadow-modal); }
  .dialog { position: relative; }
  .dialog.one { width: min(480px, 100%); }
  .dialog h2 { padding-right: 40px; font-size: 20px; line-height: 1.2; }
  .dialog p { margin: 0; }
  .x { position: absolute; top: 18px; right: 18px; z-index: 1; padding: 8px; }
  .body { display: flex; min-height: 0; overflow-y: auto; }
  .who { display: flex; flex: 0 0 260px; flex-direction: column; gap: 16px; padding: 28px 24px; border-right: 1px solid var(--line); }
  .who > .icon { width: 128px; height: 128px; align-self: center; object-fit: contain; font-size: 44px; }
  .who p { text-align: center; }
  .change { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
  .pick { position: relative; padding: 9px 14px; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); font-size: 13px; font-weight: 500; }
  .pick:hover { background: var(--panel-2); }
  .pick:focus-within { outline: 2px solid var(--accent); outline-offset: 2px; }
  .pick input { position: absolute; inset: 0; width: 100%; opacity: 0; font-size: 0; cursor: pointer; }
  .what { display: flex; flex: 1; flex-direction: column; gap: 14px; min-width: 0; padding: 28px; }
  :is(.who, .what) > * { flex: none; }
  .wide { width: 100%; min-height: 46px; }
  .ask { display: flex; align-items: center; justify-content: space-between; gap: 14px; }
  .ask button { flex: none; }
  .line { display: flex; align-items: center; justify-content: space-between; gap: 16px; min-height: 52px; padding-top: 14px; border-top: 1px solid var(--line); }
  .line > div:first-child { display: flex; flex-direction: column; gap: 4px; min-width: 0; overflow-wrap: anywhere; }
  .line > :last-child { flex: none; }
  .line select { width: 130px; }
  .programs { display: grid; grid-template-columns: 1fr auto; align-items: end; gap: 10px; }
  .programs .menu { grid-column: 1 / -1; max-height: 184px; overflow-y: auto; scrollbar-width: thin; }
  .good { color: var(--ok); }
  .chips, .menu { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .chips { margin-top: 4px; }
  .chips > span { display: inline-flex; align-items: center; gap: 8px; padding-left: 10px; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); font-size: 13px; }
  .chips button { padding: 9px; }
  .menu > span { width: 100%; }
  .menu button { display: flex; align-items: center; gap: 8px; font-weight: 400; }
  :is(.chips, .menu) .icon { width: 22px; height: 22px; font-size: 12px; object-fit: contain; }
  footer { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 10px; padding: 16px 24px; border-top: 1px solid var(--line); }
  .done { margin-left: auto; min-width: 100px; }
  @media (max-width: 680px) {
    .body { flex-direction: column; }
    .who { flex: none; border-right: none; border-bottom: 1px solid var(--line); }
  }

  .field { display: flex; flex-direction: column; gap: 6px; color: var(--muted); font-size: 13px; }
  .field :is(input, select) { width: 100%; min-width: 0; }
</style>
