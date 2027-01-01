<script lang="ts">
  // The mouse's own memory: its numbered slots, whatever app uses each one.
  import type { Snippet } from "svelte";
  import type { MouseProfile } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { MAX_PROFILE_NAME_LENGTH, profileName, setProfileName } from "../lib/profileNames.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    deviceKey: string;
    profiles: MouseProfile[];
    /** The slot the mouse uses now. */
    active: number;
    /** The slots with changes not saved yet. */
    unsaved: (n: number) => boolean;
    disabled: boolean;
    /** Why slots cannot be turned on and off, if they cannot. */
    fixed?: string;
    onedit: (n: number) => void;
    /** Makes a slot the one the mouse uses, when it can. */
    onactivate?: (n: number) => void;
    /** Turns a slot on or off, while the mouse may be written to. */
    onenable?: (n: number, box: HTMLInputElement) => void;
    /** The picture of the mouse. */
    picture: Snippet;
    children: Snippet;
  }

  let { deviceKey, profiles, active, unsaved, disabled, fixed, onedit, onactivate, onenable, picture, children }: Props = $props();
</script>

<section class="memory">
  <div class="picture">{@render picture()}</div>
  <h2>{t("mouse.page.memoryTitle")}</h2>
  <ul>
    {#each profiles as p (p.number)}
      {@const slot = t("mouse.page.slotN", { n: p.number })}
      {@const on = p.number === active}
      <li class:on class:off={!p.enabled}>
        <button class="use" aria-pressed={on} aria-label="{t('mouse.page.makeActive')}: {slot}" title={on ? t("mouse.page.activeTitle") : t("mouse.page.makeActive")}
          disabled={disabled || on || !p.enabled || !onactivate} onclick={() => onactivate?.(p.number)}><span></span></button>
        <span class="slot">{slot}</span>
        <input type="text" aria-label={t("mouse.page.nameAria", { n: p.number })} title={t("mouse.page.nameNote")} placeholder={t("settings.appProfiles.name")}
          maxlength={MAX_PROFILE_NAME_LENGTH} value={profileName(deviceKey, p.number)} {disabled}
          oninput={(e) => setProfileName(deviceKey, p.number, e.currentTarget.value)} />
        {#if unsaved(p.number)}<i role="img" aria-label="{t('mouse.page.unsaved')}: {slot}" title={t("mouse.page.unsaved")}></i>{/if}
        <label title={fixed ?? t("mouse.page.enabledTitle")}>
          <input type="checkbox" aria-label="{t('mouse.page.enabled')}: {slot}" checked={p.enabled} disabled={disabled || !!fixed || !onenable} onchange={(e) => onenable?.(p.number, e.currentTarget)} />
          {t("mouse.page.enabled")}
        </label>
        <button class="ghost" aria-label="{t('mouse.action.edit')} {slot}" title={t("mouse.action.edit")} {disabled} onclick={() => onedit(p.number)}><Icon name="edit" size={16} /></button>
      </li>
    {/each}
  </ul>
  {@render children()}
</section>

<style>
  .memory { display: flex; flex-direction: column; gap: 14px; width: 100%; max-width: 620px; margin: 0 auto; }
  .picture { display: flex; justify-content: center; height: min(230px, 28vh); margin-bottom: 6px; }
  .picture :global(svg) { width: auto; height: 100%; }
  h2 { font-size: 20px; }
  ul { display: flex; flex-direction: column; margin: 0; padding: 6px 18px; list-style: none; background: var(--panel); border-radius: 14px; }
  li { display: flex; align-items: center; gap: 14px; min-height: 54px; }
  li + li { border-top: 1px solid var(--line); }
  .slot { flex: none; width: 84px; font-weight: 600; }
  .on .slot { color: var(--accent-2); }
  .off .slot { color: var(--muted); }
  li input[type="text"] { flex: 1; min-width: 0; background: transparent; border-color: transparent; }
  li input[type="text"]:hover:not(:disabled), li input[type="text"]:focus { border-color: var(--line-strong); }
  label { display: flex; flex: none; align-items: center; gap: 6px; font-size: 13px; color: var(--muted); }
  i { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--warn); }
  .ghost { display: flex; padding: 8px; }
  .use { display: grid; flex: none; place-items: center; width: 32px; height: 32px; padding: 0; background: transparent; border-color: transparent; opacity: 1; }
  .use span { box-sizing: border-box; width: 16px; height: 16px; border: 2px solid var(--line-hover); border-radius: 50%; }
  .use:hover:not(:disabled) span { border-color: var(--accent); }
  .on .use span { border: 5px solid var(--accent); }
</style>
