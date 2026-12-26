<script lang="ts">
  // One "Community" entry in the bar at the top: the Discord server and the issue tracker, and the two ways to
  // support the project. Links open only on a click.
  import { api, errorText } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import Menu from "./Menu.svelte";

  const DISCORD_URL = "https://discord.gg/ZPCj57N6VP";
  const ISSUES_URL = "https://github.com/hex-dump/perihub/issues";
  const COFFEE_URL = "https://buymeacoffee.com/hexdump1";
  const GITHUB_URL = "https://github.com/hex-dump/perihub";

  let { icon }: { icon?: IconName } = $props();
  let error = $state<string | null>(null);

  function openLink(event: Event, url: string) {
    event.preventDefault();
    error = null;
    api.openSupportLink(url).catch((e) => (error = errorText(e)));
  }
</script>

<Menu id="community-links" label={t("shell.community.toggle")} {icon}>
      <a class="discord" href={DISCORD_URL} onclick={(e) => openLink(e, DISCORD_URL)}><Icon name="discord" size={26} /> {t("shell.community.discord")}</a>
      <a href={ISSUES_URL} onclick={(e) => openLink(e, ISSUES_URL)}><Icon name="issue" /> {t("shell.community.issues")}</a>
      <h3>{t("shell.support.label")}</h3>
      <a class="coffee" href={COFFEE_URL} onclick={(e) => openLink(e, COFFEE_URL)}><Icon name="heart" /> {t("shell.support.coffee")}</a>
      <a href={GITHUB_URL} onclick={(e) => openLink(e, GITHUB_URL)}><Icon name="star" /> {t("shell.support.star")}</a>
      {#if error}<p class="small" role="alert">{error}</p>{/if}
</Menu>

<style>
  h3 { margin: 10px 10px 2px; font-size: 12px; font-weight: 600; color: var(--muted); }
  p { margin: 0 10px 6px; }
  .discord :global(svg) { margin: -3px; color: #5865f2; stroke-width: 2; }
  .coffee :global(svg) { color: #f43f5e; fill: currentColor; }
</style>
