<script lang="ts">
  // Which brands and models PeriHub knows, and how far. A search box and two filters (support level, device
  // type) find a model without opening every brand: with no search and no filter the brands stay closed and
  // show their counts per level; with one, the brands that have a match are listed open, with only those models.
  import { LEVELS, brands as all, hardwareMatches, byLevel, type DeviceBrand, type DeviceModel, type Level } from "../lib/devices";
  import { levelStatus } from "../lib/status";
  import { t } from "../lib/i18n/index.svelte";
  import Status from "./Status.svelte";

  interface Props {
    brands?: DeviceBrand[];
  }

  let { brands = all }: Props = $props();

  type Kind = DeviceModel["kind"];
  // Written out, so that every message key appears whole in the source.
  const KIND_FILTER: Record<Kind, () => string> = {
    mouse: () => t("shell.supported.kinds.mouse"),
    keyboard: () => t("shell.supported.kinds.keyboard"),
    receiver: () => t("shell.supported.kinds.receiver"),
  };

  let query = $state("");
  let level = $state<Level | "all">("all");
  let kind = $state<Kind | "all">("all");

  // "G 502", "g502" and "G-502" find the same mouse; "razer viper" finds the Razer Vipers.
  const norm = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
  const needle = $derived(norm(query));
  // Keep the level of the exact hardware revision, even on a shared model page.
  const variants = $derived(hardwareMatches(needle));
  function lookup(brand: string, model: DeviceModel) {
    const hit = variants.find((d) => d.brand === brand && d.name === model.name);
    if (hit) return [{ ...model, level: hit.level as Level, closed: hit.linux.kind === "closed" }];
    if (variants.length) return [];
    return !needle || norm(model.name).includes(needle) || norm(brand + model.name).includes(needle)
      || model.aliases?.some((alias) => norm(alias).includes(needle))
      ? [{ ...model, closed: false }] : [];
  }
  const matches = (m: DeviceModel) => kind === "all" || m.kind === kind;

  const total = $derived(brands.reduce((n, b) => n + b.models.length, 0));
  const kinds = $derived((Object.keys(KIND_FILTER) as Kind[]).filter((k) => brands.some((b) => b.models.some((m) => m.kind === k))));
  // Matches of the search and the type, before the level: the counts on the level buttons.
  const results = $derived(brands.map((b) => ({ brand: b.brand, models: b.models.flatMap((m) => lookup(b.brand, m)) })));
  const found = $derived(results.map((b) => ({ brand: b.brand, models: b.models.filter(matches) })));
  const perLevel = $derived(
    LEVELS.map((l) => ({ ...l, n: found.reduce((n, b) => n + b.models.filter((m) => m.level === l.level).length, 0) })),
  );
  const levelsShown = $derived(perLevel.filter((l) => l.n > 0 || l.level === level || brands.some((b) => b.models.some((m) => m.level === l.level))));
  const foundTotal = $derived(perLevel.reduce((n, l) => n + l.n, 0));
  const filtered = $derived(needle !== "" || level !== "all" || kind !== "all");
  const shown = $derived(
    found
      .map((b) => ({ brand: b.brand, models: b.models.filter((m) => level === "all" || m.level === level) }))
      .filter((b) => b.models.length > 0),
  );
  const shownTotal = $derived(shown.reduce((n, b) => n + b.models.length, 0));
  // With no match under the filters, how many the search alone finds in every level and type.
  const elsewhere = $derived(
    needle ? results.reduce((n, b) => n + b.models.length, 0) : 0,
  );
  const picked = $derived(LEVELS.find((l) => l.level === level));

  /** A brand's models split by type (mice, then keyboards, then receivers), leaving out the empty types. */
  const byKind = (models: DeviceModel[]) =>
    (Object.keys(KIND_FILTER) as Kind[]).map((k) => ({ kind: k, models: models.filter((m) => m.kind === k) })).filter((g) => g.models.length > 0);

  function showEverywhere() {
    level = "all";
    kind = "all";
  }
</script>

<section class="col supported" aria-labelledby="supported-devices">
  <h3 id="supported-devices" class="sr-only">{t("shell.supported.title")}</h3>
  <p class="muted small">{t("shell.supported.intro", { total, brands: brands.length })}</p>

  <div class="finder col">
    <div class="search-row">
      <input
        type="search"
        class="search"
        bind:value={query}
        placeholder={t("shell.supported.search") + " · VID:PID"}
        aria-label={t("shell.supported.searchLabel")}
        autocomplete="off"
        spellcheck="false"
      />
        {#if kinds.length > 1}
        <select bind:value={kind} aria-label={t("shell.supported.kindFilter")}>
          <option value="all">{t("shell.supported.kinds.all")}</option>
          {#each kinds as k (k)}
            <option value={k}>{KIND_FILTER[k]()}</option>
          {/each}
        </select>
      {/if}
    </div>
    <div class="filters" role="group" aria-label={t("shell.supported.levelFilter")}>
      <button type="button" class="filter" class:active={level === "all"} aria-pressed={level === "all"} onclick={() => (level = "all")}>
        {t("shell.supported.all")} <span class="n">{foundTotal}</span>
      </button>
      {#each levelsShown as l (l.level)}
        <button type="button" class="filter" class:active={level === l.level} class:zero={l.n === 0} aria-pressed={level === l.level} onclick={() => (level = l.level)}>
          <Status kind={levelStatus(l.level)} label={l.label} /> <span class="n">{l.n}</span>
        </button>
      {/each}
    </div>
    <p class="muted small legend">
      {picked ? t("shell.supported.levelNote", { label: picked.label, note: picked.note }) : t("shell.supported.legend")}
    </p>
  </div>

  <!-- The active level button shows the count; this says it to a screen reader. -->
  <p class="sr-only" role="status">
    {#if filtered}{t("shell.supported.found", { count: shownTotal })}{/if}
  </p>

  {#if shown.length === 0}
    <div class="none small col">
      <p>{t("shell.supported.none")}</p>
      {#if elsewhere > 0 && (level !== "all" || kind !== "all")}
        <div><button type="button" class="tiny" onclick={showEverywhere}>{t("shell.supported.showAll", { count: elsewhere })}</button></div>
      {/if}
    </div>
  {:else}
    <div class="brands">
      {#each shown as brand (brand.brand)}
        {@const levels = byLevel(brand.models)}
        <details open={filtered}>
          <summary>
            <span class="name">
              {brand.brand}
              <!-- With a level picked, the level is the filter's: the count is enough. -->
              {#if level !== "all"}<span class="muted n">{brand.models.length}</span>{/if}
            </span>
            {#if level === "all"}
            <span class="counts">
              {#each levels as l (l.level)}
                <Status kind={levelStatus(l.level)} label={t("shell.supported.levelCount", { n: l.models.length, label: l.label.toLowerCase() })} chip />
              {/each}
            </span>
            {/if}
          </summary>
          <div class="models">
            {#each byKind(brand.models) as group (group.kind)}
              {@const groupLevels = byLevel(group.models)}
              <div class="type">
                {#if kind === "all"}
                  <h4>{KIND_FILTER[group.kind]()} <span class="muted n">{group.models.length}</span></h4>
                {/if}
                {#each groupLevels as l (l.level)}
                  {#if groupLevels.length > 1}
                    <p class="level small">
                      <Status kind={levelStatus(l.level)} label={l.label} />
                      <span class="muted">{l.note}</span>
                    </p>
                  {/if}
                  <ul class="grid">
                    {#each l.models as m (m.name)}
                      <li class="model">{m.name}{#if m.closed} · {t("shell.supported.closed")}{/if}</li>
                    {/each}
                  </ul>
                {/each}
              </div>
            {/each}
          </div>
        </details>
      {/each}
    </div>
  {/if}
</section>

<style>
  .finder {
    gap: 8px;
  }

  .search-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .search {
    flex: 1 1 220px;
    max-width: 460px;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .filter {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 13px;
  }

  .filter.active,
  .filter.active:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--text);
  }

  .n {
    font-variant-numeric: tabular-nums;
    color: var(--muted);
    font-size: 12px;
  }

  /* No match at this level for the search: still there, so the buttons do not move, but quiet. */
  .filter.zero:not(.active) {
    opacity: 0.55;
  }

  .filter.active .n {
    color: var(--text);
    font-weight: 600;
  }

  .legend {
    margin: 0;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .none {
    gap: 8px;
    align-items: flex-start;
  }

  .none p {
    margin: 0;
  }

  .brands {
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--field);
  }

  details + details {
    border-top: 1px solid var(--line);
  }

  /* The name above its counts on every brand, so the rows line up however many levels a brand has. */
  summary {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 8px 12px;
    cursor: pointer;
    font-size: 14px;
  }

  summary:hover {
    background: var(--panel-2);
  }

  summary:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  .name {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .name .n {
    font-weight: 400;
  }

  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .models {
    padding: 2px 12px 12px;
  }

  .level {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 10px;
    margin: 10px 0 4px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 2px 16px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
    line-height: 1.6;
  }

  .level + .grid,
  .grid:first-child {
    margin-top: 4px;
  }

  .type + .type {
    margin-top: 14px;
  }

  h4 {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin: 8px 0 2px;
    font-size: 13px;
    font-weight: 650;
  }

  h4 .n {
    font-size: 12px;
    font-weight: 400;
  }
</style>
