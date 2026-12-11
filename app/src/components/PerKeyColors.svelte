<script lang="ts">
  // A keyboard's colours per LED, for its per-key lighting mode, as a grid of rows and columns: LED i is in row
  // i / columns, column i % columns. Keys are named where a source names the position; the rest by row and column.
  import type { KeyAction, PeripheralLimits } from "../lib/api";
  import { keyActionLabel } from "../lib/keys";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    colors: string[];
    /** Missing: shown, not changed. */
    limits: PeripheralLimits["key_colors"];
    editable: boolean;
    disabled: boolean;
    onchange: (index: number, color: string) => void;
    onfill: (color: string) => void;
    /** The name of the mode that shows them, when the keyboard calls it something else than EVision does. */
    mode?: string;
    /** Said elsewhere on the page (under the drawn keyboard): the line on the mode, and Set every LED. */
    bare?: boolean;
  }

  let { colors, limits, editable, disabled, onchange, onfill, mode, bare = false }: Props = $props();

  /** Without limits the keyboard gave no map: the rows of OpenRGB's EVision matrix are 21 wide. */
  const columns = $derived(limits?.columns ?? 21);
  const canChange = $derived(editable && !!limits);
  const hasUnnamed = $derived(!!limits?.keys.some((k) => !k));
  let fill = $state("#ffffff");

  const SHORT: Record<string, string> = {
    "Caps Lock": "Caps",
    Space: "Spc",
    Pause: "Pau",
    "Num Lock": "Num",
    "Num Enter": "N↵",
    "R Shift": "RShf",
    "R Ctrl": "RCtl",
    "R Alt": "RAlt",
    "Alt Gr": "AltG",
    Shift: "Shf",
    Enter: "↵",
    "ANSI \\": "\\",
    "ISO \\": "\\",
    "ISO #": "#",
  };

  function capText(key: KeyAction | null | undefined): string {
    if (!key) return "";
    const label = keyActionLabel(key);
    if (SHORT[label]) return SHORT[label];
    if (label.startsWith("Num ")) return `N${label.slice(4)}`;
    return label;
  }

  /** Contrasting text colour for a #rrggbb swatch background. */
  function ink(hex: string): string {
    if (!/^#[0-9a-fA-F]{6}$/.test(hex)) return "#ffffff";
    const r = parseInt(hex.slice(1, 3), 16);
    const g = parseInt(hex.slice(3, 5), 16);
    const b = parseInt(hex.slice(5, 7), 16);
    return 0.299 * r + 0.587 * g + 0.114 * b > 140 ? "#111111" : "#ffffff";
  }

  function name(i: number): string {
    const where = t("devices.perKey.position", { row: Math.floor(i / columns) + 1, column: (i % columns) + 1 });
    const key = limits?.keys[i];
    return key ? t("devices.perKey.named", { name: keyActionLabel(key), where }) : t("devices.perKey.led", { n: i + 1, where });
  }
</script>

{#if !bare}
  <p class="muted small">
    {mode ? t("devices.perKey.introMode", { mode }) : t("devices.perKey.intro")}{#if limits} {limits.note}{/if}
  </p>
{/if}
<div class="grid-wrap">
  <div class="grid" style:--cols={columns} style:grid-template-columns="repeat({columns}, minmax(0, 1fr))">
    {#each colors as color, i (i)}
      {@const key = limits?.keys[i]}
      {@const cap = capText(key)}
      {#if canChange}
        <label class="cell" class:named={!!key} class:disabled style:background={color} style:color={ink(color)} title={name(i)}>
          <input type="color" class="picker" aria-label={name(i)} value={color}
            {disabled} onchange={(e) => onchange(i, e.currentTarget.value)} />
          {#if cap}<span class="cap" aria-hidden="true">{cap}</span>{/if}
        </label>
      {:else}
        <span class="cell" class:named={!!key} role="img" aria-label={t("devices.perKey.cell", { name: name(i), color })} title={t("devices.perKey.cell", { name: name(i), color })}
          style:background={color} style:color={ink(color)}>
          {#if cap}<span class="cap" aria-hidden="true">{cap}</span>{/if}
        </span>
      {/if}
    {/each}
  </div>
</div>
{#if hasUnnamed}
  <p class="muted small legend">{t("devices.perKey.unnamedLegend")}</p>
{/if}
{#if canChange && !bare}
  <div class="row fill">
    <input type="color" aria-label={t("devices.perKey.fillLabel")} bind:value={fill} {disabled} />
    <button {disabled} onclick={() => onfill(fill)}>{t("devices.perKey.fill")}</button>
  </div>
{/if}

<style>
  .grid-wrap {
    overflow-x: auto;
    padding-bottom: 2px;
  }

  .grid {
    display: grid;
    gap: 3px;
    min-width: calc(var(--cols) * 28px);
    max-width: calc(var(--cols) * 38px);
  }

  .cell {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    aspect-ratio: 1;
    min-width: 0;
    padding: 1px;
    border: 1px dashed var(--line);
    border-radius: 4px;
    cursor: pointer;
    opacity: 0.45;
    overflow: hidden;
    user-select: none;
  }

  .cell.disabled,
  span.cell {
    cursor: default;
  }

  /* A position a source names is a key: drawn at full strength with a solid border, the others fainter and dashed. */
  .cell.named {
    border-style: solid;
    opacity: 1;
  }

  .picker {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: inherit;
    padding: 0;
    border: 0;
  }

  .cell:has(.picker:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .cap {
    font-size: 0.62rem;
    font-weight: 600;
    line-height: 1;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  .legend {
    margin-top: 6px;
  }

  .fill {
    gap: 8px;
    align-items: center;
    margin-top: 8px;
  }
</style>
