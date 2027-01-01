<script lang="ts">
  // The profiles, as G HUB lists them: the desktop's, then one for each app the user added. The slots of the
  // mouse's memory that hold them are another thing, with their own section (MouseMemory.svelte).
  import { onMount } from "svelte";
  import { api, errorText, type AppProfiles, type AppRule, type MouseProfile } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { profileName } from "../lib/profileNames.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    deviceKey: string;
    profiles: MouseProfile[];
    /** The slot the mouse uses now. */
    active: number;
    /** The slot being edited. */
    selected: number;
    /** The slots with changes not saved yet. */
    unsaved: (n: number) => boolean;
    disabled: boolean;
    onselect: (n: number) => void;
    /** The app whose profile was opened: another one may use the same slot. */
    opened?: string | null;
    /** The profiles of the list by slot, for the page: apps that share one are together. */
    listed?: { number: number; name: string }[];
    /** Opens the list to choose an app that gets a profile. */
    onapps?: () => void;
    onerror?: (message: string) => void;
  }

  let { deviceKey, profiles, active, selected, unsaved, disabled, onselect, opened: asked, listed = $bindable([]), onapps, onerror }: Props = $props();
  let opened = $state(false);
  let root = $state<HTMLElement>();
  /** Null where PeriHub cannot see which app is in front. */
  let apps = $state<AppRule[] | null>(null);
  let other = $state<number | null>(null);
  let icons = $state<Record<string, string>>({});
  /** The app picked in the list: another one may use the same slot. */
  let picked = $state<AppRule | null>(null);

  /** What keeps the mouse on one profile: an app, or a slot that is not an app's. */
  let pinned = $state<{ app?: string | null; slot?: number | null }>({});
  let locking = $state(false);

  const has = (n: number | null | undefined) => profiles.some((p) => p.number === n);
  const desktop = $derived(has(other) ? other! : has(active) ? active : profiles[0].number);
  const app = $derived(
    picked?.mouse_profile === selected ? picked : selected === desktop ? null : (apps?.find((r) => r.mouse_profile === selected) ?? null),
  );
  const slot = (n: number) => t("mouse.page.slotN", { n });
  const title = $derived(
    app ? app.name || app.app : selected === desktop ? t("settings.appProfiles.outside") : profileName(deviceKey, selected) || slot(selected),
  );

  const isPinned = (n: number, rule: AppRule | null) =>
    pinned.app ? !!rule && rule.app.trim().toLowerCase() === pinned.app.trim().toLowerCase() : pinned.slot === n;
  const locked = $derived(isPinned(selected, app));
  const elsewhere = $derived.by(() => {
    if (locked) return null;
    const rule = apps?.find((r) => isPinned(r.mouse_profile!, r));
    if (rule) return rule.name || rule.app;
    return pinned.app || !pinned.slot ? null : pinned.slot === desktop ? t("settings.appProfiles.outside") : slot(pinned.slot);
  });
  /** Just out of a game the mouse may still be on its profile, which is not the desktop's. */
  const unsure = $derived(!has(other) && !!apps?.some((r) => r.mouse_profile === active));
  const canLock = $derived(locked || (!unsure && !!profiles.find((p) => p.number === selected)?.enabled));

  $effect(() => {
    const names = new Map([[desktop, t("settings.appProfiles.outside")]]);
    for (const r of apps ?? []) {
      const n = r.mouse_profile!;
      names.set(n, [names.get(n), r.name || r.app].filter(Boolean).join(", "));
    }
    listed = [...names].map(([number, name]) => ({ number, name }));
  });

  onMount(() => {
    api.profiles?.()?.then((i) => {
      if (i.support.kind !== "supported") return;
      take(i.profiles);
      apps = i.profiles.rules.filter((r) => has(r.mouse_profile));
      picked = apps.find((r) => r.app === asked) ?? null;
      if (apps.length) api.appIcons(apps.map((r) => r.app)).then((found) => (icons = found), () => {});
    }, () => {});
  });

  function take(p: AppProfiles) {
    other = p.other_mouse_profile ?? null;
    pinned = { app: p.pinned, slot: p.pinned_slot };
  }

  /** The mouse stays on this profile whatever app is in front, or follows the apps again. */
  async function lock() {
    const [on, rule, n, home] = [!locked, app, selected, desktop];
    locking = true;
    try {
      const next = { ...(await api.profiles()).profiles, pinned: on && rule ? rule.app : null, pinned_slot: on && !rule ? n : null };
      // While it is locked, the profile in use no longer tells which one is the desktop's.
      if (on) next.other_mouse_profile ??= home;
      await api.setProfiles(next);
      take(next);
    } catch (e) {
      onerror?.(errorText(e));
    } finally {
      locking = false;
    }
  }

  function pick(n: number, rule: AppRule | null) {
    picked = rule;
    opened = false;
    root?.querySelector("button")?.focus();
    onselect(n);
  }

  function close(event: Event) {
    if (!opened) return;
    if (event instanceof KeyboardEvent) {
      if (event.key !== "Escape") return;
      root?.querySelector("button")?.focus();
    } else if (root?.contains(event.target as Node)) return;
    opened = false;
  }
</script>

<svelte:window onkeydown={close} onpointerdown={close} />

{#snippet picture(rule: AppRule | null)}
  {#if rule && icons[rule.app]}<img src={icons[rule.app]} alt="" />{:else}<span class="blank"><Icon name="profiles" size={16} /></span>{/if}
{/snippet}

{#snippet row(name: string, n: number, rule: AppRule | null)}
  <button class="item" aria-pressed={selected === n && app === rule} title={slot(n)} {disabled} onclick={() => pick(n, rule)}>
    {@render picture(rule)}<span class="name">{name}</span>{#if isPinned(n, rule)}<Icon name="lock" size={14} />{/if}{#if unsaved(n)}<i title={t("mouse.page.unsaved")}></i>{/if}
  </button>
{/snippet}

<div class="picker" bind:this={root}>
  <button class="toggle" aria-expanded={opened} aria-label="{t('mouse.page.profilesLabel')}: {title}" onclick={() => (opened = !opened)}>
    {@render picture(app)}<span class="name">{title}</span>{#if unsaved(selected)}<i></i>{/if}<Icon name="down" size={16} />
  </button>
  {#if opened}
    <div class="pop">
      <div class="list" role="group" aria-label={t("mouse.page.profilesLabel")}>
        {@render row(t("settings.appProfiles.outside"), desktop, null)}
        {#each apps ?? [] as rule (rule.app)}{@render row(rule.name || rule.app, rule.mouse_profile!, rule)}{/each}
      </div>
      {#if apps && onapps}<button class="manage" onclick={onapps}><Icon name="plus" size={16} />{t("mouse.page.chooseApp")}</button>{/if}
    </div>
  {/if}
</div>
{#if apps}
  <button class="lock" aria-pressed={locked} aria-label={t("settings.appProfiles.pin")} disabled={disabled || locking || !canLock} onclick={lock}
    title={locked ? `${t("settings.appProfiles.pinned")}: ${title}` : elsewhere ? t("settings.appProfiles.otherPinned", { name: elsewhere }) : t("settings.appProfiles.pin")}>
    <Icon name={locked ? "lock" : "unlock"} size={18} />
  </button>
{/if}

<style>
  .picker { position: relative; }
  .toggle { display: flex; align-items: center; gap: 10px; width: 270px; padding: 9px 12px; font-weight: 600; text-align: left; background: var(--panel); border-color: transparent; }
  .toggle[aria-expanded="true"] { border-color: var(--line-hover); }
  .lock { display: grid; flex: none; place-items: center; align-self: center; width: 42px; height: 42px; padding: 0; color: var(--muted); background: var(--panel); border-color: transparent; }
  .lock:hover:not(:disabled) { color: var(--text); border-color: var(--line-hover); }
  .lock[aria-pressed="true"] { color: var(--accent-2); background: var(--selection); }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  img, .blank { flex: none; width: 22px; height: 22px; border-radius: 5px; object-fit: contain; }
  .blank { display: grid; place-items: center; color: var(--muted); background: var(--panel-3); }
  i { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--warn); }

  .pop { position: absolute; right: 0; top: calc(100% + 6px); z-index: 20; display: flex; flex-direction: column; width: 100%; background: var(--panel); border: 1px solid var(--line-strong); border-radius: 12px; box-shadow: var(--shadow-modal); }
  .list { display: flex; flex-direction: column; gap: 2px; padding: 6px; max-height: min(360px, calc(100vh - 260px)); overflow-y: auto; scrollbar-width: thin; }
  .item { display: flex; flex: none; align-items: center; gap: 12px; padding: 9px 8px; font-weight: 500; text-align: left; background: transparent; border-color: transparent; }
  .item:hover:not(:disabled) { background: var(--panel-2); }
  .item[aria-pressed="true"] { color: var(--accent-2); background: var(--selection); }
  .manage { display: flex; align-items: center; gap: 12px; padding: 13px 17px; color: var(--accent-2); text-align: left; background: transparent; border: 0 solid var(--line); border-top-width: 1px; border-radius: 0 0 12px 12px; }
</style>
