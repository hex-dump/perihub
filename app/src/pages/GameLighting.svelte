<script lang="ts">
  import { onMount } from "svelte";
  import { keyboardCaps, capsBounds } from "../lib/keyboardGeometry";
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
  import { watchUnsaved } from "../lib/unsaved.svelte";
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
  // A local colour sample. Never start the hardware preview on hover or focus.
  const caps = keyboardCaps("tkl", "ansi");
  const bounds = capsBounds(caps);
  let sample = $state<EventRow | null>(null);
  const colour = $derived(sample && draft ? draft.events[sample[0]].color : null);

  let dirty = $derived(!!info && JSON.stringify(info.config) !== JSON.stringify(draft));
  watchUnsaved(() => dirty);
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
    <div role="group" class="fx" class:off={!draft.events[event].enabled}
      onpointerenter={() => sample = [event, key]} onfocusin={() => sample = [event, key]}>
      <label class="fx-name">
        <input type="checkbox" bind:checked={draft.events[event].enabled} />
        <span>{t(key)}</span>
      </label>
      <input
        type="color"
        class="cap"
        aria-label={t("gameLighting.eventColour", { label: t(key) })}
        bind:value={draft.events[event].color}
      />
    </div>
  {/if}
{/snippet}

<header class="page-head head">
  <div class="row title grow">
    <h1>{t("gameLighting.title")}</h1>
    <Status kind="experimental" label={t("shell.status.experimental")} chip />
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
  {#if status.listening !== null || status.active || (status.last_game !== null && status.last_seen_secs !== null) || status.gg === "absent"}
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
  {/if}
  {#if status.gg === "running"}
    <p class="notice warn" role="status">{t("gameLighting.ggRunning")}</p>
  {:else if status.gg === "installed"}
    <p class="notice info" role="status">{t("gameLighting.ggInstalled")}</p>
  {/if}
  {#if status.error}<p class="notice error" role="alert">{status.error}</p>{/if}

  <div class="picker">
    <div class="library">
      <h2>{t("gameLighting.games")}</h2>
      <div class="games">
        {#each info.plans as plan (plan.game)}
          {@const [kind, label] = gameState(plan.game)}
          <div class="game" class:picked={picked === plan.game}>
            <button class="pick" aria-pressed={picked === plan.game} aria-controls="game-panel" onclick={() => { picked = plan.game; sample = null; }}>
              <svg class="symbol" viewBox="0 0 32 32" aria-hidden="true">
                {#if plan.game === "cs2"}
                  <circle cx="16" cy="16" r="11"/>
                  <path d="M16 1v9m0 12v9M1 16h9m12 0h9M15 16h2"/>
                {:else}
                  <path d="M4 3l6 2 15 16-4 4L5 9zM18 27l9-9m-4 5 6 6M20 10l5-5 4-1-1 5-5 5M12 19l-5 5m-2-6 9 9m-5-4-6 6"/>
                {/if}
              </svg>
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
            <button class="pick" aria-pressed={picked === "game_sense"} aria-controls="game-panel" onclick={() => { picked = "game_sense"; sample = null; }}>
              <svg class="symbol" viewBox="0 0 32 32" aria-hidden="true">
                <path d="M3 13v6m5-11v16m5-21v26m6-19v12m5-16v20m5-13v6"/>
              </svg>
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

      <p class="muted small hint">{t("gameLighting.pickHint")}</p>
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
    </div>
    <section class="panel" id="game-panel" aria-labelledby="game-panel-title">
      {#if picked === "game_sense"}
        <div class="panel-head">
          <h2 id="game-panel-title">{t("gameLighting.gsCard")}</h2>
        </div>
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
        <div class="panel-head">
          <h2 id="game-panel-title">{t("gameLighting.effectsIn", { game: names[game] })}</h2>
          {#if plan}
            <div class="setup">
              {#if plan.file}
                {#if plan.state === "foreign"}
                  <span class="muted small">{t("gameLighting.foreign")}</span>
                  <code class="path">{plan.file}</code>
                {:else if plan.state === "missing"}
                  <button disabled={busy || dirty || !info.config.enabled || !info.config[plan.game]} onclick={() => act(async () => {
                    if (plan.file) accept(await api.installGameLighting(plan.game, plan.file));
                  })}>{t("gameLighting.install")}</button>
                  <code class="path">{plan.file}</code>
                {:else}
                  {#if plan.state === "outdated"}<span class="muted small">{t("gameLighting.outdated")}</span>{/if}
                  <button class="ghost small" disabled={busy || dirty} onclick={() => act(async () => {
                    if (plan.file) accept(await api.removeGameLighting(plan.game, plan.file));
                  })}>{t("gameLighting.remove")}</button>
                  <details class="small setup-details">
                    <summary>{t("dialogs.notice.details")}</summary>
                    {#if plan.state === "current"}<p class="muted small">{t("gameLighting.current")}</p>{/if}
                    <code class="path">{plan.file}</code>
                  </details>
                {/if}
              {:else}
                <span class="muted small">{t("gameLighting.notFound")}</span>
                {#if plan.text && info.config.enabled && info.config[plan.game]}
                  <details class="setup-details">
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
        </div>
        <div class="fx-columns">
          <fieldset disabled={busy} class="fx-group">
            <legend>{t("gameLighting.shared")}</legend>
            <div class="fx-list">
              <div role="group" class="fx" class:off={!draft.events.health_bar}
                onpointerenter={() => sample = null} onfocusin={() => sample = null}>
                <label class="fx-name">
                  <input type="checkbox" bind:checked={draft.events.health_bar} />
                  <span>{t("gameLighting.healthBar")}</span>
                </label>
                <span class="cap health" aria-hidden="true"></span>
              </div>
              {#each shared as [event, key] (event)}{@render effect(event, key)}{/each}
            </div>
            <p class="muted small fx-note">{t("gameLighting.sharedNote")}</p>
            <figure class="sample" aria-hidden="true">
              <svg viewBox={`0 0 ${bounds.width} ${bounds.height}`}>
                {#each caps as cap (cap.usage)}
                  <g transform={`translate(${cap.x} ${cap.y})`}
                    color={colour ?? `hsl(${Math.round(126 * cap.x / (bounds.width - 1))} 95% 50%)`}>
                    <rect x=".04" y=".05" width={cap.w - .08} height={cap.h - .1} rx=".14" fill="currentColor" opacity=".8" />
                    <rect x=".08" y=".06" width={cap.w - .16} height={cap.h - .21} rx=".11" fill="var(--kb-cap)" />
                    <rect x={cap.w / 2 - .09} y=".33" width=".18" height=".15" rx=".03" fill="currentColor" />
                  </g>
                {/each}
              </svg>
              <figcaption>{sample ? t(sample[1]) : t("gameLighting.healthBar")}
                {#if colour}<code>{colour.toUpperCase()}</code>{/if}
              </figcaption>
            </figure>
          </fieldset>
          <fieldset disabled={busy} class="fx-group">
            <legend>{t("gameLighting.onlyIn", { game: names[game] })}</legend>
            <div class="fx-list">
              {#each only[game] as [event, key] (event)}{@render effect(event, key)}{/each}
            </div>
            <p class="muted small fx-note">{t("gameLighting.newEventsNote")}</p>
          </fieldset>
        </div>
      {/if}
    </section>
  </div>

  <div class="lower">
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
    <div class="help-notes">
      <p class="muted small">{t("gameLighting.intro")}</p>
      <p class="muted small" role="note">
        {t("gameLighting.feedback")}
        <a href={DISCUSSIONS_URL} onclick={(e) => openLink(e, DISCUSSIONS_URL)}>{t("gameLighting.feedbackLink")}</a>
      </p>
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
  .head { margin-bottom: 8px; }
  .title { gap: 12px; flex-wrap: wrap; min-width: 0; }
  .master { max-width: 100%; }
  .live { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; margin: 0 0 8px; color: var(--muted); font-size: 12px; line-height: 1.4; }
  .live:empty { display: none; }
  .notice { margin-top: 10px; }

  .picker {
    display: grid;
    grid-template-columns: clamp(278px, 26%, 344px) minmax(0, 1fr);
    gap: clamp(24px, 3vw, 56px);
    align-items: start;
    margin-top: 12px;
  }
  .library {
    padding: 18px;
    background: var(--panel);
    border-radius: var(--radius);
    min-width: 0;
  }
  .games { margin: 12px -8px; }
  .game {
    display: flex;
    align-items: center;
    gap: 6px;
    border-radius: var(--radius-sm);
    padding-right: 10px;
  }
  .game + .game { margin-top: 4px; }
  .game:hover { background: var(--panel-2); }
  .game.picked { background: var(--panel-3); }
  .game.picked .symbol, .game.picked .game-name { color: var(--accent); }
  .symbol {
    width: 25px;
    height: 25px;
    grid-row: span 2;
    align-self: center;
    color: var(--muted);
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .pick {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 4px 12px;
    padding: 13px 0 13px 10px;
    text-align: left;
    background: transparent;
    border: 0;
    border-radius: inherit;
  }
  .pick:hover:not(:disabled) { background: transparent; }
  .pick :global(.status) { white-space: normal; text-align: left; align-items: flex-start; line-height: 1.3; }
  .game-name { font-size: 14px; font-weight: 650; line-height: 1.3; overflow-wrap: anywhere; }
  .hint { margin-bottom: 22px; }
  .panel { display: grid; min-width: 0; grid-template-columns: minmax(0, 1fr); gap: 12px; }
  .panel-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
  }
  .panel-head h2 { font-size: 20px; }
  .setup {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    min-width: 0;
    max-width: 100%;
  }
  .setup-details { width: auto; max-width: 100%; }
  .setup-details[open] { flex-basis: 100%; }
  .setup-details[open] > :not(summary) { margin-top: 6px; }

  .fx-columns {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 20px 24px;
    align-items: start;
  }
  .fx-group { display: flex; flex-direction: column; min-width: 0; margin: 0; padding: 0; border: 0; }
  .fx-group legend { padding: 0; margin-bottom: 10px; font-size: 15px; font-weight: 600; }
  .fx-list { border-top: 1px solid var(--line); }
  .fx {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    border-bottom: 1px solid var(--line);
  }
  .fx:hover, .fx:focus-within { background: var(--panel); }
  .fx-name {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    min-width: 0;
    min-height: 39px;
    padding-left: 4px;
  }
  .fx-name input { flex: none; margin: 0; }
  .fx-name span { overflow-wrap: anywhere; line-height: 1.35; }
  .fx.off .fx-name span { color: var(--muted); }
  .fx-note { margin-top: 10px; }
  .fx .cap {
    flex: none;
    width: 46px;
    height: 36px;
    padding: 9px 5px;
    border: none;
    background: transparent;
    cursor: pointer;
  }
  input.cap:focus-visible { outline: 2px solid var(--accent); }
  .cap::-webkit-color-swatch-wrapper { padding: 0; }
  .cap::-webkit-color-swatch { border: 1px solid var(--line-strong); border-radius: var(--radius-sm); }
  .cap::-moz-color-swatch { border: 1px solid var(--line-strong); border-radius: var(--radius-sm); }
  .cap.health { cursor: default; }
  .cap.health::before {
    content: "";
    display: block;
    height: 100%;
    border-radius: var(--radius-sm);
    background: linear-gradient(90deg, red, yellow, #00dc28);
  }
  .sample { margin: 18px 0 0; width: min(100%, 340px); }
  .sample svg {
    display: block;
    width: 100%;
    padding: 8px;
    background: var(--kb-case);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .sample figcaption { display: flex; justify-content: space-between; margin-top: 8px; font-size: 12px; color: var(--muted); }
  .lower {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: start;
    gap: 20px 24px;
    margin-top: 28px;
  }
  .devices { display: grid; margin: 0; padding: 0; border: 0; }
  .device { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; border-bottom: 1px solid var(--line); }
  .more { display: grid; min-width: 0; }
  /* The first summary lines up with the Devices title next to it. */
  .more details { padding-block: 0 12px; border-bottom: 1px solid var(--line); }
  .more details + details { padding-top: 12px; }
  summary { padding-block: 4px; font-weight: 600; cursor: pointer; }
  .more-body { display: grid; gap: 6px; padding-top: 12px; }
  .more-body h3:not(:first-child) { margin-top: 8px; }
  .help-notes { display: grid; gap: 8px; }
  .field { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; }
  input[type="number"] { width: 7rem; }
  .client { display: grid; justify-items: start; gap: 6px; }
  .stack { display: grid; justify-items: start; gap: 6px; font-weight: 600; }
  .stack input { font-weight: 400; min-width: 16rem; max-width: 100%; }
  .path { overflow-wrap: anywhere; max-width: 100%; }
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
    border-radius: var(--radius);
    background: var(--panel);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-modal);
  }
  .dialog h2, .dialog p { margin: 0; }
  .dialog h2 { font-size: 1.15rem; }
  .end { justify-content: flex-end; gap: 8px; }

  @media (max-height: 700px) {
    .sample { display: flex; align-items: center; gap: 12px; margin-top: 10px; }
    .sample svg { width: 54%; padding: 5px; }
    .sample figcaption { flex-direction: column; gap: 3px; margin: 0; }
    .fx, .fx-name { min-height: 36px; }
    .library { padding: 12px; }
    .pick { padding-block: 9px; }
  }
  @media (max-width: 820px) {
    .picker, .lower { grid-template-columns: minmax(0, 1fr); }
  }
  @media (max-width: 600px) {
    .fx-columns { grid-template-columns: minmax(0, 1fr); }
  }
</style>
