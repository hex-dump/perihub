<script lang="ts">
  // A mouse's drawing beside its settings. A keyboard has its own drawing above them (components/KeyboardDeck.svelte).
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import type { MouseLights } from "../lib/mouseLights";
  import MouseDrawing, { hasSide } from "./MouseDrawing.svelte";

  interface Props {
    mouse: boolean;
    /** The Logitech product id; the drawing is a plain mouse without one. */
    productId?: number | null;
    model?: string;
    lights?: MouseLights;
    children: Snippet;
  }

  let { mouse, productId = null, model, lights, children }: Props = $props();
  let fromSide = $state(false);
</script>

{#if mouse}
  <div class="device-stage">
    <div class="picture">
      <MouseDrawing productId={productId ?? 0} {model} {lights} side={fromSide} />
      {#if hasSide(productId ?? 0, model)}
        <div class="segmented">
          <button class:active={!fromSide} aria-pressed={!fromSide} onclick={() => (fromSide = false)}>{t("mouse.buttons.fromTop")}</button>
          <button class:active={fromSide} aria-pressed={fromSide} onclick={() => (fromSide = true)}>{t("mouse.buttons.fromSide")}</button>
        </div>
      {/if}
    </div>
    <div class="controls">{@render children()}</div>
  </div>
{:else}
  {@render children()}
{/if}

<style>
  .device-stage { display: grid; grid-template-columns: clamp(170px, 26%, 300px) minmax(0, 1fr); gap: 32px; align-items: start; }
  .picture { position: sticky; top: 0; padding: 8px 0 24px; display: flex; flex-direction: column; align-items: center; gap: 12px; }
  .picture :global(svg) { width: 100%; height: auto; }
</style>
