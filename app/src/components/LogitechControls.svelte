<script lang="ts">
  // The wheels, buttons and Easy-Switch of a Logitech device PeriHub knows by its features, such as the MX
  // Master 3S (HID++ 0x2110 SmartShift, 0x2121 high-resolution wheel, 0x2150 thumb wheel, 0x1b04 buttons,
  // 0x1814 Easy-Switch). Changes are experimental: they go to the device's RAM, and PeriHub sets them again
  // every time the device connects. Easy-Switch is only read: switching would take the device away.
  import { api, errorText, type ButtonRule, type ControlChange, type LogitechLive, type MouseControl } from "../lib/api";
  import { controlName } from "../lib/logitechFeatures";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { readOnly } from "../lib/readOnly.svelte";
  import LogitechActions from "./LogitechActions.svelte";
  import NoWarranty from "./NoWarranty.svelte";
  import Status from "./Status.svelte";

  interface Props {
    receiverId: number;
    slot: number;
    /** The device's name, such as "MX Master 3S For Business". */
    name: string;
    /** "mouse", "keyboard"… */
    kind: string;
    live: LogitechLive;
    /** PeriHub has the device open (it answers). */
    open: boolean;
    /** Reads the device again once a change is done. */
    changed: () => Promise<void>;
  }

  let { receiverId, slot, name, kind, live, open, changed }: Props = $props();

  const controls = $derived(live.controls!);
  const changeable = $derived(!!live.controls_changeable && open);
  const saved = $derived(live.saved_controls);
  const anySaved = $derived(
    live.restore_available || !!saved &&
      (saved.smartshift !== null ||
        saved.high_resolution !== null ||
        saved.wheel_inverted !== null ||
        saved.thumb_inverted !== null ||
        saved.remaps.length > 0 || !!saved.actions?.length),
  );
  /** The "No warranty" box is asked once per model, apart from the DPI's. */
  const warrantyKey = $derived(`controls:${name}`);

  // What the page shows for each setting, from what the device reports until the user changes it.
  let freeSpin = $state<boolean | null>(null);
  let threshold = $state<number | null>(null);
  let alwaysRatchet = $state<boolean | null>(null);
  let highRes = $state<boolean | null>(null);
  let wheelInverted = $state<boolean | null>(null);
  let thumbInverted = $state<boolean | null>(null);

  $effect(() => {
    const s = controls.smartshift;
    if (s && freeSpin === null) {
      freeSpin = s.free_spin;
      alwaysRatchet = s.threshold === 255;
      threshold = s.threshold === 255 ? s.default_threshold || 10 : s.threshold;
    }
    const w = controls.hires_wheel;
    if (w && highRes === null) {
      highRes = w.high_resolution;
      wheelInverted = w.inverted;
    }
    if (controls.thumbwheel && thumbInverted === null) thumbInverted = controls.thumbwheel.inverted;
  });

  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  /** The change waiting for the "No warranty" box. */
  let pending = $state<(() => void) | null>(null);
  let understood = $state(false);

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
    // Shown again from what the device reports now.
    freeSpin = highRes = thumbInverted = null;
  }

  function guarded(task: () => void) {
    if (busy || readOnly.on || !changeable) return;
    if (noWarrantyAccepted(warrantyKey)) task();
    else pending = task;
  }

  function send(change: ControlChange, label: string) {
    guarded(() => run("Sending it to the " + kind + "…", () => api.logitechSetControl(receiverId, slot, change), label));
  }

  function saveRules(rules: ButtonRule[]) {
    guarded(() => run("Updating button actions…", () => api.logitechSetActions(receiverId, slot, rules), "Button rules saved."));
  }

  function confirm() {
    const p = pending;
    pending = null;
    understood = false;
    acceptNoWarranty(warrantyKey);
    if (!readOnly.on && changeable) p?.();
  }

  function setWheel() {
    if (freeSpin === null || threshold === null) return;
    const value = alwaysRatchet ? 255 : Math.round(threshold);
    send({ kind: "smart_shift", free_spin: freeSpin, threshold: value }, "The wheel's ratchet is set.");
  }

  function setScroll() {
    if (highRes === null || wheelInverted === null) return;
    send({ kind: "hires_wheel", high_resolution: highRes, inverted: wheelInverted }, "The wheel's scrolling is set.");
  }

  function setThumb() {
    if (thumbInverted === null) return;
    send({ kind: "thumbwheel", inverted: thumbInverted }, "The thumb wheel is set.");
  }

  function remap(control: MouseControl, to: number) {
    const done = to === control.cid ? `${controlName(control.cid)} does its own action again.` : `${controlName(control.cid)} now does ${controlName(to)}.`;
    send({ kind: "remap", control: control.cid, to }, done);
  }

  function reset() {
    run(
      "Putting the " + kind + "'s own settings back…",
      () => api.logitechResetControls(receiverId, slot),
      "The wheels and buttons are back to what they were when the " + kind + " connected.",
    );
  }

  const diverted = (c: MouseControl) => c.reporting !== null && (c.reporting & 0x15) !== 0;
  const thresholdOk = $derived(threshold !== null && threshold >= 1 && threshold <= 254);
</script>

<section class="card">
  <h2>
    Wheels and buttons
    {#if live.controls_changeable}
      <Status kind="experimental" label="Experimental" chip />
    {:else}
      <Status kind="readonly" label="Read-only" chip />
    {/if}
  </h2>
  {#if !open}
    <p class="muted">The {name} is asleep: move it or turn it on to change its wheels and buttons.</p>
  {:else if live.controls_changeable}
    <p class="small muted">
      PeriHub changes these in the {kind}'s RAM and sets them again every time it connects, while PeriHub is running.
      Nobody has tried them on such a {kind} yet. A program that also sets them, such as Logi Options+ or Solaar, may
      undo PeriHub's.
    </p>
  {:else}
    <p class="small muted">PeriHub reads these and does not change them on this {kind}.</p>
  {/if}

  {#if controls.smartshift}
    {@const s = controls.smartshift}
    <h3>Scroll wheel ratchet (SmartShift)</h3>
    <p class="small muted">
      Now: {s.free_spin ? "free spin" : s.threshold === 255 ? "ratchet, always" : `ratchet, spins freely past ${s.threshold}`}
      (the {kind}'s default threshold is {s.default_threshold}).
    </p>
    {#if changeable}
      <div class="row field">
        <select bind:value={freeSpin} disabled={!!busy} aria-label="Wheel mode">
          <option value={false}>Ratchet</option>
          <option value={true}>Free spin</option>
        </select>
        {#if freeSpin === false}
          <label class="row inline">
            <input type="checkbox" bind:checked={alwaysRatchet} disabled={!!busy} /> Always ratchet
          </label>
          {#if !alwaysRatchet}
            <label class="row inline">
              Spins freely past
              <input type="number" min="1" max="254" step="1" bind:value={threshold} disabled={!!busy} aria-label="SmartShift threshold" />
            </label>
          {/if}
        {/if}
        <button class="primary" disabled={!!busy || readOnly.on || (freeSpin === false && !alwaysRatchet && !thresholdOk)} onclick={setWheel}>
          Set the ratchet
        </button>
      </div>
      <p class="small muted">A lower threshold lets the wheel spin freely at a slower flick (1 to 254).</p>
    {/if}
  {/if}

  {#if controls.hires_wheel}
    {@const w = controls.hires_wheel}
    <h3>Scrolling</h3>
    <p class="small muted">
      Now: high resolution {w.high_resolution ? "on" : "off"} ({w.multiplier} steps per notch),
      {w.inverted ? "scrolls the other way" : "normal direction"}{w.ratchet !== null
        ? `, ratchet switch ${w.ratchet ? "ratcheted" : "free"}`
        : ""}.
      {#if w.diverted}Another program, such as Logi Options+, takes the wheel's movement now.{/if}
    </p>
    {#if changeable}
      <div class="row field">
        <label class="row inline"><input type="checkbox" bind:checked={highRes} disabled={!!busy} /> High resolution</label>
        {#if w.has_invert}
          <label class="row inline">
            <input type="checkbox" bind:checked={wheelInverted} disabled={!!busy} /> Scroll the other way
          </label>
        {/if}
        <button class="primary" disabled={!!busy || readOnly.on} onclick={setScroll}>Set scrolling</button>
      </div>
      <p class="small muted">
        If scrolling becomes much faster or slower with high resolution, turn it off: the system does not handle it.
      </p>
    {/if}
  {/if}

  {#if controls.thumbwheel}
    {@const t = controls.thumbwheel}
    <h3>Thumb wheel</h3>
    <p class="small muted">
      Now: {t.inverted ? "scrolls the other way" : "normal direction"}.
      {#if t.diverted}Another program, such as Logi Options+, takes the thumb wheel's movement now.{/if}
    </p>
    {#if changeable}
      <div class="row field">
        <label class="row inline">
          <input type="checkbox" bind:checked={thumbInverted} disabled={!!busy} /> Scroll the other way
        </label>
        <button class="primary" disabled={!!busy || readOnly.on} onclick={setThumb}>Set the thumb wheel</button>
      </div>
    {/if}
  {/if}

  {#if controls.controls.length}
    <h3>Buttons</h3>
    <table class="buttons">
      <tbody>
        {#each controls.controls as control (control.cid)}
          <tr>
            <th scope="row">{controlName(control.cid)}</th>
            <td>
              {#if changeable && control.targets.length}
                <select
                  aria-label={`What ${controlName(control.cid)} does`}
                  value={control.mapped_to}
                  disabled={!!busy || readOnly.on}
                  onchange={(e) => remap(control, Number((e.currentTarget as HTMLSelectElement).value))}
                >
                  {#each control.targets as target (target)}
                    <option value={target}>{target === control.cid ? "Its own action" : controlName(target)}</option>
                  {/each}
                </select>
              {:else if control.mapped_to !== control.cid}
                Does {controlName(control.mapped_to)}
              {:else}
                <span class="muted">{control.targets.length ? "Its own action" : "Fixed"}</span>
              {/if}
              {#if live.taken_buttons?.includes(control.cid)}<span class="small muted"> · handled by PeriHub</span>{:else if diverted(control)}<span class="small muted"> · taken by another program</span>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="small muted">
      A button can do what another button of the same group does, as the {kind} lists them. The left click is never
      changed.
    </p>
  {/if}

  {#if changeable && live.actions_changeable}
    <LogitechActions eligible={live.software_buttons ?? []} controls={controls.controls} rules={saved?.actions ?? []} taken={live.taken_buttons ?? []}
      disabled={!!busy || readOnly.on || !!pending} dpi={live.dpi !== null} save={saveRules} />
  {/if}
  {#if live.buttons_waiting}<p role="status">Software buttons waiting: {live.buttons_waiting}</p>{/if}
  {#if live.controls_error}<p class="notice error" role="alert">{live.controls_error}</p>{/if}
  {#each controls.read_errors as problem}<p class="notice error">{problem}</p>{/each}

  {#if open && (changeable || live.restore_available) && anySaved}
    <div class="row end">
      <button disabled={!!busy || readOnly.on} onclick={reset}>Back to the device's own wheels and buttons</button>
    </div>
  {/if}
  {#if busy}
    <p class="muted small" role="status">{busy}</p>
  {:else if message}
    <p class="saved small" role="status">{message}</p>
  {/if}
  {#if pending}
    <div class="ask col">
      <p>
        <b>Change the wheels and buttons of the {name}?</b> Nobody has tried this on such a {kind} yet. PeriHub only sends
        what the {kind} itself says it accepts, and nothing is written to its memory as far as Logitech's documents and
        other programs tell: turning it off and on again should bring its own settings back.
      </p>
      <NoWarranty device={`Logitech ${name}`} bind:accepted={understood} />
      <div class="row end">
        <button onclick={() => ((pending = null), (understood = false))}>Cancel</button>
        <button class="primary" disabled={!understood || readOnly.on} onclick={confirm}>Change it</button>
      </div>
    </div>
  {/if}
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
</section>

<style>
  h2 {
    margin: 0 0 12px;
    font-size: 1rem;
  }

  h3 {
    margin: 14px 0 6px;
    font-size: 0.9rem;
  }

  .card {
    margin-top: 16px;
  }

  .field {
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
    margin-bottom: 6px;
  }

  .inline {
    gap: 6px;
    align-items: center;
  }

  .field input[type="number"] {
    width: 80px;
  }

  .buttons {
    border-collapse: collapse;
    margin-bottom: 8px;
  }

  .buttons th {
    text-align: left;
    font-weight: normal;
    color: var(--muted);
    padding: 4px 24px 4px 0;
  }

  .buttons td {
    padding: 4px 0;
  }

  .ask {
    gap: 10px;
    margin-top: 12px;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
    margin-top: 10px;
  }

  p {
    margin: 0 0 10px;
  }
</style>
