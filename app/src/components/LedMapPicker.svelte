<script lang="ts">
  // Which LED map names the keys of a keyboard whose controller id is shared by many boards: the default, one of the
  // shipped ones, or one of the user's own. The choice is kept for the keyboard's USB id in PeriHub's settings.
  import { api, errorText, type LedMapChoices, type LedMapInfo } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import ConfirmButton from "./ConfirmButton.svelte";

  interface Props {
    /** "vvvv:pppp". */
    deviceKey: string;
    /** The map in use, from the keyboard's reading. */
    current: LedMapInfo;
    disabled?: boolean;
    editing?: boolean;
    /** The choice changed: read the keyboard again. */
    onchange: () => void;
    /** Open the editor on the map in use. */
    onedit: () => void;
  }

  let { deviceKey, current, disabled = false, editing = false, onchange, onedit }: Props = $props();

  let choices = $state<LedMapChoices | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    try {
      choices = await api.ledMaps(deviceKey);
      error = null;
    } catch (e) {
      error = t("ledMap.loadFailed", { error: errorText(e) });
    }
  }

  // The list again when another keyboard, or another map, is shown (a map was saved from the editor).
  $effect(() => {
    void deviceKey;
    void current.id;
    void load();
  });

  const defaultMap = $derived(choices?.maps.find((m) => !m.user && m.id === "evision-default"));
  const others = $derived((choices?.maps ?? []).filter((m) => m.id !== defaultMap?.id));

  function label(m: LedMapInfo & { fits: boolean }): string {
    if (m.user) return t("ledMap.yours", { name: m.name });
    return m.fits ? m.name : t("ledMap.otherId", { name: m.name });
  }

  async function pick(id: string) {
    try {
      await api.ledMapSelect(deviceKey, id || null);
      error = null;
      await load();
      onchange();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function remove() {
    try {
      await api.ledMapDelete(current.id);
      error = null;
      await load();
      onchange();
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<div class="col picker">
  <div class="row wrap">
    <label class="row">
      <span>{t("ledMap.label")}</span>
      <select value={choices?.selected ?? ""} disabled={disabled || editing || !choices} onchange={(e) => pick(e.currentTarget.value)}>
        <option value="">{t("ledMap.default", { name: defaultMap?.name ?? current.name })}</option>
        {#each others as m (m.id)}<option value={m.id}>{label(m)}</option>{/each}
      </select>
    </label>
    <button type="button" class="tiny" disabled={disabled || editing} onclick={onedit}>{t("ledMap.edit")}</button>
    {#if current.user}
      <ConfirmButton class="tiny" disabled={disabled || editing} onconfirm={remove}>{t("ledMap.delete")}</ConfirmButton>
    {/if}
  </div>
  <p class="small muted">{t("ledMap.intro", { key: deviceKey })}</p>
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
</div>

<style>
  .picker {
    gap: var(--space-1);
  }
</style>
