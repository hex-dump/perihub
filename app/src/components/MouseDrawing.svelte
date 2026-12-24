<script lang="ts" module>
  // Our own drawings, one for each shape of mouse, where every button is an element called "button0", "button1"…
  // in the order of the mouse's own slots, and "button0-at" is where the line to its label starts, if not its center.
  const files = import.meta.glob<string>("../assets/mice/*.svg", { query: "?raw", import: "default" });

  const DRAWINGS: Record<string, number[]> = {
    "g502-x": [0xc098, 0x409f, 0xc099, 0xc095, 0x4099],
    "g502-hero": [0xc08b, 0xc07d, 0xc332, 0xc08d, 0x407f],
    "g402": [0xc07e],
    "g-pro": [0xc085, 0xc08c, 0xc084, 0xc092, 0xc09d, 0x4074],
    "g-pro-wireless": [0xc088, 0x4079],
    "g-pro-x-superlight": [0xc094, 0x4093],
    "g304-x": [0xc0a7, 0x40bc],
    "g309": [0x40b1, 0xb03c],
    "pro-2": [0xc09a, 0x40a8],
    "pro-x-2": [0xc09b, 0x40a9],
    "pro-x-2-dex": [0xc0a0, 0x40b8],
    "g303": [0xc07f, 0xc080],
    "g303-shroud": [0xc097, 0x409e],
    "g403": [0xc083, 0xc08f, 0xc082, 0x405d, 0xc087, 0x4070, 0xc090, 0x4086],
    "g603": [0x406c],
    "g604": [0xb024, 0x4085],
    "g705": [0xc096, 0x409d],
    "g900": [0xc081, 0x4053, 0xc086, 0x4067, 0xc091, 0x4087],
    "mx518": [0xc08e],
  };

  const nameOf = (productId: number) => Object.keys(DRAWINGS).find((n) => DRAWINGS[n].includes(productId)) ?? "generic";

  /**
   * The mice that have a second drawing, "<name>-side.svg", from their left, and the buttons that are picked on it because
   * they hardly show from above. The PRO mice have the same side.
   */
  const SIDES: Record<string, [drawing: string, buttons: number[]]> = {
    "g502-x": ["g502-x", [3, 4, 5]],
    "g502-hero": ["g502-hero", [3, 4, 5]],
    "g-pro-wireless": ["pro", [3, 4]],
    "g-pro-x-superlight": ["pro", [3, 4]],
    "pro-2": ["pro", [3, 4]],
    "pro-x-2": ["pro", [3, 4]],
    "pro-x-2-dex": ["pro-x-2-dex", [3, 4]],
    "g-pro": ["g-pro", [3, 4]],
    "g304-x": ["g304-x", [3, 4]],
    "g309": ["g309", [3, 4]],
    "g403": ["g403", [3, 4]],
    "g900": ["g900", [3, 4]],
  };
  export const sideButtons = (productId: number) => SIDES[nameOf(productId)]?.[1] ?? [];

  export function drawingOf(productId: number, side: boolean): string {
    const name = nameOf(productId);
    return `../assets/mice/${side ? `${SIDES[name][0]}-side` : name}.svg`;
  }

  async function load(productId: number, side: boolean): Promise<string> {
    return (await files[drawingOf(productId, side)]()).replace(/<\/?svg[^>]*>/g, "");
  }
</script>

<script lang="ts">
  import { HEIGHT, place, WIDTH, type Point, type Spot } from "../lib/mouseLabels";

  interface Props {
    productId: number;
    count: number;
    /** The mouse from its left, with only its side buttons. */
    side?: boolean;
    selected: number;
    hovered: number | null;
    /** Where the labels go, once the drawing is measured. */
    spots: Spot[];
    onpick: (button: number) => void;
    onhover: (button: number | null) => void;
  }
  let { productId, count, side = false, selected, hovered, spots = $bindable(), onpick, onhover }: Props = $props();

  let art = $state("");
  let host = $state<SVGGElement>();
  let fit = $state("");
  const height = $derived(Math.max(HEIGHT, ...spots.map((s) => s.y + 28)));

  $effect(() => {
    let current = true;
    load(productId, side).then((a) => current && (art = a));
    return () => (current = false);
  });

  /** The box of an element in the drawing's own units, whatever groups it is in. */
  function box(el: SVGGraphicsElement) {
    const b = el.getBBox();
    const m = host!.getCTM()!.inverse().multiply(el.getCTM()!);
    const p = [[b.x, b.y], [b.x + b.width, b.y], [b.x, b.y + b.height], [b.x + b.width, b.y + b.height]]
      .map(([x, y]) => new DOMPoint(x, y).matrixTransform(m));
    const x = Math.min(...p.map((q) => q.x)), y = Math.min(...p.map((q) => q.y));
    return { x, y, w: Math.max(...p.map((q) => q.x)) - x, h: Math.max(...p.map((q) => q.y)) - y };
  }

  const find = (id: string) => host?.querySelector<SVGGraphicsElement>(`[id="${id}"]`);

  $effect(() => {
    if (!art || !host) return;
    // Nothing is drawn, and nothing can be measured, in the tests.
    if (!host.getBBox) return;
    const d = host.getBBox();
    const scale = Math.min((HEIGHT - 8) / d.height, (WIDTH - 40) / d.width);
    const left = (WIDTH - d.width * scale) / 2 - d.x * scale;
    const top = (HEIGHT - d.height * scale) / 2 - d.y * scale;
    fit = `translate(${left} ${top}) scale(${scale})`;
    const points = Array.from({ length: count }, (_, i): Point | null => {
      const el = find(`button${i}-at`) ?? find(`button${i}`) ?? null;
      const b = el && box(el);
      return b && { x: left + (b.x + b.w / 2) * scale, y: top + (b.y + b.h / 2) * scale };
    });
    const beside = sideButtons(productId);
    spots = side ? place(points, beside) : place(points).filter((s) => !beside.includes(s.button));
  });

  $effect(() => {
    void art;
    for (let i = 0; i < count; i++) {
      const el = find(`button${i}`);
      el?.classList.add("key");
      el?.classList.toggle("on", i === selected);
      el?.classList.toggle("over", i === hovered);
    }
  });

  const buttonAt = (e: Event) => {
    const id = (e.target as Element).closest(".key")?.id;
    return id ? Number(id.slice(6)) : null;
  };
</script>

<!-- The labels beside it are the buttons to use with a keyboard or a screen reader. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<svg width={WIDTH} {height} viewBox="0 0 {WIDTH} {height}" aria-hidden="true"
  onclick={(e) => { const b = buttonAt(e); if (b !== null) onpick(b); }}
  onpointermove={(e) => onhover(buttonAt(e))} onpointerleave={() => onhover(null)}>
  <defs>
    <!-- Light from the top left on the rounded shape of the mouse, and a thin edge of light on each button. -->
    <filter id="mouse-volume" x="-20%" y="-10%" width="140%" height="130%" color-interpolation-filters="sRGB">
      <feGaussianBlur in="SourceAlpha" stdDeviation="13" result="round" />
      <feDiffuseLighting in="round" surfaceScale="16" diffuseConstant="1.25" lighting-color="#fff" result="light"><feDistantLight azimuth="236" elevation="52" /></feDiffuseLighting>
      <feComposite in="SourceGraphic" in2="light" operator="arithmetic" k1="1.15" result="lit" />
      <feComposite in="lit" in2="SourceAlpha" operator="in" result="body" />
      <feDropShadow in="SourceAlpha" dx="0" dy="10" stdDeviation="12" flood-color="#000" flood-opacity=".55" result="shadow" />
      <feMerge><feMergeNode in="shadow" /><feMergeNode in="body" /></feMerge>
    </filter>
  </defs>
  <g class="lit"><g class="art" bind:this={host} transform={fit}>{@html art}</g></g>
  {#each [...spots].sort((a, b) => Number(a.button === selected) - Number(b.button === selected)) as s (s.button)}
    {#if s.at}
      <g class="lead" class:on={s.button === selected} class:over={s.button === hovered}>
        <path d="M{s.side === 'left' ? 0 : WIDTH} {s.y}H{s.side === 'left' ? 18 : WIDTH - 18}L{s.at.x} {s.at.y}" />
        <circle cx={s.at.x} cy={s.at.y} r="3" />
      </g>
    {/if}
  {/each}
</svg>

<style>
  svg {
    --m-body: color-mix(in srgb, var(--kb-cap-mod) 93%, var(--text));
    --m-shell: color-mix(in srgb, var(--kb-cap) 89%, var(--text));
    --m-key: color-mix(in srgb, var(--kb-cap) 62%, var(--text));
    display: block;
    overflow: visible;
  }
  .lit { filter: url(#mouse-volume); }
  /* On a pale mouse that shading turns into dirty edges. */
  :global([data-theme="light"]) .lit { filter: drop-shadow(0 8px 12px rgb(20 20 18 / .22)); }
  .art { stroke: var(--kb-plate); stroke-width: 2; stroke-linejoin: round; }
  .art :global(.m-body) { fill: var(--m-body); }
  .art :global(.m-shell) { fill: var(--m-shell); }
  .art :global(.m-key-top) { fill: var(--m-key); }
  .art :global(.m-gap) { fill: var(--kb-plate); }
  .art :global(.m-logo) { fill: var(--m-key); stroke: none; }
  .art :global(.m-seam), .art :global(.m-ridges), .art :global(.m-dots) { fill: none; pointer-events: none; }
  .art :global(.m-ridges) { stroke-width: 1.4; opacity: .55; }
  .art :global(.m-dots) { stroke-width: 4; stroke-linecap: round; }
  .art :global(.m-at) { visibility: hidden; }
  .art :global(.key) { cursor: pointer; }
  .art :global(.key.over), .art :global(.key.over *) { fill: var(--line-hover) !important; }
  .art :global(.key.on), .art :global(.key.on *) { fill: var(--accent) !important; }
  .lead { pointer-events: none; }
  .lead path { fill: none; stroke: var(--faint); stroke-opacity: .75; }
  .lead circle { fill: var(--text); stroke: var(--kb-plate); }
  .lead.over path { stroke: var(--muted); }
  .lead.on path { stroke: var(--accent); stroke-width: 1.6; }
  .lead.on circle { fill: var(--on-accent); stroke: var(--accent); stroke-width: 2; }
</style>
