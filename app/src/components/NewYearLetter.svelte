<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { errorText } from "../lib/api";
  import { openNewYearLink, showLetter } from "../lib/newYearActions";
  import Icon from "./Icon.svelte";
  import logo from "../../icon.svg";

  const { onclose }: { onclose: () => void } = $props();
  let dialog: HTMLDialogElement;
  let error = $state("");
  onMount(() => showLetter(dialog));
</script>

<dialog bind:this={dialog} aria-labelledby="year-title" oncancel={onclose}>
  <header>
    <div class="brand"><img src={logo} alt="" width="24" height="24" /> PeriHub <span>0.21.0</span></div>
    <button class="ghost close" aria-label={t("dialogs.close")} onclick={onclose}><Icon name="close" /></button>
  </header>
  <article>
    <svg class="fireworks" viewBox="0 0 124 72" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2" aria-hidden="true">
      {#each [[76,31,1],[28,49,.55],[111,53,.34]] as [x,y,scale], i}
        <g transform={`translate(${x} ${y}) scale(${scale})`}>
          {#each Array(12) as _, j}
            <path transform={`rotate(${j * 30 + 8})`} d={j % 2 ? "M0 -8v-9" : "M0 -12v-12 M0 -29v-1"} style:animation-delay={i * 170 + "ms"} />
          {/each}
        </g>
      {/each}
    </svg>
    <h1 id="year-title">{t("shell.newYear.title")}</h1>
    <p>{t("shell.newYear.thanks", { author: "@poncho-ajmv" })}</p>
    <p>{t("shell.newYear.personal")}</p>
    <p>{t("shell.newYear.ask")}</p>
    <p class="promise">{t("shell.newYear.free")}</p>
    <div class="signature"><span>{t("shell.newYear.role")}</span><b>hex-dump</b></div>
    {#if error}<p role="alert">{error}</p>{/if}
  </article>
  <footer>
    <button class="primary" onclick={() => openNewYearLink("coffee").catch(e => error = errorText(e))}>
      <Icon name="coffee" size={18}/>{t("shell.newYear.support")}
    </button>
    <button class="ghost" onclick={() => openNewYearLink("github").catch(e => error = errorText(e))}>
      <Icon name="star" size={17}/>{t("shell.newYear.star")}
    </button>
    <button data-continue onclick={onclose}>{t("shell.newYear.continue")}</button>
  </footer>
</dialog>

<style>
  dialog {
    width: min(568px, 94vw);
    max-height: 92vh;
    margin: auto;
    padding: 0;
    background: var(--panel);
    color: var(--text);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    box-shadow: var(--shadow-modal);
  }
  dialog[open] { display: flex; flex-direction: column; }
  dialog::backdrop { background: var(--scrim); }
  header, footer, .brand, footer button { display: flex; align-items: center; gap: 8px; }
  header, footer { flex: none; }
  header { padding: 16px 18px 4px 30px; justify-content: space-between; }
  .brand { font-weight: 650; font-size: 15px; }
  .brand span { color: var(--muted); font-size: 12px; font-weight: 400; }
  .close { padding: 8px; display: grid; }
  article { overflow: auto; padding: 12px 30px 24px; }
  .fireworks { float: right; width: 104px; color: var(--accent); margin: -10px 0 0 8px; }
  .fireworks g:nth-child(2) { color: var(--muted); }
  h1 { font-size: 30px; letter-spacing: -.035em; line-height: 1.16; margin: 0 0 20px; }
  p { clear: both; margin: 0 0 13px; font-size: 14px; line-height: 1.5; }
  .promise { color: var(--muted); }
  .signature { display: grid; gap: 4px; margin-top: 18px; font-size: 14px; }
  footer { padding: 16px 22px; border-top: 1px solid var(--line); flex-wrap: wrap; }
  footer button { font-size: 13px; white-space: normal; }
  [data-continue] { margin-left: auto; }
  @media (prefers-reduced-motion: no-preference) {
    path { animation: burst .65s ease-out backwards; }
    @keyframes burst {
      from { stroke-dasharray: 0 32; opacity: 0; }
      to { stroke-dasharray: 32 32; opacity: 1; }
    }
  }
</style>
