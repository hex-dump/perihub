<script lang="ts">
  import { onMount } from "svelte";
  import Section from "../components/Section.svelte";
  import { api, errorText, type GameLightingConfig, type GameLightingInfo, type GameLightingStatus, type LightingEvent, type LightingGame } from "../lib/api";
  import { readOnly } from "../lib/readOnly.svelte";

  const names: Record<LightingGame, string> = { cs2: "Counter-Strike 2", dota2: "Dota 2", game_sense: "GameSense" };
  const events: [LightingEvent, string][] = [
    ["damage", "Damage"], ["flashbang", "Flashbang"], ["bomb", "Bomb planted"],
    ["defused", "Bomb defused"], ["exploded", "Bomb exploded"], ["won", "Win"],
    ["lost", "Loss"], ["dead", "Death"],
  ];

  let info = $state<GameLightingInfo>();
  let draft = $state<GameLightingConfig>();
  let status = $state<GameLightingStatus>();
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let dirty = $derived(!!info && JSON.stringify(info.config) !== JSON.stringify(draft));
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

  function select(key: string, selected: boolean) {
    if (draft) draft.devices = selected ? [...draft.devices, key] : draft.devices.filter((value) => value !== key);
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
      notice = "Preview started. The previous lighting returns when it ends.";
    });
  }
</script>

<header class="device-head">
  <h1>Game lighting</h1>
  <p class="muted">Let supported games light your keyboard with health, flashes, the bomb and round results. Everything stays on this computer, and it is off until you turn it on.</p>
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}
{#if notice}<p class="notice ok" role="status">{notice}</p>{/if}
{#if info && draft && status}
  {#if status.gg_present}
    <p class="notice info" role="status">SteelSeries GG or Engine was detected. PeriHub pauses game lighting while it is present.</p>
  {/if}
  {#if status.error}<p class="notice error" role="alert">{status.error}</p>{/if}

  <Section title="Controls">
    <fieldset disabled={busy}>
      <label><input type="checkbox" bind:checked={draft.enabled} /> Let games control lighting</label>
      <label>Local port <input type="number" min="1024" max="65535" step="1" bind:value={draft.port} /></label>
    </fieldset>
    <p class="muted small" role="status">
      {#if status.listening !== null}Listening on <code>127.0.0.1:{status.listening}</code>.{/if}
      {#if status.active} Game lighting is active.{/if}
      {#if status.last_game !== null} Last event from {names[status.last_game]} ({status.last_seen_secs}s ago).{/if}
    </p>
  </Section>

  <Section title="Priority">
    <p class="muted small">
      While a game is sending its state, it wins over PeriHub's lighting and the app profile's lighting on the devices you pick below.
      Mouse profile switching and devices you do not pick carry on as before. When the game goes to a menu, closes, goes quiet for
      30 seconds, or you turn this off, the devices return to the lighting that is selected at that moment, including any change an app profile made meanwhile.
      If SteelSeries GG or Engine is installed or running, game lighting stays paused and PeriHub never competes with it.
    </p>
  </Section>

  <Section title="Games">
    <div class="game-list">
      {#each info.plans as plan (plan.game)}
        <div class="game-row">
          <label><input type="checkbox" bind:checked={draft[plan.game]} disabled={busy} /> {names[plan.game]}</label>
          {#if plan.file}
            <code class="path">{plan.file}</code>
            {#if plan.state === "foreign"}
              <span class="muted small">A different file already uses this name.</span>
            {:else if plan.state === "missing"}
              <button class="tiny" disabled={busy || dirty || !info.config.enabled || !info.config[plan.game]} onclick={() => act(async () => {
                if (plan.file) accept(await api.installGameLighting(plan.game, plan.file));
              })}>Install game config</button>
            {:else}
              <span class="muted small">{plan.state === "current" ? "Configured. Restart the game after installing." : "Config is out of date. Remove it and install it again."}</span>
              <button class="tiny" disabled={busy || dirty} onclick={() => act(async () => {
                if (plan.file) accept(await api.removeGameLighting(plan.game, plan.file));
              })}>Remove game config</button>
            {/if}
          {:else}
            <span class="muted small">Game folder not found in Steam libraries.</span>
            {#if plan.text && info.config.enabled && info.config[plan.game]}
              <details>
                <summary>Manual game config</summary>
                <p class="muted small">
                  Save as <code>gamestate_integration_perihub.cfg</code> in
                  <code>{plan.game === "cs2" ? "game/csgo/cfg" : "game/dota/cfg/gamestate_integration"}</code>.
                  Keep the token private and restart the game.
                </p>
                <textarea readonly aria-label={`${names[plan.game]} game config`} value={plan.text} rows="8"></textarea>
              </details>
            {/if}
          {/if}
        </div>
      {/each}
      <div class="game-row">
        <label>GameSense client ID <input type="text" maxlength="64" placeholder="Disabled when empty" bind:value={draft.gamesense} disabled={busy} /></label>
        <span class="muted small">Set the same ID and local address in your client. Supports the HEALTH event. Clients that require SteelSeries discovery cannot connect automatically.</span>
      </div>
    </div>
  </Section>

  <Section title="Devices">
    {#if status.devices.length}
      <fieldset disabled={busy}>
        {#each status.devices as device (device.key)}
          <label>
            <input type="checkbox" checked={draft.devices.includes(device.key)} onchange={(e) => select(device.key, e.currentTarget.checked)} />
            {device.label}
          </label>
        {/each}
      </fieldset>
    {:else}
      <p class="muted">No eligible keyboard connected.</p>
    {/if}
    <p class="muted small">Supported paths use volatile lighting. The Apex 3 TKL resumes its PeriHub lighting or app preset. First-generation Apex Pro, Apex 7, Apex 7 TKL and Apex 5 return to onboard lighting.</p>
  </Section>

  <Section title="Effects">
    <fieldset disabled={busy} class="effects">
      <label><input type="checkbox" bind:checked={draft.events.health_bar} /> Health bar</label>
      {#each events as [event, label] (event)}
        <div class="effect">
          <label><input type="checkbox" bind:checked={draft.events[event].enabled} /> {label}</label>
          <input type="color" aria-label={`${label} colour`} bind:value={draft.events[event].color} />
        </div>
      {/each}
    </fieldset>
  </Section>

  <div class="actions">
    <button disabled={busy || !dirty || !Number.isInteger(draft.port) || draft.port < 1024 || draft.port > 65535} onclick={save}>Save settings</button>
    {#if status.error && !dirty}<button disabled={busy} onclick={save}>Retry listener</button>{/if}
    <button disabled={busy || dirty || readOnly.on || !info.config.enabled || status.gg_present || status.active || !status.devices.some((device) => info?.config.devices.includes(device.key))} onclick={preview}>Preview lighting</button>
  </div>
{:else if busy}
  <p class="muted">Loading game lighting…</p>
{:else}
  <button onclick={load}>Try again</button>
{/if}

<style>
  header p { margin-top: 0.4rem; }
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
</style>
