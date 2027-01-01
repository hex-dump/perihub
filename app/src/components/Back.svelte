<script lang="ts">
  // The way back from a device's page to the list of devices, before the device's name, or to another page.
  import { t } from "../lib/i18n/index.svelte";
  import Icon from "./Icon.svelte";

  let { href, label = t("shell.nav.devices") }: { href?: string; label?: string } = $props();
</script>

<a href={href ?? "#devices"} aria-label={label} title={label}><Icon name="back" /></a>

<style>
  a {
    display: grid;
    place-items: center;
    flex: none;
    width: 40px;
    height: 40px;
    margin-left: -10px;
    border-radius: 10px;
    color: var(--muted);
  }
  a:hover, a:focus-visible { color: var(--text); background: var(--panel-2); }
</style>
