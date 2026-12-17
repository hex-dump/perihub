<script lang="ts">
  import { onMount } from "svelte";
  import ActionBar from "../components/ActionBar.svelte";
  import NoWarranty from "../components/NoWarranty.svelte";
  import Section from "../components/Section.svelte";
  import Status from "../components/Status.svelte";
  import {
    api,
    errorText,
    type DiscoveryFile,
    type GameLightingConfig,
    type GameLightingDevice,
    type GameLightingInfo,
    type GameLightingStatus,
    type GsiGame,
    type LightingEvent,
    type LightingGame,
  } from "../lib/api";
  import { trapFocus } from "../lib/focusTrap";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { readOnly } from "../lib/readOnly.svelte";
  import type { StatusKind } from "../lib/status";

  const DISCUSSIONS_URL = "https://github.com/hex-dump/perihub/discussions";
  // SteelSeries' public pages: how to quit and uninstall GG, and how GameSense works.
  const GG_QUIT_URL = "https://support.steelseries.com/hc/en-us/articles/42674673521037-Not-seeing-your-device-in-Engine";
  const GG_UNINSTALL_URL = "https://support.steelseries.com/hc/en-us/articles/15253527314829-How-To-Fix-SteelSeries-GG-Not-Opening";
  const GAMESENSE_URL = "https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/sending-game-events.md";
  const windows = navigator.userAgent.includes("Windows");
  const STEELSERIES = "SteelSeries";
  const names: Record<LightingGame, string> = { cs2: "Counter-Strike 2", dota2: "Dota 2", game_sense: "GameSense" };
  type EventRow = [LightingEvent, MessageKey];
  // The colours are one per effect, shared by every game: damage, death and the round's result come from both.
  const shared: EventRow[] = [
    ["damage", "gameLighting.event.damage"],
    ["dead", "gameLighting.event.dead"],
    ["won", "gameLighting.event.won"],
    ["lost", "gameLighting.event.lost"],
  ];
  const only: Record<GsiGame, EventRow[]> = {
    cs2: [
      ["flashbang", "gameLighting.event.flashbang"],
      ["bomb", "gameLighting.event.bomb"],
      ["defused", "gameLighting.event.defused"],
      ["exploded", "gameLighting.event.exploded"],
      ["armor_broken", "gameLighting.event.armorBroken"],
      ["burning", "gameLighting.event.burning"],
      ["smoked", "gameLighting.event.smoked"],
      ["freeze_time", "gameLighting.event.freezeTime"],
      ["round_start", "gameLighting.event.roundStart"],
      ["reloading", "gameLighting.event.reloading"],
      ["low_ammo", "gameLighting.event.lowAmmo"],
    ],
    dota2: [
      ["low_mana", "gameLighting.event.lowMana"],
      ["ultimate_ready", "gameLighting.event.ultimateReady"],
      ["respawned", "gameLighting.event.respawned"],
      ["roshan", "gameLighting.event.roshan"],
      ["day_night", "gameLighting.event.dayNight"],
    ],
  };
  const planState: Record<GameLightingInfo["plans"][number]["state"], [StatusKind, MessageKey]> = {
    current: ["ok", "gameLighting.state.configured"],
    missing: ["idle", "gameLighting.state.notInstalled"],
    outdated: ["warn", "gameLighting.state.outdated"],
    foreign: ["warn", "gameLighting.state.nameTaken"],
  };
  const discoveryText: Record<DiscoveryFile["state"], MessageKey> = {
    written: "gameLighting.discoveryWritten",
    removed: "gameLighting.discoveryRemoved",
    foreign: "gameLighting.discoveryForeign",
    failed: "gameLighting.discoveryFailed",
  };

  let info = $state<GameLightingInfo>();
  let draft = $state<GameLightingConfig>();
  let status = $state<GameLightingStatus>();
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let asking = $state<GameLightingDevice | null>(null);
  let understood = $state(false);
  /** The game whose effects and setup are shown under the games. */
  let picked = $state<LightingGame>("cs2");
  let dirty = $derived(!!info && JSON.stringify(info.config) !== JSON.stringify(draft));
  let canPreview = $derived(
    !!info &&
      !!status &&
      !busy &&
      !dirty &&
      !readOnly.on &&
      info.config.enabled &&
      !status.active &&
      status.devices.some(
        (device) =>
          info?.config.devices.includes(device.key) &&
          !(status?.gg === "running" && device.brand === STEELSERIES),
      ),
  );
  let polling = false;
  let revision = 0;

  function accept(value: GameLightingInfo) {
    info = value;
    draft = structuredClone(value.config);
    status = value.status;
  }

  async function act(fn: () => Promise<void>) {
    if (busy) return;
    busy = true;
    revision++;
    error = "";
    notice = "";
    try {
      await fn();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  function load() {
    return act(async () => accept(await api.gameLighting()));
  }

  onMount(() => {
    void load();
    let mounted = true;
    const timer = setInterval(async () => {
      if (busy || polling || !info) return;
      const requestedRevision = revision;
      polling = true;
      try {
        const next = await api.gameLightingStatus();
        if (mounted && requestedRevision === revision) status = next;
      } catch {
        // Preserve the last reading. The next poll retries it.
      } finally {
        polling = false;
      }
    }, 1000);
    return () => {
      mounted = false;
      clearInterval(timer);
    };
  });

  function setSelected(key: string, selected: boolean) {
    if (!draft) return;
    if (selected) {
      if (!draft.devices.includes(key)) draft.devices = [...draft.devices, key];
    } else {
      draft.devices = draft.devices.filter((value) => value !== key);
    }
  }

  function toggleDevice(device: GameLightingDevice, input: HTMLInputElement) {
    const selected = input.checked;
    if (selected && device.experimental && !noWarrantyAccepted(`game-lighting:${device.key}`)) {
      input.checked = false;
      understood = false;
      asking = device;
      return;
    }
    setSelected(device.key, selected);
  }

  function confirmExperimental() {
    const device = asking;
    if (!device) return;
    acceptNoWarranty(`game-lighting:${device.key}`);
    setSelected(device.key, true);
    asking = null;
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape" && asking) asking = null;
  }

  function openLink(event: Event, url: string) {
    event.preventDefault();
    error = "";
    api.openSupportLink(url).catch((e) => (error = errorText(e)));
  }

  function save() {
    const config = draft;
    if (config && Number.isInteger(config.port)) {
      return act(async () => accept(await api.setGameLighting($state.snapshot(config))));
    }
  }

  /** A game's state in a word, on its card. */
  function gameState(game: LightingGame): [StatusKind, string] {
    if (!info || !draft || !status) return ["idle", ""];
    if (game === "game_sense") {
      if (status.gg !== "absent") return ["warn", t("gameLighting.state.ggBlocked")];
      return draft.gamesense_all ? ["ok", t("gameLighting.state.on")] : ["idle", t("gameLighting.state.off")];
    }
    if (!draft[game]) return ["idle", t("gameLighting.state.off")];
    const plan = info.plans.find((p) => p.game === game);
    if (!plan?.file) return ["warn", t("gameLighting.state.notFound")];
    const [kind, key] = planState[plan.state];
    return [kind, t(key)];
  }

  function discard() {
    if (info) draft = structuredClone($state.snapshot(info.config));
  }

  function preview() {
    return act(async () => {
      await api.previewGameLighting();
      notice = t("gameLighting.previewStarted");
    });
  }
</script>

<svelte:window onkeydown={keydown} />

{#snippet effect(event: LightingEvent, key: MessageKey)}
  {#if draft}
    <div class="fx" class:off={!draft.events[event].enabled}>
      <input
        type="color"
        class="cap"
        style:--c={draft.events[event].color}
        aria-label={t("gameLighting.eventColour", { label: t(key) })}
        bind:value={draft.events[event].color}
      />
      <label class="fx-name">
        <span>{t(key)}</span>
        <input type="checkbox" class="switch" bind:checked={draft.events[event].enabled} />
      </label>
    </div>
  {/if}
{/snippet}

<header class="page-head head">
  <div class="head-text">
    <div class="row title">
      <h1>{t("gameLighting.title")}</h1>
      <Status kind="experimental" label={t("shell.status.experimental")} chip />
    </div>
    <p class="muted">{t("gameLighting.intro")}</p>
    <p class="muted small" role="note">
      {t("gameLighting.feedback")}
      <a href={DISCUSSIONS_URL} onclick={(e) => openLink(e, DISCUSSIONS_URL)}>{t("gameLighting.feedbackLink")}</a>
    </p>
  </div>
  {#if draft}
    <label class="master">
      <span>{t("gameLighting.enabled")}</span>
      <input type="checkbox" class="switch big" bind:checked={draft.enabled} disabled={busy} />
    </label>
  {/if}
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}
{#if notice}<p class="notice ok" role="status">{notice}</p>{/if}
{#if info && draft && status}
  <div class="live small" role="status">
    {#if status.listening !== null}
      <Status kind="ok" label={t("gameLighting.listening", { address: `127.0.0.1:${status.listening}` })} />
    {/if}
    {#if status.active}<span>{t("gameLighting.active")}</span>{/if}
    {#if status.last_game !== null && status.last_seen_secs !== null}
      <span>{t("gameLighting.lastEvent", { game: names[status.last_game], seconds: status.last_seen_secs })}</span>
    {/if}
    {#if status.gg === "absent"}<span>{t("gameLighting.ggAbsent")}</span>{/if}
  </div>
  {#if status.gg === "running"}
    <p class="notice warn" role="status">{t("gameLighting.ggRunning")}</p>
  {:else if status.gg === "installed"}
    <p class="notice info" role="status">{t("gameLighting.ggInstalled")}</p>
  {/if}
  {#if status.error}<p class="notice error" role="alert">{status.error}</p>{/if}

  <div class="picker">
    <div class="games-head">
      <h2>{t("gameLighting.games")}</h2>
      <p class="muted small">{t("gameLighting.pickHint")}</p>
    </div>
    <div class="games">
      {#each info.plans as plan (plan.game)}
        {@const [kind, label] = gameState(plan.game)}
        <div class="game" class:picked={picked === plan.game}>
          <button class="pick" aria-pressed={picked === plan.game} aria-controls="game-panel" onclick={() => (picked = plan.game)}>
            <span class="game-name">{names[plan.game]}</span>
            <Status {kind} {label} />
          </button>
          <input
            type="checkbox"
            class="switch"
            aria-label={t("gameLighting.useGame", { game: names[plan.game] })}
            bind:checked={draft[plan.game]}
            disabled={busy}
          />
        </div>
      {/each}
      {#if true}
        {@const [kind, label] = gameState("game_sense")}
        <div class="game" class:picked={picked === "game_sense"}>
          <button class="pick" aria-pressed={picked === "game_sense"} aria-controls="game-panel" onclick={() => (picked = "game_sense")}>
            <span class="game-name">{t("gameLighting.gsCard")}</span>
            <Status {kind} {label} />
          </button>
          <input
            type="checkbox"
            class="switch"
            aria-label={t("gameLighting.gamesenseAll")}
            bind:checked={draft.gamesense_all}
            disabled={busy || (status.gg !== "absent" && !draft.gamesense_all)}
          />
        </div>
      {/if}
    </div>

    <section class="panel" id="game-panel" aria-labelledby="game-panel-title">
      {#if picked === "game_sense"}
        <h2 id="game-panel-title">{t("gameLighting.gsCard")}</h2>
        <p class="muted small">
          {t("gameLighting.gamesenseAllNote")}
          <a href={GAMESENSE_URL} onclick={(e) => openLink(e, GAMESENSE_URL)}>{t("gameLighting.gamesenseSdk")}</a>
        </p>
        {#if status.gg !== "absent"}
          <div class="notice warn gg-steps" role="note">
            <strong>{t("gameLighting.ggBlockedTitle")}</strong>
            {#if draft.gamesense_all}<p>{t("gameLighting.gamesensePaused")}</p>{/if}
            <p>{t("gameLighting.ggBlockedWhy")}</p>
            {#if windows}
              <ol>
                <li>
                  {t("gameLighting.ggStepQuit")}
                  <a href={GG_QUIT_URL} onclick={(e) => openLink(e, GG_QUIT_URL)}>{t("gameLighting.ggLinkQuit")}</a>
                </li>
                <li>
                  {t("gameLighting.ggStepUninstall")}
                  <a href={GG_UNINSTALL_URL} onclick={(e) => openLink(e, GG_UNINSTALL_URL)}>{t("gameLighting.ggLinkUninstall")}</a>
                </li>
                <li>{t("gameLighting.ggStepBack")}</li>
              </ol>
            {:else}
              <p>{t("gameLighting.ggBlockedLinux")}</p>
            {/if}
          </div>
        {:else if status.gamesense_on}
          <div class="discovery">
            <h3>{t("gameLighting.discoveryTitle")}</h3>
            {#each status.discovery.files as file (file.path)}
              <div class="path-row">
                <code class="path">{file.path}</code>
                <span class="muted small">
                  {file.state === "failed"
                    ? t(discoveryText[file.state], { error: file.error ?? "" })
                    : t(discoveryText[file.state])}
                </span>
              </div>
            {:else}
              <span class="muted small">{t("gameLighting.discoveryNone")}</span>
            {/each}
            <span class="muted small">{t("gameLighting.discoveryRestart")}</span>
          </div>
        {/if}
        {#if status.gamesense_on || status.gamesense_games.length}
          <div class="discovery">
            <h3>{t("gameLighting.gsTitle")}</h3>
            {#if status.gamesense_games.length}
              <ul class="gs-games">
                {#each status.gamesense_games as game (game.id)}
                  <li>
                    <strong>{game.name}</strong>
                    {#if game.name !== game.id}<code>{game.id}</code>{/if}
                    <span class="muted small">
                      {game.last_event_secs === null
                        ? t("gameLighting.gsRegistered")
                        : t("gameLighting.gsLastEvent", { seconds: game.last_event_secs })}
                    </span>
                    {#if game.driving}<Status kind="ok" label={t("gameLighting.gsDriving")} />{/if}
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="muted small">{t("gameLighting.gsNone")}</p>
            {/if}
          </div>
        {/if}
        <div class="client">
          <label class="stack">
            {t("gameLighting.gamesenseId")}
            <input type="text" maxlength="64" placeholder={t("gameLighting.gamesensePlaceholder")} bind:value={draft.gamesense} disabled={busy} />
          </label>
          <p class="muted small">{t("gameLighting.gamesenseNote")}</p>
          {#if status.gg !== "absent"}<p class="muted small">{t("gameLighting.gamesenseOff")}</p>{/if}
        </div>
      {:else}
        {@const game = picked}
        {@const plan = info.plans.find((p) => p.game === game)}
        <h2 id="game-panel-title">{t("gameLighting.effectsIn", { game: names[game] })}</h2>
        {#if plan}
          <div class="setup">
            {#if plan.file}
              <code class="path">{plan.file}</code>
              {#if plan.state === "foreign"}
                <span class="muted small">{t("gameLighting.foreign")}</span>
              {:else if plan.state === "missing"}
                <button disabled={busy || dirty || !info.config.enabled || !info.config[plan.game]} onclick={() => act(async () => {
                  if (plan.file) accept(await api.installGameLighting(plan.game, plan.file));
                })}>{t("gameLighting.install")}</button>
              {:else}
                <div class="row wrap">
                  <span class="muted small">{plan.state === "current" ? t("gameLighting.current") : t("gameLighting.outdated")}</span>
                  <button disabled={busy || dirty} onclick={() => act(async () => {
                    if (plan.file) accept(await api.removeGameLighting(plan.game, plan.file));
                  })}>{t("gameLighting.remove")}</button>
                </div>
              {/if}
            {:else}
              <span class="muted small">{t("gameLighting.notFound")}</span>
              {#if plan.text && info.config.enabled && info.config[plan.game]}
                <details>
                  <summary>{t("gameLighting.manual")}</summary>
                  <p class="muted small">
                    {t("gameLighting.manualBody", {
                      file: "gamestate_integration_perihub.cfg",
                      folder: plan.game === "cs2" ? "game/csgo/cfg" : "game/dota/cfg/gamestate_integration",
                    })}
                  </p>
                  <textarea readonly aria-label={t("gameLighting.manualLabel", { game: names[plan.game] })} value={plan.text} rows="8"></textarea>
                </details>
              {/if}
            {/if}
          </div>
        {/if}
        <fieldset disabled={busy} class="fx-group">
          <legend>{t("gameLighting.shared")}</legend>
          <p class="muted small">{t("gameLighting.sharedNote")}</p>
          <div class="fx-list">
            <div class="fx" class:off={!draft.events.health_bar}>
              <span class="cap health" aria-hidden="true"></span>
              <label class="fx-name">
                <span>{t("gameLighting.healthBar")}</span>
                <input type="checkbox" class="switch" bind:checked={draft.events.health_bar} />
              </label>
            </div>
            {#each shared as [event, key] (event)}{@render effect(event, key)}{/each}
          </div>
        </fieldset>
        <fieldset disabled={busy} class="fx-group">
          <legend>{t("gameLighting.onlyIn", { game: names[game] })}</legend>
          <div class="fx-list">
            {#each only[game] as [event, key] (event)}{@render effect(event, key)}{/each}
          </div>
          <p class="muted small">{t("gameLighting.newEventsNote")}</p>
        </fieldset>
      {/if}
    </section>
  </div>

  <div class="lower">
    <Section title={t("gameLighting.devices")}>
      {#if status.devices.length}
        <fieldset disabled={busy} class="devices">
          {#each status.devices as device (device.key)}
            <label class="device">
              <span>{device.experimental ? t("gameLighting.experimentalDevice", { label: device.label }) : device.label}</span>
              <input
                type="checkbox"
                class="switch"
                checked={draft.devices.includes(device.key)}
                onchange={(e) => toggleDevice(device, e.currentTarget)}
              />
            </label>
          {/each}
        </fieldset>
      {:else}
        <p class="muted">{t("gameLighting.noDevices")}</p>
      {/if}
    </Section>
    <div class="more">
      <details>
        <summary>{t("gameLighting.howItWorks")}</summary>
        <div class="more-body">
          <h3>{t("gameLighting.priority")}</h3>
          <p class="muted small">{t("gameLighting.priorityBody")}</p>
          <h3>{t("gameLighting.devices")}</h3>
          <p class="muted small">{t("gameLighting.devicesNote")}</p>
        </div>
      </details>
      <details>
        <summary>{t("gameLighting.advanced")}</summary>
        <div class="more-body">
          <label class="field">
            {t("gameLighting.port")}
            <input type="number" min="1024" max="65535" step="1" bind:value={draft.port} disabled={busy} />
          </label>
        </div>
      </details>
    </div>
  </div>

  <div class="bar">
    <ActionBar>
      {#if dirty}<Status kind="warn" label={t("gameLighting.unsaved")} />{/if}
      <span class="grow"></span>
      <button disabled={!canPreview} onclick={preview}>{t("gameLighting.preview")}</button>
      {#if status.error && !dirty}<button disabled={busy} onclick={save}>{t("gameLighting.retry")}</button>{/if}
      <button class="ghost" disabled={busy || !dirty} onclick={discard}>{t("gameLighting.discard")}</button>
      <button
        class="primary"
        disabled={busy || !dirty || !Number.isInteger(draft.port) || draft.port < 1024 || draft.port > 65535}
        onclick={save}
      >{t("gameLighting.save")}</button>
    </ActionBar>
  </div>
{:else if busy}
  <p class="muted">{t("gameLighting.loading")}</p>
{:else}
  <button onclick={load}>{t("gameLighting.tryAgain")}</button>
{/if}

{#if asking}
  <div class="backdrop">
    <div class="dialog col" role="dialog" aria-modal="true" aria-labelledby="game-lighting-exp-title" use:trapFocus>
      <h2 id="game-lighting-exp-title">{t("gameLighting.askTitle", { device: asking.label })}</h2>
      <p>{t("gameLighting.askBody")}</p>
      <NoWarranty device={asking.label} bind:accepted={understood} />
      <div class="row end">
        <button data-autofocus onclick={() => (asking = null)}>{t("dialogs.cancel")}</button>
        <button class="primary" disabled={!understood} onclick={confirmExperimental}>{t("gameLighting.askConfirm")}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .head { display: flex; flex-wrap: wrap; align-items: flex-start; gap: 16px 32px; }
  .head-text { flex: 1 1 420px; min-width: 0; display: grid; gap: 6px; }
  .head-text p { max-width: 78ch; }
  .title { gap: 12px; flex-wrap: wrap; }
  .master {
    display: inline-flex;
    align-items: center;
    gap: 14px;
    padding: 12px 16px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--panel);
    font-weight: 600;
  }
  .live { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 20px; margin-block: 16px 4px; color: var(--muted); }
  .notice { margin-top: 12px; }

  /* The games, and under them what the picked one lights up. */
  .picker { display: grid; gap: 14px; margin-top: 24px; }
  .games-head { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 12px; }
  .games { display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: 12px; }
  .game { position: relative; border: 1px solid var(--line); border-radius: var(--radius); background: var(--panel); }
  .game:hover { border-color: var(--line-hover); }
  .game.picked { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); }
  /* The picked card points at the panel under it. */
  .game.picked::after {
    content: "";
    position: absolute;
    left: 28px;
    bottom: -8px;
    width: 14px;
    height: 14px;
    background: var(--panel);
    border-right: 2px solid var(--accent);
    border-bottom: 2px solid var(--accent);
    transform: rotate(45deg);
  }
  .pick {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    width: 100%;
    min-height: 72px;
    padding: 14px 72px 14px 16px;
    text-align: left;
    background: transparent;
    border: 0;
    border-radius: inherit;
  }
  .pick:hover:not(:disabled) { background: transparent; }
  .game-name { font-size: 15px; font-weight: 650; }
  .game > .switch { position: absolute; top: 14px; right: 14px; }

  .panel {
    display: grid;
    gap: 20px;
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
  }
  .setup { display: grid; justify-items: start; gap: 8px; }
  .wrap { flex-wrap: wrap; }
  .fx-group { display: grid; gap: 10px; min-width: 0; margin: 0; padding: 0; border: 0; }
  .fx-group legend { padding: 0; margin-bottom: 2px; font-size: 13px; font-weight: 600; }
  .fx-list { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 8px; }
  .fx { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 7px 12px 7px 8px; border-radius: var(--radius-sm); background: var(--panel-2); }
  .fx-name { flex: 1; min-width: 0; display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .fx.off .fx-name span { color: var(--muted); }

  /* The effect's colour on a keycap, as on the drawn keyboard: the cap is the colour picker. */
  .cap {
    flex: none;
    width: 34px;
    height: 32px;
    padding: 4px 5px 8px;
    border: 1px solid var(--kb-case-line);
    border-radius: 6px;
    background: var(--kb-cap);
    box-shadow: inset 0 -4px 0 var(--kb-skirt), inset 0 1px 0 var(--kb-cap-hi);
    cursor: pointer;
  }
  input.cap:hover:not(:disabled) { border-color: var(--line-hover); background: var(--kb-cap-hover); }
  input.cap:focus-visible, .switch:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .cap::-webkit-color-swatch-wrapper { padding: 0; }
  .cap::-webkit-color-swatch { border: 0; border-radius: 3px; box-shadow: 0 0 10px -1px var(--c); }
  .cap::-moz-color-swatch { border: 0; border-radius: 3px; }
  .fx.off .cap::-webkit-color-swatch { box-shadow: none; filter: saturate(0.4) brightness(0.65); }
  /* The health bar's colours are the game's: red, through yellow, to green. */
  .cap.health { position: relative; cursor: default; }
  .cap.health::before {
    content: "";
    position: absolute;
    inset: 4px 5px 8px;
    border-radius: 3px;
    background: linear-gradient(90deg, #ff0000, #ffff00 50%, #00dc28);
  }
  .fx.off .cap.health::before { filter: saturate(0.4) brightness(0.65); }

  /* An on/off checkbox drawn as a switch: it stays a checkbox for keyboards and screen readers. */
  .switch {
    appearance: none;
    position: relative;
    flex: none;
    width: 42px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    background: var(--panel-3);
    cursor: pointer;
    transition: background 0.12s, border-color 0.12s;
  }
  .switch::before {
    content: "";
    position: absolute;
    top: 2px;
    left: 2px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--muted);
    transition: transform 0.12s;
  }
  .switch:checked { background: var(--accent); border-color: var(--accent); }
  .switch:checked::before { background: var(--on-accent); transform: translateX(18px); }
  .switch:disabled { cursor: default; }
  .switch.big { width: 50px; height: 28px; }
  .switch.big::before { width: 22px; height: 22px; }
  .switch.big:checked::before { transform: translateX(22px); }
  @media (prefers-reduced-motion: reduce) {
    .switch, .switch::before { transition: none; }
  }

  .lower { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); align-items: start; gap: 24px 40px; margin-top: 32px; }
  .devices { display: grid; margin: 0; padding: 0; border: 0; }
  .device { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; border-bottom: 1px solid var(--line); }
  .more { display: grid; }
  /* The first summary lines up with the Devices title next to it. */
  .more details { padding-block: 0 12px; border-bottom: 1px solid var(--line); }
  .more details + details { padding-top: 12px; }
  summary { padding-block: 4px; font-weight: 600; cursor: pointer; }
  .more-body { display: grid; gap: 6px; padding-top: 12px; }
  .more-body h3:not(:first-child) { margin-top: 8px; }
  .field { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; }
  input[type="number"] { width: 7rem; }
  .client { display: grid; justify-items: start; gap: 6px; }
  .stack { display: grid; justify-items: start; gap: 6px; font-weight: 600; }
  .stack input { font-weight: 400; min-width: 16rem; }
  .path { overflow-wrap: anywhere; }
  .discovery { display: grid; gap: 6px; }
  .path-row { display: flex; flex-wrap: wrap; gap: 4px 12px; align-items: baseline; }
  .gg-steps { display: grid; gap: 6px; justify-items: start; margin: 0; }
  .gg-steps p, .gg-steps ol { margin: 0; }
  .gg-steps ol { padding-left: 1.25rem; display: grid; gap: 4px; }
  .gs-games { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  .gs-games li { display: flex; flex-wrap: wrap; gap: 4px 12px; align-items: baseline; }
  details, textarea { width: 100%; }
  textarea { font-family: monospace; }
  .bar { margin-top: 24px; position: sticky; bottom: 0; }
  .grow { flex: 1; }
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
  .dialog h2, .dialog p { margin: 0; }
  .dialog h2 { font-size: 1.15rem; }
  .end { justify-content: flex-end; gap: 8px; }
</style>
