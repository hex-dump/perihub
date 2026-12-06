<script lang="ts">
  // The G keys, M keys and MR key of a Logitech keyboard such as the G915 (0x8010, 0x8020, 0x8030):
  // while PeriHub runs, the keyboard tells it when they are pressed and PeriHub runs the software
  // macro the user gave each key. Everything stays in the keyboard's RAM; the keys go back to what
  // they did when PeriHub stops or when the user turns it off. Experimental: the "No warranty" box
  // comes first.
  import {
    api,
    errorText,
    type GKeySettings,
    type LogitechLive,
    type SoftwareMacro,
    type UnsupportedReceiverDevice,
  } from "../lib/api";
  import { softSummary } from "../lib/macros";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { readOnly } from "../lib/readOnly.svelte";
  import NoWarranty from "./NoWarranty.svelte";

  interface Props {
    receiverId: number;
    device: UnsupportedReceiverDevice;
    live: LogitechLive;
    /** Called after every change, to read the keyboard again. */
    changed: () => Promise<void>;
  }

  let { receiverId, device, live, changed }: Props = $props();

  const name = $derived(device.name ?? "keyboard");
  const gkeys = $derived(live.gkeys!);
  const info = $derived(gkeys.info);
  const bankCount = $derived(Math.max(1, info.m_keys));
  const warrantyKey = $derived(`gkeys:${name}`);

  let macros = $state<SoftwareMacro[]>([]);
  let selectedBank = $state(0);
  let banks = $state<number[][]>([]);
  let mr = $state(0);
  let busy = $state<string | null>(null);
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  let waiting = $state<(() => void) | null>(null);
  let understood = $state(false);
  let loaded = false;

  $effect(() => {
    api
      .softMacros()
      .then((res) => {
        macros = res.macros;
      })
      .catch(() => {
        macros = [];
      });
  });

  function padBanks(saved: number[][], rows: number, cols: number): number[][] {
    return Array.from({ length: rows }, (_, b) =>
      Array.from({ length: cols }, (_, g) => saved[b]?.[g] ?? 0),
    );
  }

  $effect(() => {
    if (loaded || !gkeys) return;
    loaded = true;
    banks = padBanks(gkeys.settings.banks, bankCount, info.g_keys);
    mr = gkeys.settings.mr ?? 0;
  });

  function draftSettings(enabled: boolean): GKeySettings {
    return {
      enabled,
      banks: padBanks(banks, bankCount, info.g_keys),
      mr: info.mr ? mr : 0,
    };
  }

  async function run(label: string, task: () => Promise<void>, done: string) {
    busy = label;
    error = message = null;
    try {
      await task();
      message = done;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
    await changed();
  }

  function guarded(action: () => void) {
    if (noWarrantyAccepted(warrantyKey)) action();
    else waiting = action;
  }

  function confirm() {
    const action = waiting;
    waiting = null;
    understood = false;
    acceptNoWarranty(warrantyKey);
    action?.();
  }

  function save() {
    guarded(() => {
      const next = draftSettings(true);
      run(
        gkeys.settings.enabled ? "Saving the G keys…" : "Taking the G keys…",
        () => api.logitechSetGkeys(receiverId, device.slot, next),
        gkeys.settings.enabled ? "G key assignments saved." : `PeriHub now gets the G keys of the ${name}.`,
      );
    });
  }

  function giveBack() {
    const next = draftSettings(false);
    run(
      "Giving the G keys back…",
      () => api.logitechSetGkeys(receiverId, device.slot, next),
      `The ${name} has its G keys back, also at the next start.`,
    );
  }

  function macroLabel(m: SoftwareMacro): string {
    return m.name ? `${m.name} (${softSummary(m)})` : softSummary(m);
  }
</script>

<div class="col gkeys">
  {#if readOnly.on}
    <div class="notice info">
      Read-only mode is on: PeriHub does not take the {name}'s G keys. Turn it off in Settings or the tray to use them.
    </div>
  {/if}

  {#if gkeys.active}
    <p class="status" role="status">
      <b>PeriHub gets the G keys</b>
      {#if info.m_keys > 0}· M{gkeys.bank}{/if}
      · {gkeys.presses} {gkeys.presses === 1 ? "press" : "presses"}
      {#if gkeys.last}<span class="muted">· last: {gkeys.last}</span>{/if}
    </p>
  {:else if gkeys.settings.enabled}
    <p class="small muted" role="status">
      <b>PeriHub gets these G keys at every start</b>, and whenever the {name} connects.
      {#if gkeys.waiting}Not now: {gkeys.waiting}.{/if}
    </p>
  {:else}
    <p class="small muted">
      PeriHub can get the {info.g_keys} G keys{info.m_keys ? `, ${info.m_keys} M keys` : ""}{info.mr ? " and MR key" : ""}
      while it runs, and run a software macro on each press. Nothing is written to the keyboard's memory: the keys go back
      to what they did when PeriHub stops.
    </p>
  {/if}

  {#if info.m_keys > 1}
    <div class="row banks" role="tablist" aria-label="M key sets">
      {#each Array.from({ length: info.m_keys }, (_, i) => i) as idx (idx)}
        <button
          type="button"
          role="tab"
          aria-selected={selectedBank === idx}
          class:active={selectedBank === idx}
          onclick={() => (selectedBank = idx)}
        >
          M{idx + 1}{#if gkeys.active && gkeys.bank === idx + 1} · on{/if}
        </button>
      {/each}
    </div>
  {/if}

  {#if banks[selectedBank]}
    <div class="grid">
      {#each Array.from({ length: info.g_keys }, (_, i) => i) as g (g)}
        <label class="row key-row">
          <span class="key-name">G{g + 1}</span>
          <select
            bind:value={banks[selectedBank][g]}
            disabled={!!busy}
            aria-label={`G${g + 1}${info.m_keys > 1 ? ` (M${selectedBank + 1})` : ""}`}
          >
            <option value={0}>Nothing</option>
            {#each macros as m (m.key)}
              <option value={m.key}>{macroLabel(m)}</option>
            {/each}
          </select>
        </label>
      {/each}
      {#if info.mr}
        <label class="row key-row">
          <span class="key-name">MR</span>
          <select bind:value={mr} disabled={!!busy} aria-label="MR">
            <option value={0}>Nothing</option>
            {#each macros as m (m.key)}
              <option value={m.key}>{macroLabel(m)}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>
  {/if}

  {#if macros.length === 0}
    <p class="small muted">No software macros yet: add them on the Macros page, then pick one for each key here.</p>
  {/if}

  <div class="row actions">
    <button class="primary" disabled={!!busy || readOnly.on} onclick={save}>
      {gkeys.settings.enabled ? "Save G keys" : "Use the G keys"}
    </button>
    {#if gkeys.settings.enabled}
      <button disabled={!!busy || (gkeys.active && readOnly.on)} onclick={giveBack}>
        {gkeys.active ? "Give the G keys back" : "Stop using them"}
      </button>
    {/if}
    <span class="grow"></span>
    {#if busy}
      <span class="muted small" role="status">{busy}</span>
    {:else if message}
      <span class="saved small" role="status">{message}</span>
    {/if}
  </div>

  {#if waiting}
    <div class="ask col">
      <p>
        <b>Use the G keys of the {name}?</b> Nobody has tried this on such a keyboard yet. Nothing is written to its
        memory: turning it off or closing PeriHub puts the keys back as they were.
      </p>
      <NoWarranty device={`Logitech ${name}`} bind:accepted={understood} />
      <div class="row end">
        <button onclick={() => ((waiting = null), (understood = false))}>Cancel</button>
        <button class="primary" disabled={!understood || readOnly.on} onclick={confirm}>Continue</button>
      </div>
    </div>
  {/if}

  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
</div>

<style>
  .gkeys {
    gap: 12px;
  }

  p {
    margin: 0;
  }

  .banks {
    gap: 6px;
  }

  .banks button.active {
    border-color: var(--accent);
    color: var(--accent);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 8px 16px;
  }

  .key-row {
    gap: 8px;
    align-items: center;
  }

  .key-name {
    min-width: 2.5ch;
    font-weight: 600;
  }

  .key-row select {
    flex: 1;
    min-width: 0;
  }

  .actions {
    gap: 8px;
    align-items: center;
  }

  .saved {
    color: var(--ok);
  }

  .ask {
    gap: 10px;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
  }
</style>
