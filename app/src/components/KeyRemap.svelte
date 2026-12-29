<script lang="ts">
  // The entries of a keyboard's key table: which keys send something else than when PeriHub first read the keyboard,
  // and a key to change. A key is named by what it sent then; the Fn key and the entries no source describes are
  // never offered.
  import type { KeyAction, PeripheralLimits } from "../lib/api";
  import type { MessageKey } from "../lib/i18n/index.svelte";
  import { keyActionLabel } from "../lib/keys";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    keys: KeyAction[];
    limits: NonNullable<PeripheralLimits["keys"]>;
    editable: boolean;
    disabled: boolean;
    onchange: (index: number, action: KeyAction) => void;
  }

  let { keys, limits, editable, disabled, onchange }: Props = $props();

  const same = (a: KeyAction | null | undefined, b: KeyAction | null | undefined) => JSON.stringify(a) === JSON.stringify(b);

  /** The entries that may be changed, named by what they sent first; a name two entries share gets the entry's number. */
  const entries = $derived.by(() => {
    // Same order as the list of what a key can send: by group (keys, modifiers, media) and position in that list;
    // an entry that list does not have comes last, in the keyboard's own order.
    const rank = (a: KeyAction) => {
      const at = limits.actions.findIndex((x) => same(x, a));
      return at < 0 ? Number.MAX_SAFE_INTEGER : at;
    };
    const named = limits.factory
      .flatMap((f, i) => (f ? [{ index: i, name: keyActionLabel(f), rank: rank(f) }] : []))
      .sort((a, b) => a.rank - b.rank || a.index - b.index)
      .map(({ index, name }) => ({ index, name }));
    const count = new Map<string, number>();
    for (const e of named) count.set(e.name, (count.get(e.name) ?? 0) + 1);
    return named.map((e) => ((count.get(e.name) ?? 0) > 1 ? { ...e, name: t("devices.remap.entry", { name: e.name, index: e.index }) } : e));
  });
  const nameOf = (i: number) => entries.find((e) => e.index === i)?.name ?? t("devices.remap.entryN", { index: i });
  const changed = $derived(entries.filter((e) => !same(keys[e.index], limits.factory[e.index])));

  const GROUPS: [KeyAction["type"], MessageKey][] = [["key", "devices.remap.keys"], ["modifier", "devices.remap.modifiers"], ["media", "devices.remap.media"]];
  const groups = $derived(
    GROUPS.map(([type, label]) => ({
      type,
      label: t(label),
      actions: limits.actions.filter((a) => a.type === type && !(a.type === "key" && a.usage === 0)),
    })),
  );
  const disabledKey: KeyAction = { type: "key", usage: 0 };

  let selected = $state<number | null>(null);
  const current = $derived(selected === null ? null : keys[selected]);

  function pick(value: string) {
    if (selected === null || !value) return;
    onchange(selected, JSON.parse(value) as KeyAction);
  }
</script>

{#if changed.length > 0}
  <table>
    <tbody>
      {#each changed as entry (entry.index)}
        <tr>
          <th>{entry.name}</th>
          <td>
            → {keyActionLabel(keys[entry.index])}
            {#if editable}
              <button class="small" {disabled} onclick={() => onchange(entry.index, limits.factory[entry.index]!)}>
                {t("devices.remap.putBack")}
              </button>
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{:else}
  <p class="muted small">{t("devices.remap.unchanged")}</p>
{/if}

{#if editable}
  <div class="row change">
    <select aria-label={t("devices.remap.keyToChange")} value={selected === null ? "" : String(selected)} {disabled}
      onchange={(e) => (selected = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}>
      <option value="">{t("devices.remap.choose")}</option>
      {#each entries as entry (entry.index)}<option value={String(entry.index)}>{entry.name}</option>{/each}
    </select>
    {#if selected !== null && current}
      <span>{t("devices.remap.sends")}</span>
      <select aria-label={t("devices.remap.whatSends", { name: nameOf(selected) })} value={JSON.stringify(current)} {disabled}
        onchange={(e) => pick(e.currentTarget.value)}>
        {#if !limits.actions.some((a) => same(a, current))}
          <option value={JSON.stringify(current)} disabled>{keyActionLabel(current)}</option>
        {/if}
        <option value={JSON.stringify(limits.factory[selected])}>{t("devices.remap.asFirstRead", { name: keyActionLabel(limits.factory[selected]!) })}</option>
        <option value={JSON.stringify(disabledKey)}>{t("devices.remap.nothing")}</option>
        {#each groups as group (group.type)}
          <optgroup label={group.label}>
            {#each group.actions as action (JSON.stringify(action))}
              <option value={JSON.stringify(action)}>{keyActionLabel(action)}</option>
            {/each}
          </optgroup>
        {/each}
      </select>
    {/if}
  </div>
  {#if selected !== null && limits.factory[selected]?.type === "media"}
    <p class="muted small media-note">{t("devices.remap.mediaNote")}</p>
  {/if}
  <p class="muted small">
    {t("devices.remap.notOffered")}
  </p>
{/if}

<style>
  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 4px 0;
    text-align: left;
  }

  th {
    width: 35%;
    color: var(--muted);
    font-weight: normal;
  }

  .change {
    gap: 8px;
    align-items: center;
    margin-top: 8px;
    flex-wrap: wrap;
  }
</style>
