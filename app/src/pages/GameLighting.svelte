<script lang="ts">
  import { onMount } from "svelte";
  import NoWarranty from "../components/NoWarranty.svelte";
  import Section from "../components/Section.svelte";
  import Status from "../components/Status.svelte";
  import {
    api,
    errorText,
    type GameLightingConfig,
    type GameLightingDevice,
    type GameLightingInfo,
    type GameLightingStatus,
    type LightingEvent,
    type LightingGame,
  } from "../lib/api";
  import { trapFocus } from "../lib/focusTrap";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { readOnly } from "../lib/readOnly.svelte";

  const DISCUSSIONS_URL = "https://github.com/hex-dump/perihub/discussions";
  const STEELSERIES = "SteelSeries";
  const names: Record<LightingGame, string> = { cs2: "Counter-Strike 2", dota2: "Dota 2", game_sense: "GameSense" };
  const events: [LightingEvent, MessageKey][] = [
    ["damage", "gameLighting.event.damage"],
    ["flashbang", "gameLighting.event.flashbang"],
    ["bomb", "gameLighting.event.bomb"],
    ["defused", "gameLighting.event.defused"],
    ["exploded", "gameLighting.event.exploded"],
    ["won", "gameLighting.event.won"],
    ["lost", "gameLighting.event.lost"],
    ["dead", "gameLighting.event.dead"],
  ];

  let info = $state<GameLightingInfo>();
  let draft = $state<GameLightingConfig>();
  let status = $state<GameLightingStatus>();
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let asking = $state<GameLightingDevice | null>(null);
  let understood = $state(false);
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

  function openFeedback(event: Event) {
    event.preventDefault();
    error = "";
    api.openSupportLink(DISCUSSIONS_URL).catch((e) => (error = errorText(e)));
  }

  function save() {
    const config = draft;
    if (config && Number.isInteger(config.port)) {
      return act(async () => accept(await api.setGameLighting($state.snapshot(config))));
    }
  }

  function preview() {
    return act(async () => {
      await api.previewGameLighting();
      notice = t("gameLighting.previewStarted");
    });
  }
</script>

<svelte:window onkeydown={keydown} />

<header class="device-head">
  <div class="row title">
    <h1>{t("gameLighting.title")}</h1>
    <Status kind="experimental" label={t("shell.status.experimental")} chip />
  </div>
  <p class="muted">{t("gameLighting.intro")}</p>
</header>

<p class="notice info feedback" role="note">
  {t("gameLighting.feedback")}
  <a href={DISCUSSIONS_URL} onclick={openFeedback}>{t("gameLighting.feedbackLink")}</a>
</p>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}
{#if notice}<p class="notice ok" role="status">{notice}</p>{/if}
{#if info && draft && status}
  {#if status.gg === "running"}
    <p class="notice warn" role="status">{t("gameLighting.ggRunning")}</p>
  {:else if status.gg === "installed"}
    <p class="notice info" role="status">{t("gameLighting.ggInstalled")}</p>
  {:else}
    <p class="notice ok" role="status">{t("gameLighting.ggAbsent")}</p>
  {/if}
  {#if status.error}<p class="notice error" role="alert">{status.error}</p>{/if}

  <Section title={t("gameLighting.controls")}>
    <fieldset disabled={busy}>
      <label><input type="checkbox" bind:checked={draft.enabled} /> {t("gameLighting.enabled")}</label>
      <label>{t("gameLighting.port")} <input type="number" min="1024" max="65535" step="1" bind:value={draft.port} /></label>
    </fieldset>
    <p class="muted small" role="status">
      {#if status.listening !== null}{t("gameLighting.listening", { address: `127.0.0.1:${status.listening}` })}{/if}
      {#if status.active} {t("gameLighting.active")}{/if}
      {#if status.last_game !== null && status.last_seen_secs !== null} {t("gameLighting.lastEvent", { game: names[status.last_game], seconds: status.last_seen_secs })}{/if}
    </p>
  </Section>

  <Section title={t("gameLighting.priority")}>
    <p class="muted small">{t("gameLighting.priorityBody")}</p>
  </Section>

  <Section title={t("gameLighting.games")}>
    <div class="game-list">
      {#each info.plans as plan (plan.game)}
        <div class="game-row">
          <label><input type="checkbox" bind:checked={draft[plan.game]} disabled={busy} /> {names[plan.game]}</label>
          {#if plan.file}
            <code class="path">{plan.file}</code>
            {#if plan.state === "foreign"}
              <span class="muted small">{t("gameLighting.foreign")}</span>
            {:else if plan.state === "missing"}
              <button class="tiny" disabled={busy || dirty || !info.config.enabled || !info.config[plan.game]} onclick={() => act(async () => {
                if (plan.file) accept(await api.installGameLighting(plan.game, plan.file));
              })}>{t("gameLighting.install")}</button>
            {:else}
              <span class="muted small">{plan.state === "current" ? t("gameLighting.current") : t("gameLighting.outdated")}</span>
              <button class="tiny" disabled={busy || dirty} onclick={() => act(async () => {
                if (plan.file) accept(await api.removeGameLighting(plan.game, plan.file));
              })}>{t("gameLighting.remove")}</button>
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
      {/each}
      <div class="game-row">
        <label>
          {t("gameLighting.gamesenseId")}
          <input type="text" maxlength="64" placeholder={t("gameLighting.gamesensePlaceholder")} bind:value={draft.gamesense} disabled={busy} />
        </label>
        <span class="muted small">{t("gameLighting.gamesenseNote")}</span>
        {#if status.gg !== "absent"}
          <span class="muted small">{t("gameLighting.gamesenseOff")}</span>
        {/if}
      </div>
    </div>
  </Section>

  <Section title={t("gameLighting.devices")}>
    {#if status.devices.length}
      <fieldset disabled={busy}>
        {#each status.devices as device (device.key)}
          <label>
            <input
              type="checkbox"
              checked={draft.devices.includes(device.key)}
              onchange={(e) => toggleDevice(device, e.currentTarget)}
            />
            {device.experimental ? t("gameLighting.experimentalDevice", { label: device.label }) : device.label}
          </label>
        {/each}
      </fieldset>
    {:else}
      <p class="muted">{t("gameLighting.noDevices")}</p>
    {/if}
    <p class="muted small">{t("gameLighting.devicesNote")}</p>
  </Section>

  <Section title={t("gameLighting.effects")}>
    <fieldset disabled={busy} class="effects">
      <label><input type="checkbox" bind:checked={draft.events.health_bar} /> {t("gameLighting.healthBar")}</label>
      {#each events as [event, key] (event)}
        <div class="effect">
          <label><input type="checkbox" bind:checked={draft.events[event].enabled} /> {t(key)}</label>
          <input type="color" aria-label={t("gameLighting.eventColour", { label: t(key) })} bind:value={draft.events[event].color} />
        </div>
      {/each}
    </fieldset>
  </Section>

  <div class="actions">
    <button disabled={busy || !dirty || !Number.isInteger(draft.port) || draft.port < 1024 || draft.port > 65535} onclick={save}>{t("gameLighting.save")}</button>
    {#if status.error && !dirty}<button disabled={busy} onclick={save}>{t("gameLighting.retry")}</button>{/if}
    <button disabled={!canPreview} onclick={preview}>{t("gameLighting.preview")}</button>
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
  .title { gap: 12px; flex-wrap: wrap; align-items: center; }
  header p { margin-top: 0.4rem; }
  .feedback { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: baseline; }
  fieldset { display: flex; flex-wrap: wrap; align-items: center; gap: 0.6rem 1.4rem; padding: 0; border: 0; }
  label { display: inline-flex; gap: 0.45rem; align-items: center; }
  input[type="number"] { width: 7rem; }
  .game-list { display: grid; gap: 1rem; }
  .game-row { display: grid; justify-items: start; gap: 0.4rem; }
  .path { overflow-wrap: anywhere; }
  details, textarea { width: 100%; }
  textarea { font-family: monospace; }
  .effects { display: grid; grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr)); }
  .effect { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; }
  .actions { display: flex; gap: 0.5rem; margin-block: 1rem 2rem; }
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
