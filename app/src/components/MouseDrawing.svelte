<script lang="ts" module>
  // Our own drawings, one for each shape of mouse, where every button is an element called "button0", "button1"…
  // in the order of the mouse's own slots, and "button0-at" is where the line to its label starts, if not its center.
  const files = import.meta.glob<string>("../assets/mice/*.svg", { query: "?raw", import: "default" });

  const DRAWINGS: Record<string, number[]> = {
    "g502-x": [0xc098, 0x409f, 0xc099, 0xc095, 0x4099],
    "g502-hero": [0xc08b, 0xc07d, 0xc332, 0xc08d, 0x407f],
    "g402": [0xc07e],
    "g-pro": [0xc085, 0xc08c, 0xc084, 0xc092, 0xc09d],
    "g305": [0x4074],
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

  /** The other brands, by model name: only the models that have the shell of the one that was drawn. */
  const MODELS: [RegExp, string][] = [
    [/DeathAdder V[34]/, "deathadder-v3"],
    [/DeathAdder (?!V2)/, "deathadder"],
    [/Viper V3/, "viper-v3"],
    [/Basilisk V3/, "basilisk"],
    [/Cobra/, "cobra"],
    [/Naga Left/, "naga-left"],
    [/Naga (X|Trinity)/, "naga"],
    [/Naga V2 Pro/, "naga-v2-pro"],
    [/Rival 3( |$)/, "rival-3"],
    [/Rival 6[05]0/, "rival-600"],
    [/Rival 7[01]0/, "rival-700"],
    [/Aerox 3/, "aerox-3"],
    [/Sensei (310|TEN)/, "sensei"],
  ];

  /** A Logitech mouse that is asleep has only its name: "G502 X PLUS" is drawn as "g502-x". */
  const named = (model: string) => {
    const slug = model.toLowerCase().replaceAll(" ", "-") + "-";
    return Object.keys(DRAWINGS).filter((n) => slug.startsWith(n + "-")).sort((a, b) => b.length - a.length)[0];
  };

  export const nameOf = (productId: number, model = "") =>
    Object.keys(DRAWINGS).find((n) => DRAWINGS[n].includes(productId)) ?? MODELS.find(([name]) => name.test(model))?.[1] ?? named(model) ?? "generic";

  /**
   * The mice that have a second drawing, "<name>-side.svg", from their left, and the buttons that are picked on it because
   * they hardly show from above. The PRO mice have the same side.
   */
  const SIDES: Record<string, [drawing: string, buttons: number[]]> = {
    "g502-x": ["g502-x", [3, 4, 5]],
    "g502-hero": ["g502-hero", [3, 4, 5]],
    "g402": ["g402", [3, 4, 5]],
    "g604": ["g604", [3, 4, 5, 6, 7, 8]],
    "g603": ["g603", [3, 4]],
    "mx518": ["mx518", [3, 4]],
    "g303-shroud": ["g303-shroud", [3, 4]],
    "g-pro-wireless": ["pro", [3, 4]],
    "g-pro-x-superlight": ["pro", [3, 4]],
    "pro-2": ["pro", [3, 4]],
    "pro-x-2": ["pro", [3, 4]],
    "pro-x-2-dex": ["pro-x-2-dex", [3, 4]],
    "g-pro": ["g-pro", [3, 4]],
    "g305": ["g305", [3, 4]],
    "g304-x": ["g304-x", [3, 4]],
    "g309": ["g309", [3, 4]],
    "g403": ["g403", [3, 4]],
    "g900": ["g900", [3, 4]],
    "rival-3": ["rival-3", []],
    "aerox-3": ["aerox-3", []],
    "rival-700": ["rival-700", []],
    "sensei": ["sensei", []],
  };
  export const sideButtons = (productId: number) => SIDES[nameOf(productId)]?.[1] ?? [];
  export const hasSide = (productId: number, model?: string) => nameOf(productId, model) in SIDES;

  export function drawingOf(productId: number, side: boolean, model?: string): string {
    const name = nameOf(productId, model);
    return `../assets/mice/${side ? `${SIDES[name][0]}-side` : name}.svg`;
  }

  async function load(productId: number, side: boolean, model?: string): Promise<string> {
    return (await files[drawingOf(productId, side, model)]()).replace(/<\/?svg[^>]*>/g, "");
  }
</script>

<script lang="ts">
  import { G502_HERO } from "../lib/keys";
  import { startLiveCycleSync } from "../lib/mouseCycleSync";
  import { HEIGHT, place, STUB, WIDTH, type Point, type Spot } from "../lib/mouseLabels";
  import type { MouseLights } from "../lib/mouseLights";

  interface Props {
    productId: number;
    /** For the brands other than Logitech, whose product ids are not in the list. */
    model?: string;
    /** Without buttons to choose, only the mouse is drawn. */
    count?: number;
    /** The mouse from its left, with only its side buttons. */
    side?: boolean;
    lights?: MouseLights;
    /** Whether the profile shown is active on a wired mouse (enables live RGB cycle phase sync). */
    activeProfile?: boolean;
    /** Height of the mouse in pixels. */
    height?: number;
    selected?: number;
    hovered?: number | null;
    /** Where the labels go, once the drawing is measured. */
    spots?: Spot[];
    onpick?: (button: number) => void;
    /** A right click on a button. */
    onmenu?: (e: MouseEvent, button: number) => void;
    onhover?: (button: number | null) => void;
    /** Something is dragged over a button of the drawing, or dropped on it. */
    ondragto?: (e: DragEvent, button: number | null) => void;
    ondropon?: (e: DragEvent, button: number | null) => void;
  }
  let { productId, model, count = 0, side = false, lights, activeProfile = false, height = HEIGHT, selected = -1, hovered = null, spots = $bindable([]), onpick, onmenu, onhover, ondragto, ondropon }: Props = $props();

  const drawingId = $props.id();
  const syncedCycleId = `mouse-cycle-sync-${drawingId}`;
  let art = $state("");
  const canAnimateCycle = $derived(productId === G502_HERO);
  const logoCycle = $derived(canAnimateCycle ? lights?.cycle?.logo : undefined);
  const mainCycle = $derived(canAnimateCycle ? lights?.cycle?.main : undefined);
  const syncedCycle = $derived(Boolean(logoCycle && mainCycle && logoCycle.periodMs === mainCycle.periodMs));
  /** The logo and the lights once more, above the shading of the shell: a light has no shadow on it. */
  const glow = $derived(
    lights?.logo || lights?.main || logoCycle || mainCycle
      ? (art.match(/<path class="m-(logo|light)[^>]*>/g) ?? []).join("")
      : "",
  );
  let host = $state<SVGGElement>();
  let syncedFill = $state<SVGRectElement>();
  let fit = $state("");
  const width = $derived((WIDTH * height) / HEIGHT);
  /** More room below when the labels need it. */
  const tall = $derived(Math.max(height, ...spots.map((s) => s.y + 28)));

  $effect(() => {
    let current = true;
    load(productId, side, model).then((a) => current && (art = a));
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
    const scale = Math.min((height - 8) / d.height, (width - 40) / d.width);
    const left = (width - d.width * scale) / 2 - d.x * scale;
    const top = (height - d.height * scale) / 2 - d.y * scale;
    fit = `translate(${left} ${top}) scale(${scale})`;
    const points = Array.from({ length: count }, (_, i): Point | null => {
      const el = find(`button${i}-at`) ?? find(`button${i}`) ?? null;
      const b = el && box(el);
      return b && { x: left + (b.x + b.w / 2) * scale, y: top + (b.y + b.h / 2) * scale };
    });
    const beside = sideButtons(productId);
    spots = side ? place(points, beside, [], height) : place(points, undefined, beside, height);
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

  $effect(() => {
    if (!activeProfile || !canAnimateCycle || !syncedCycle || !logoCycle || !syncedFill) return;
    return startLiveCycleSync({ element: syncedFill, periodMs: logoCycle.periodMs });
  });

  const buttonAt = (e: Event) => {
    const id = (e.target as Element).closest(".key")?.id;
    return id ? Number(id.slice(6)) : null;
  };
</script>

<!-- The labels beside it are the buttons to use with a keyboard or a screen reader. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<svg {width} height={tall} viewBox="0 0 {width} {tall}" aria-hidden="true" style:--logo={lights?.logo} style:--light={lights?.main}
  onclick={(e) => { const b = buttonAt(e); if (b !== null) onpick?.(b); }}
  oncontextmenu={(e) => { if (!onmenu) return; e.preventDefault(); const b = buttonAt(e); if (b !== null) onmenu(e, b); }}
  onpointermove={(e) => onhover?.(buttonAt(e))} onpointerleave={() => onhover?.(null)}
  ondragover={(e) => ondragto?.(e, buttonAt(e))} ondrop={(e) => ondropon?.(e, buttonAt(e))}>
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
    <filter id="mouse-glow" x="-30%" y="-30%" width="160%" height="160%" color-interpolation-filters="sRGB">
      <feGaussianBlur stdDeviation="5" result="halo" />
      <feMerge><feMergeNode in="halo" /><feMergeNode in="SourceGraphic" /></feMerge>
    </filter>
    <linearGradient id="mouse-cycle">
      <stop offset="0" stop-color="#ff4d4d" /><stop offset=".25" stop-color="#ffd23f" /><stop offset=".5" stop-color="#3ddc84" />
      <stop offset=".75" stop-color="#3fa9ff" /><stop offset="1" stop-color="#c65cff" />
    </linearGradient>
    {#if syncedCycle && glow}
      <mask
        id={syncedCycleId}
        class="cycle-sync-mask"
        maskUnits="userSpaceOnUse"
        maskContentUnits="userSpaceOnUse"
        x="0"
        y="0"
        {width}
        height={tall}
        style:--logo-cycle-opacity={String(logoCycle!.opacity)}
        style:--main-cycle-opacity={String(mainCycle!.opacity)}
      >
        <!-- Blur only the static silhouettes. The changing colour is painted once through both. -->
        <g filter="url(#mouse-glow)"><g transform={fit}>{@html glow}</g></g>
      </mask>
    {/if}
  </defs>
  <g class="lit"><g class="art" bind:this={host} transform={fit}>{@html art}</g></g>
  {#if glow}
    <g
      class={["glow", { "cycle-sync": syncedCycle, "cycle-logo": Boolean(logoCycle) && !syncedCycle, "cycle-main": Boolean(mainCycle) && !syncedCycle }]}
      style:--logo-cycle-period={logoCycle && !syncedCycle ? `${logoCycle.periodMs}ms` : undefined}
      style:--main-cycle-period={mainCycle && !syncedCycle ? `${mainCycle.periodMs}ms` : undefined}
      style:--logo-cycle-opacity={logoCycle && !syncedCycle ? String(logoCycle.opacity) : undefined}
      style:--main-cycle-opacity={mainCycle && !syncedCycle ? String(mainCycle.opacity) : undefined}
    >
      {#if syncedCycle}
        <rect
          bind:this={syncedFill}
          class="cycle-sync-fill"
          x="0"
          y="0"
          {width}
          height={tall}
          mask={`url(#${syncedCycleId})`}
          pointer-events="none"
          style:--cycle-period={`${logoCycle!.periodMs}ms`}
        />
      {:else}
        <g transform={fit}>{@html glow}</g>
      {/if}
    </g>
  {/if}
  {#each [...spots].sort((a, b) => Number(a.button === selected) - Number(b.button === selected)) as s (s.button)}
    {#if s.at}
      <g class="lead" class:on={s.button === selected} class:over={s.button === hovered}>
        <path d="M{s.side === 'left' ? 0 : width} {s.y}H{s.side === 'left' ? STUB : width - STUB}L{s.at.x} {s.at.y}" />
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
  /* On a pale mouse the wheel and the buttons need a lighter tone than their gaps. */
  :global([data-theme="light"]) svg { --m-key: color-mix(in srgb, var(--kb-cap) 82%, var(--text)); }
  .lit { filter: url(#mouse-volume); }
  /* On a pale mouse that shading turns into dirty edges. */
  :global([data-theme="light"]) .lit { filter: drop-shadow(0 8px 12px rgb(20 20 18 / .22)); }
  .art { stroke: var(--kb-plate); stroke-width: 2; stroke-linejoin: round; }
  .art :global(.m-body) { fill: var(--m-body); }
  .art :global(.m-shell) { fill: var(--m-shell); }
  .art :global(.m-key-top) { fill: var(--m-key); }
  .art :global(.m-gap) { fill: var(--kb-plate); }
  .art :global(.m-logo) { fill: var(--m-key); stroke: none; }
  .art :global(.m-logo.line) { fill: none; stroke: var(--m-key); stroke-width: 4.4; stroke-linecap: round; }
  .art :global(.m-light) { display: none; }
  .glow { pointer-events: none; }
  .glow:not(.cycle-sync) { filter: url(#mouse-glow); }
  .glow :global(.m-logo) { fill: var(--logo, none); }
  .glow :global(.m-logo.line) { fill: none; stroke: var(--logo, none); stroke-width: 4.4; stroke-linecap: round; }
  .glow :global(.m-light) { fill: none; stroke: var(--light, none); stroke-width: 4; stroke-linecap: round; }
  .cycle-sync-mask :global(.m-logo) { fill: #fff; stroke: none; opacity: var(--logo-cycle-opacity, 1); }
  .cycle-sync-mask :global(.m-logo.line) { fill: none; stroke: #fff; stroke-width: 4.4; stroke-linecap: round; opacity: var(--logo-cycle-opacity, 1); }
  .cycle-sync-mask :global(.m-light) { fill: none; stroke: #fff; stroke-width: 4; stroke-linecap: round; opacity: var(--main-cycle-opacity, 1); }
  .cycle-sync-fill { color: #ff0000; fill: currentColor; pointer-events: none; animation: mouse-rgb-cycle var(--cycle-period) linear infinite; }
  .glow.cycle-logo :global(.m-logo) { fill: currentColor; opacity: var(--logo-cycle-opacity, 1); animation: mouse-rgb-cycle var(--logo-cycle-period) linear infinite; }
  .glow.cycle-logo :global(.m-logo.line) { fill: none; stroke: currentColor; opacity: var(--logo-cycle-opacity, 1); animation: mouse-rgb-cycle var(--logo-cycle-period) linear infinite; }
  .glow.cycle-main :global(.m-light) { fill: none; stroke: currentColor; opacity: var(--main-cycle-opacity, 1); animation: mouse-rgb-cycle var(--main-cycle-period) linear infinite; }
  @keyframes mouse-rgb-cycle {
    0% { color: #ff0000; }
    16.6667% { color: #ffff00; }
    33.3333% { color: #00ff00; }
    50% { color: #00ffff; }
    66.6667% { color: #0000ff; }
    83.3333% { color: #ff00ff; }
    100% { color: #ff0000; }
  }
  @media (prefers-reduced-motion: reduce) {
    .cycle-sync-fill,
    .glow.cycle-logo :global(.m-logo),
    .glow.cycle-logo :global(.m-logo.line),
    .glow.cycle-main :global(.m-light) { animation: none; }
    .glow.cycle-logo :global(.m-logo) { fill: var(--logo, url(#mouse-cycle)); }
    .glow.cycle-logo :global(.m-logo.line) { stroke: var(--logo, url(#mouse-cycle)); }
    .glow.cycle-main :global(.m-light) { stroke: var(--light, url(#mouse-cycle)); }
  }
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
