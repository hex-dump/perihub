<script lang="ts">
  import { t } from "../lib/i18n/index.svelte";
  // The disclaimer every experimental feature shows before it can be turned on, with the box the
  // user has to tick. Same words everywhere, so nobody can miss what they accept.
  interface Props {
    /** The device, e.g. "Logitech G403 HERO". */
    device: string;
    accepted: boolean;
  }

  let { device, accepted = $bindable() }: Props = $props();
</script>

<div class="warranty" role="note">
  <p><b>{t("dialogs.warranty.title")}</b></p>
  <p>{t("dialogs.warranty.body", { device })}</p>
</div>
<label class="row check">
  <input type="checkbox" bind:checked={accepted} />
  {t("dialogs.warranty.accept")}
</label>

<style>
  .warranty {
    padding: 12px 14px;
    border-radius: 10px;
    border: 1px solid var(--warn);
    background: var(--warn-soft);
  }

  .warranty p {
    margin: 0;
  }

  .warranty p + p {
    margin-top: 6px;
  }

  .check {
    gap: 10px;
    align-items: flex-start;
  }
</style>
