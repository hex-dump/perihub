<script lang="ts">
  // One "Community" entry at the bottom of the sidebar: the Discord server and the issue tracker, and the two ways to
  // support the project. Links open only on a click.
  import { api, errorText } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import Icon from "./Icon.svelte";

  const DISCORD_URL = "https://discord.gg/ZPCj57N6VP";
  const ISSUES_URL = "https://github.com/hex-dump/perihub/issues";
  const COFFEE_URL = "https://buymeacoffee.com/hexdump1";
  const GITHUB_URL = "https://github.com/hex-dump/perihub";

  let open = $state(false);
  let error = $state<string | null>(null);
  let root = $state<HTMLDivElement>();

  function openLink(event: Event, url: string) {
    event.preventDefault();
    error = null;
    api.openSupportLink(url).catch((e) => (error = errorText(e)));
  }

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

<div class="community" bind:this={root}>
  <button class="ghost toggle" aria-expanded={open} aria-controls="community-links" onclick={() => (open = !open)}>
    <Icon name="chat" />
    <span>{t("shell.community.toggle")}</span>
  </button>
  {#if open}
    <div class="pop" id="community-links" role="group" aria-label={t("shell.community.toggle")}>
      <h3>{t("shell.community.toggle")}</h3>
      <a class="discord" href={DISCORD_URL} onclick={(e) => openLink(e, DISCORD_URL)}><Icon name="discord" size={26} /> {t("shell.community.discord")}</a>
      <a href={ISSUES_URL} onclick={(e) => openLink(e, ISSUES_URL)}><Icon name="issue" /> {t("shell.community.issues")}</a>
      <h3>{t("shell.support.label")}</h3>
      <a class="coffee" href={COFFEE_URL} onclick={(e) => openLink(e, COFFEE_URL)}><Icon name="heart" /> {t("shell.support.coffee")}</a>
      <a href={GITHUB_URL} onclick={(e) => openLink(e, GITHUB_URL)}><Icon name="star" /> {t("shell.support.star")}</a>
      {#if error}<p class="small" role="alert">{error}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .community {
    position: relative;
    display: flex;
    flex-direction: column;
  }

  .toggle {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 8px 12px;
    font-size: 13px;
    text-align: left;
  }

  .toggle:hover,
  .toggle[aria-expanded="true"] {
    background: var(--panel-2);
    color: var(--text);
  }

  .toggle :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .pop {
    position: absolute;
    left: 0;
    right: 0;
    bottom: calc(100% + 6px);
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px;
    background: var(--panel-2);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    z-index: 10;
  }

  .pop h3 {
    margin: 4px 2px 2px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
  }

  .pop h3:not(:first-child) {
    margin-top: 10px;
  }

  .pop p {
    margin: 0 2px 6px;
  }

  .pop a {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px;
    border-radius: 8px;
    color: var(--text);
    text-decoration: none;
  }

  .pop a :global(svg) {
    flex: none;
  }

  .pop a.discord :global(svg) {
    margin: -3px;
    color: #5865f2;
    stroke-width: 2;
  }

  .pop a.coffee :global(svg) {
    color: #f43f5e;
    fill: currentColor;
  }

  .pop a:hover,
  .pop a:focus-visible {
    background: var(--panel-3);
  }
</style>
