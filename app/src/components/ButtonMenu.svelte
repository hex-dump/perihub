<script lang="ts">
  // What a right click on a button of the mouse opens. Nothing here writes to the mouse: it changes the profile on
  // the page, which is saved with its own button.
  import { onMount, untrack } from "svelte";
  import type { ButtonAction } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  interface Props {
    x: number;
    y: number;
    /** The button, and what every one of its layer does now. */
    button: number;
    list: ButtonAction[];
    /** What the button does in the mouse, and what it does from the factory (null until the mouse says it). */
    saved?: ButtonAction;
    original: ButtonAction | null;
    copied: ButtonAction | null;
    /** The other profiles it can be given to, and whether they keep a left click then. */
    targets: { number: number; name: string; allowed: boolean }[];
    /** The layer needs its left click. */
    needsClick: boolean;
    code: (button: number) => string;
    describe: (action: ButtonAction) => string;
    onchange: (action: ButtonAction) => void;
    oncopy: (action: ButtonAction) => void;
    onswap: (other: number) => void;
    onshare: (profiles: number[]) => void;
    /** The button pointed at in the list to swap with, to light it up on the drawing. */
    onpoint: (button: number | null) => void;
    onclose: () => void;
  }

  let { x, y, button, list, saved, original, copied, targets, needsClick, code, describe, onchange, oncopy, onswap, onshare, onpoint, onclose }: Props = $props();

  const same = (a: ButtonAction | null | undefined, b: ButtonAction | null | undefined) => JSON.stringify(a) === JSON.stringify(b);
  const isClick = (a: ButtonAction) => a.type === "mouse" && a.button === 1;
  const action = $derived(list[button]);
  const onlyClick = $derived(needsClick && isClick(action) && list.filter(isClick).length === 1);

  let menu = $state<HTMLElement>();
  let sub = $state<HTMLElement>();
  let shown = $state<"swap" | "share" | null>(null);
  const back = document.activeElement as HTMLElement | null;

  const enabled = (box: HTMLElement) => [...box.querySelectorAll<HTMLElement>("button:not([aria-disabled=true])")];

  /** Inside the window: on the other side of `left` when there is no room to its right. */
  function place(box: HTMLElement, right: number, left: number, top: number) {
    const { width, height } = box.getBoundingClientRect();
    box.style.left = `${Math.max(8, right + width > innerWidth - 8 ? left - width : right)}px`;
    box.style.top = `${Math.max(8, Math.min(top, innerHeight - height - 8))}px`;
  }

  onMount(() => {
    place(menu!, x, x, y);
    enabled(menu!)[0]?.focus({ preventScroll: true });
    return () => {
      onpoint(null);
      back?.isConnected && back.focus({ preventScroll: true });
    };
  });

  $effect(() => {
    if (!sub || !shown) return;
    const from = menu!.getBoundingClientRect();
    place(sub, from.right + 4, from.left - 4, untrack(() => opener()!.getBoundingClientRect().top - 7));
  });

  const opener = () => menu?.querySelector<HTMLElement>("[aria-expanded=true]");

  function open(which: typeof shown) {
    shown = which;
    onpoint(null);
  }

  function enter(which: typeof shown) {
    open(which);
    requestAnimationFrame(() => sub && enabled(sub)[0]?.focus());
  }

  function done(change: () => void) {
    change();
    onclose();
  }

  function keydown(e: KeyboardEvent) {
    const box = sub?.contains(document.activeElement) ? sub : menu!;
    const items = enabled(box);
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "Escape" || e.key === "Tab") onclose();
    else if (e.key === "ArrowDown") items[(i + 1) % items.length]?.focus();
    else if (e.key === "ArrowUp") items.at(i <= 0 ? -1 : i - 1)?.focus();
    else if (e.key === "ArrowRight" && items[i]?.ariaHasPopup) items[i].click();
    else if (e.key === "ArrowLeft" && box === sub) {
      opener()?.focus();
      open(null);
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function outside(e: Event) {
    if (!menu?.contains(e.target as Node) && !sub?.contains(e.target as Node)) onclose();
  }
</script>

<svelte:window onkeydowncapture={keydown} onpointerdown={outside} onblur={onclose} onresize={onclose} onwheel={outside} />

{#snippet item(icon: IconName, label: string, hint: string, off: boolean, run: () => void)}
  <button role="menuitem" aria-disabled={off} onpointerenter={() => open(null)} onclick={() => off || done(run)}>
    <Icon name={icon} size={17} /><span>{label}</span> <small>{hint}</small>
  </button>
{/snippet}

{#snippet more(icon: IconName, label: string, which: "swap" | "share")}
  <button role="menuitem" aria-haspopup="menu" aria-expanded={shown === which} onpointerenter={() => open(which)} onclick={() => enter(which)}>
    <Icon name={icon} size={17} /><span>{label}</span> <small></small><Icon name="right" size={16} />
  </button>
{/snippet}

<div class="ctx" role="menu" tabindex="-1" aria-label={code(button)} bind:this={menu} oncontextmenu={(e) => e.stopPropagation()}>
  <header><b>{code(button)}</b>{describe(action)}</header>
  {#if saved && !same(saved, action)}{@render item("undo", t("mouse.menu.undo"), describe(saved), false, () => onchange(saved))}{/if}
  {@render item("restore", t("mouse.menu.original"), original && !same(original, action) ? describe(original) : "", !original || same(original, action), () => onchange(original!))}
  {@render item("off", t("mouse.menu.disable"), onlyClick ? t("mouse.menu.onlyClick") : "", onlyClick || action.type === "disabled", () => onchange({ type: "disabled" }))}
  <hr />
  {@render item("copy", t("mouse.menu.copy"), "", false, () => oncopy(action))}
  {@render item("paste", t("mouse.menu.paste"), copied ? describe(copied) : "", !copied || same(copied, action) || onlyClick, () => onchange(copied!))}
  {@render more("swap", t("mouse.menu.swap"), "swap")}
  {#if targets.length}<hr />{@render more("share", t("mouse.menu.share"), "share")}{/if}
</div>

{#if shown}
  <div class="ctx sub" role="menu" tabindex="-1" aria-label={shown === "swap" ? t("mouse.menu.swap") : t("mouse.menu.share")} bind:this={sub} oncontextmenu={(e) => e.stopPropagation()}>
    {#if shown === "swap"}
      {#each list as other, i (i)}
        {#if i !== button}
          <button role="menuitem" onpointerenter={() => onpoint(i)} onfocus={() => onpoint(i)} onclick={() => done(() => onswap(i))}><i>{code(i)}</i> <span>{describe(other)}</span></button>
        {/if}
      {/each}
    {:else}
      {#if targets.length > 1}
        {@const all = targets.every((p) => p.allowed)}
        <button role="menuitem" aria-disabled={!all} onclick={() => all && done(() => onshare(targets.map((p) => p.number)))}><span>{t("mouse.menu.everyProfile")}</span></button>
        <hr />
      {/if}
      {#each targets as p (p.number)}
        <button role="menuitem" aria-disabled={!p.allowed} onclick={() => p.allowed && done(() => onshare([p.number]))}><span>{p.name}</span> <small>{p.allowed ? "" : t("mouse.menu.onlyClick")}</small></button>
      {/each}
    {/if}
  </div>
{/if}

<style>
  .ctx { position: fixed; z-index: 50; width: 292px; padding: 6px; background: var(--panel); border: 1px solid var(--line-strong); border-radius: 12px; box-shadow: var(--shadow-modal); outline: none; }
  .sub { width: 268px; max-height: min(400px, calc(100vh - 16px)); overflow-y: auto; scrollbar-width: thin; }
  header { display: flex; align-items: center; gap: 10px; padding: 6px 10px 10px; font-size: 14px; font-weight: 600; }
  header b { padding: 2px 8px; font-size: 13px; color: var(--accent-2); background: var(--selection); border-radius: 6px; }
  hr { height: 1px; margin: 6px 4px; border: 0; background: var(--line); }

  button { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 36px; padding: 6px 10px; color: var(--text); font-size: 14px; font-weight: 500; text-align: left; background: none; border: 0; border-radius: 8px; }
  button :global(svg) { flex: none; color: var(--muted); }
  button:is(:hover, :focus, [aria-expanded="true"]):not([aria-disabled="true"]) { background: var(--panel-3); }
  button:focus-visible { outline-offset: -2px; }
  button[aria-disabled="true"] { color: var(--faint); cursor: default; }
  button[aria-disabled="true"], button[aria-disabled="true"]:hover { background: none; }
  span { flex: none; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub span { flex: 0 1 auto; min-width: 0; }
  small { flex: 1; min-width: 0; overflow: hidden; color: var(--muted); font-size: 13px; text-align: right; text-overflow: ellipsis; white-space: nowrap; }
  i { flex: none; width: 32px; color: var(--accent-2); font-size: 13px; font-style: normal; font-weight: 600; }
</style>
