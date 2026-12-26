<script lang="ts">
  // Keyboards with QMK firmware, found by their raw HID channel. Vial keyboards are read by themselves.
  // Any other keyboard with that channel is read only once the user turns it on here: its firmware may
  // answer that channel with code of its own. On Linux, an optional rule per keyboard opens only that
  // channel, after PeriHub checked that nothing typed arrives there.
  import { onMount } from "svelte";
  import { api, errorText, type QmkAccess, type QmkKeyboard } from "../lib/api";
  import Back from "../components/Back.svelte";
  import KeyboardDeck from "../components/KeyboardDeck.svelte";
  import KeyboardLayout from "../components/KeyboardLayout.svelte";
  import { qmkSize } from "../lib/keyboardColors";
  import { keyboardSize } from "../lib/keyboardLayout.svelte";
  import Status from "../components/Status.svelte";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    keyboards: QmkKeyboard[];
    onopen: (key: string) => void;
  }

  let { keyboards, onopen }: Props = $props();
  let access = $state<QmkAccess | null>(null);
  let busy = $state<string | null>(null);
  let error = $state<{ key: string; text: string } | null>(null);
  /** The VIA keyboard whose warning is open, and whether its box is checked. */
  let asking = $state<string | null>(null);
  let understood = $state(false);
  /** Keyboards just allowed: PeriHub opens them at its next look, a few seconds later. */
  let granted = $state<string[]>([]);

  async function check() {
    try {
      access = await api.qmkAccess();
    } catch (e) {
      error = { key: "", text: errorText(e) };
    }
  }

  onMount(() => {
    check();
  });

  async function run(key: string, task: () => Promise<void>) {
    busy = key;
    error = null;
    try {
      await task();
      await check();
    } catch (e) {
      error = { key, text: errorText(e) };
    } finally {
      busy = null;
    }
  }

  const turnOn = (key: string) =>
    run(key, async () => {
      await api.qmkSetEnabled(key, true);
      asking = null;
      understood = false;
    });
  const turnOff = (key: string) => run(key, () => api.qmkSetEnabled(key, false));
  const grant = (key: string) =>
    run(key, async () => {
      await api.grantQmkAccess(key);
      granted = [...granted, key];
    });
  const revoke = (key: string) =>
    run(key, async () => {
      await api.revokeQmkAccess(key);
      granted = granted.filter((k) => k !== key);
    });
  const manualInstall = (key: string) => access?.manual_install.find(([k]) => k === key)?.[1] ?? null;
</script>

<header class="page-head">
  <Back />
  <h1>{t("devices.qmk.title")}</h1>
  <Status kind="experimental" label={t("devices.qmk.experimental")} chip />
</header>

<ExperimentalNotice lead={t("devices.qmk.lead")} summary={t("devices.qmk.summary")}>
  {t("devices.qmk.noticeBody")} <b>{t("devices.qmk.noticeBold")}</b>{t("devices.qmk.noticeAfter")}
</ExperimentalNotice>

{#each keyboards as k (k.key)}
  <section class="card col">
    <div class="row">
      <span class="grow col tight">
        <b>{k.brand} {k.name}</b>
        <span class="muted small">{k.key} · {k.vial ? t("devices.qmk.vial") : t("devices.qmk.qmk")}</span>
      </span>
      {#if k.open}
        <button class="primary" onclick={() => onopen(k.key)}>{t("devices.qmk.open")}</button>
      {:else if k.enabled && !k.denied}
        <span class="muted small">{t("devices.qmk.opening")}</span>
      {/if}
    </div>

    {#if !k.open}
      {@const detected = qmkSize({ brand: k.brand, model: k.name })}
      {#if keyboardSize(k.key, detected).from === "guess"}
        <KeyboardLayout deviceKey={k.key} size={detected} />
      {:else}
        <KeyboardDeck name="{k.brand} {k.name}" deviceKey={k.key} {detected} />
      {/if}
    {/if}

    {#if !k.vial && !k.enabled}
      {#if asking === k.key}
        <div class="notice warn col">
          <strong>{t("devices.qmk.askTitle", { name: k.name })}</strong>
          <span>
            {t("devices.qmk.askBody")}
          </span>
          <label class="row">
            <input type="checkbox" bind:checked={understood} />
            {t("devices.qmk.worksWithVia")}
          </label>
          <div class="row">
            <button onclick={() => ((asking = null), (understood = false))}>{t("devices.qmk.cancel")}</button>
            <button class="primary" disabled={!understood || busy === k.key} onclick={() => turnOn(k.key)}>
              {t("devices.qmk.readIt")}
            </button>
          </div>
        </div>
      {:else}
        <div class="row">
          <span class="grow small">
            {t("devices.qmk.notRead")}
          </span>
          <button onclick={() => ((asking = k.key), (understood = false))}>{t("devices.qmk.readAsVia")}</button>
        </div>
      {/if}
    {:else if !k.vial}
      <div class="row small">
        <span class="grow muted">{t("devices.qmk.turnedOn")}</span>
        <button disabled={busy === k.key} onclick={() => turnOff(k.key)}>{t("devices.qmk.stop")}</button>
      </div>
    {/if}

    {#if k.enabled && k.denied && access?.supported}
      {#if granted.includes(k.key)}
        <div class="notice info">
          {t("devices.qmk.permissionGiven", { name: k.name })}
        </div>
      {:else}
        <div class="notice warn col">
          <strong>{t("devices.qmk.linuxTitle")}</strong>
          <span>
            {t("devices.qmk.linuxBody")}
          </span>
          <div class="row">
            <button class="primary" disabled={busy === k.key} onclick={() => grant(k.key)}>
              {busy === k.key ? t("devices.qmk.waiting") : t("devices.qmk.allow")}
            </button>
          </div>
        </div>
      {/if}
    {:else if access?.supported && access.allowed.includes(k.key)}
      <div class="row small muted">
        <span class="grow">{t("devices.qmk.ruleOpens")}</span>
        <button disabled={busy === k.key} onclick={() => revoke(k.key)}>{t("devices.qmk.remove")}</button>
      </div>
    {/if}

    {#if error && error.key === k.key}
      <div class="notice error col">
        <span>{error.text}</span>
        {#if access && (manualInstall(k.key) || access.allowed.includes(k.key))}
          <span class="small">{t("devices.qmk.terminal")}</span>
          <code>{access.allowed.includes(k.key) ? access.manual_remove : manualInstall(k.key)}</code>
        {/if}
      </div>
    {/if}
  </section>
{:else}
  <div class="notice info">{t("devices.qmk.none")}</div>
{/each}

{#if error && error.key === ""}<div class="notice error" role="alert">{error.text}</div>{/if}

<style>

  section {
    gap: 10px;
    margin-bottom: 12px;
  }

  .notice.warn {
    gap: 8px;
  }

  code {
    user-select: all;
    white-space: pre-wrap;
    word-break: break-all;
  }
</style>
