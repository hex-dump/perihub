<script lang="ts">
  // A new version of PeriHub, for a Linux copy that cannot install it (a .deb, an .rpm, an AppImage or a
  // Flatpak installed from a file): what to download, a link to the release page, and a reminder that the
  // udev rules may change. Nothing is installed from here.
  import { api, errorText, type UpdateInfo } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { noticeText, noticeUdevText } from "../lib/updates.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    /** The update found, with the way this copy was installed in `notice`. */
    info: UpdateInfo;
    /** Called when the user closes the notice; without it there is no close button. */
    ondismiss?: () => void;
  }

  let { info, ondismiss }: Props = $props();
  let error = $state<string | null>(null);

  const kind = $derived(info.notice ?? null);

  function open() {
    error = null;
    api.openReleaseNotes(info.version).catch((e) => (error = errorText(e)));
  }
</script>

{#if kind}
  <div class="notice info row update-notice" role="region" aria-label={t("shell.updateNotice.title", { version: info.version })}>
    <span class="col tight grow">
      <b>{t("shell.updateNotice.title", { version: info.version })}</b>
      <span>{noticeText(kind, info.version)}</span>
      <span class="small">{noticeUdevText(kind)}</span>
      {#if error}<span class="small error-text" role="alert">{error}</span>{/if}
    </span>
    <button class="tiny" onclick={open}>{t("shell.updateNotice.open")}</button>
    {#if ondismiss}
      <button class="ghost tiny" aria-label={t("shell.close")} onclick={ondismiss}><Icon name="close" /></button>
    {/if}
  </div>
{/if}

<style>
  .update-notice {
    align-items: flex-start;
    gap: 12px;
  }

  .error-text {
    color: var(--bad);
  }
</style>
