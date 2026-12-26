<script lang="ts">
  // An entry of the bar at the top that opens a short list under it. It closes with Esc or a click outside.
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  interface Props {
    id: string;
    label: string;
    icon?: IconName;
    /** One of the pages in the list is the one on screen. */
    active?: boolean;
    children: Snippet<[close: () => void]>;
  }

  let { id, label, icon, active = false, children }: Props = $props();

  let open = $state(false);
  let root = $state<HTMLDivElement>();

  function close(event: Event) {
    if (!open) return;
    if (event instanceof KeyboardEvent) {
      if (event.key !== "Escape") return;
      root?.querySelector("button")?.focus();
    } else if (root?.contains(event.target as Node)) return;
    open = false;
  }
</script>

<svelte:window onkeydown={close} onpointerdown={close} />

<div class="menu" bind:this={root}>
  <button class="toggle" class:active aria-expanded={open} aria-controls={id} onclick={() => (open = !open)}>
    {#if icon}<Icon name={icon} />{/if}<span>{label}</span><Icon name="down" size={14} />
  </button>
  {#if open}
    <div class="pop" {id} role="group" aria-label={label}>{@render children(() => (open = false))}</div>
  {/if}
</div>

<style>
  .menu { position: relative; display: flex; }

  .toggle { display: flex; align-items: center; gap: 6px; }

  .pop {
    position: absolute;
    left: 0;
    top: calc(100% + 6px);
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: max-content;
    min-width: 220px;
    max-width: 320px;
    padding: 8px;
    background: var(--panel-2);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    z-index: 10;
  }

  .pop :global(:is(a, button)) {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font-weight: 500;
    text-align: left;
    text-decoration: none;
  }

  .pop :global(:is(a, button) svg) { flex: none; }

  .pop :global(:is(a, button):is(:hover, :focus-visible, .active)) { background: var(--panel-3); }
</style>
