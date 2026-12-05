<script lang="ts">
  import type { SoftwareButtonAction, ButtonRule, MouseControl } from "../lib/api";
  import { CONSUMER_KEYS, MOUSE_CLICKS, MODIFIERS, keyLabel } from "../lib/keys";
  import { controlName } from "../lib/logitechFeatures";
  import { stepLabel } from "../lib/macros";

  let { eligible, controls, rules, taken, disabled, dpi, save }: {
    eligible: number[]; controls: MouseControl[]; rules: ButtonRule[]; taken: number[]; disabled: boolean; dpi: boolean;
    save: (rules: ButtonRule[]) => void;
  } = $props();

  const available = $derived(controls.filter(c => eligible.includes(c.cid) && c.reporting !== null &&
    (!(c.reporting & 0x15) || taken.includes(c.cid))));
  let cid = $state(0);
  const control = $derived(available.find(c => c.cid === cid) ?? available[0]);
  let app = $state("");
  let gesture = $state<NonNullable<ButtonRule["gesture"]> | "press">("press");
  let type = $state<SoftwareButtonAction["type"]>("keys");
  let key = $state(0x06);
  let modifiers = $state<number[]>([]);
  let usage = $state(0xcd);
  let buttons = $state(4);
  let shift = $state(800);
  let cycle = $state("800, 1600");

  function action(): SoftwareButtonAction {
    switch (type) {
      case "keys": return { type, modifiers: modifiers.reduce((m, bit) => m | bit, 0), key };
      case "media": return { type, usage };
      case "mouse": return { type, buttons };
      case "dpi_shift": return { type, dpi: shift };
      case "dpi_cycle": return { type, values: cycle.split(",").map(v => Number(v.trim())) };
      case "nothing": return { type };
    }
  }

  function describe(a: SoftwareButtonAction) {
    switch (a.type) {
      case "keys": return stepLabel({ ...a, type: "key_down" });
      case "media": return stepLabel({ ...a, type: "consumer_down" });
      case "mouse": return stepLabel({ ...a, type: "mouse_down" });
      case "dpi_shift": return `${a.dpi} DPI`;
      case "dpi_cycle": return `Cycle DPI · ${a.values.join(", ")}`;
      case "nothing": return "Do nothing";
    }
  }

  function assign() {
    if (!control) return;
    const rule: ButtonRule = { control: control.cid, app: app.trim().toLowerCase() || null,
      gesture: control.cid === 0xc3 && (control.flags & 0x100) && gesture !== "press" ? gesture : null, action: action() };
    save([...rules.filter(r => !(r.control === rule.control && r.gesture === rule.gesture && r.app === rule.app)), rule]);
  }
</script>

<h3>Software button actions</h3>
<p class="small muted">A button assigned here is handled by PeriHub while it runs. Leave the app blank for every app, or use the name shown in App profiles:
  then PeriHub takes the button only while that app is in focus, and in other apps it keeps its own action.</p>
{#each rules as r, i}
  <p>{controlName(r.control)} · {r.gesture ?? "press"} · {r.app ?? "All apps"} · {describe(r.action)}
    <button {disabled} onclick={() => save(rules.filter((_, n) => n !== i))}>Remove rule</button>
  </p>
{/each}
{#if control}
  <fieldset {disabled}>
    <label>Button <select value={control.cid} onchange={e => {cid = Number(e.currentTarget.value); gesture = "press";}}>
      {#each available as c}<option value={c.cid}>{controlName(c.cid)}</option>{/each}
    </select></label>
    {#if control.cid === 0xc3 && (control.flags & 0x100)}
      <label>Gesture <select bind:value={gesture}>
        {#each ["press", "tap", "up", "down", "left", "right"] as g}<option value={g}>{g}</option>{/each}
      </select></label>
    {/if}
    <label>App <input bind:value={app} placeholder="All apps" /></label>
    <label>Action <select bind:value={type}>
      <option value="keys">Keyboard shortcut</option><option value="media">Media key</option>
      <option value="mouse">Mouse click</option><option value="nothing">Do nothing</option>
      {#if dpi}<option value="dpi_shift">DPI shift</option><option value="dpi_cycle">Cycle DPI</option>{/if}
    </select></label>
    {#if type === "keys"}
      {#each MODIFIERS as m}<label><input type="checkbox" value={m.bit} bind:group={modifiers} /> {m.label}</label>{/each}
      <label>Key <select bind:value={key}>{#each Array.from({length: 98}, (_, n) => n + 4) as k}
        <option value={k}>{keyLabel(k)}</option>{/each}</select></label>
    {:else if type === "media"}
      <label>Media key <select bind:value={usage}>{#each CONSUMER_KEYS as k}<option value={k.usage}>{k.label}</option>{/each}</select></label>
    {:else if type === "mouse"}
      <label>Mouse click <select bind:value={buttons}>{#each MOUSE_CLICKS as c}<option value={1 << (c.button - 1)}>{c.label}</option>{/each}</select></label>
    {:else if type === "dpi_shift"}
      <label>DPI <input type="number" min="1" max="65535" bind:value={shift} /></label>
    {:else if type === "dpi_cycle"}
      <label>DPI values, separated by commas <input bind:value={cycle} /></label>
    {/if}
    <button onclick={assign}>Assign action</button>
  </fieldset>
{/if}

<style>
  fieldset { display: flex; flex-wrap: wrap; gap: 0.75rem; align-items: center; padding: 0; border: 0; }
  h3 { font-size: 0.9rem; }
</style>
