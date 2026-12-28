<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { ownName } from "../../lib/look";
  import { checkMods, watchMods } from "../../lib/mods/guardWatch";
  import { CLASS_LABEL, MARKET_VIEW_KEY, fetchCatalog, installsText, marketError, marketPolicy, starsText } from "../../lib/mods/marketplace";
  import type { CatalogQuery, MarketClass, MarketMod, MarketPolicy, MarketSort } from "../../lib/mods/marketplace";
  import { installedFor, marketRegistry } from "../../lib/mods/marketRegistry";
  import { onDispatch } from "../../lib/panels";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { safe: boolean };

  let { safe }: Props = $props();

  const PAGE = 24;
  const SEARCH_DELAY_MS = 300;

  const KINDS: ReadonlyArray<{ value: string; label: string }> = [
    { value: "", label: "Tous les types" },
    { value: "theme", label: "Thèmes" },
    { value: "soundpack", label: "Packs de sons" },
    { value: "plugin", label: "Plugins JavaScript" },
  ];
  const SORTS: ReadonlyArray<{ value: MarketSort; label: string }> = [
    { value: "popular", label: "Les plus installés" },
    { value: "recent", label: "Les plus récents" },
    { value: "rating", label: "Les mieux notés" },
  ];

  type View = { q: string; kind: MarketClass | null; verifiedOnly: boolean; sort: MarketSort; open: Id | null };

  const stored = readView();
  let policy = $state<MarketPolicy | null>(null);
  let policyError = $state<string | null>(null);
  let search = $state(stored.q);
  let kind = $state<MarketClass | null>(stored.kind);
  let verifiedOnly = $state(stored.verifiedOnly);
  let sort = $state<MarketSort>(stored.sort);
  let openId = $state<Id | null>(stored.open);
  let mods = $state<MarketMod[]>([]);
  let featured = $state<MarketMod[]>([]);
  let total = $state(0);
  let loading = $state(true);
  let more = $state(false);
  let error = $state<string | null>(null);
  let offline = $state(typeof navigator !== "undefined" && !navigator.onLine);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let ticket = 0;
  let stopRelay: (() => void) | null = null;

  const loadDetail = () => import("./MarketDetail.svelte");
  const kindOptions = $derived(policy?.allow_js_plugins === false ? KINDS.filter((entry) => entry.value !== "plugin") : KINDS);
  const filtered = $derived(search.trim() !== "" || kind !== null || verifiedOnly);
  const updates = $derived(
    Object.values($marketRegistry.updates).flatMap((update) => {
      const entry = $marketRegistry.installed[update.id];
      return entry === undefined ? [] : [{ id: update.id, name: entry.name, version: update.version }];
    }),
  );
  const withdrawn = $derived($marketRegistry.withdrawn.flatMap((id) => ($marketRegistry.installed[id] === undefined ? [] : [$marketRegistry.installed[id]])));
  const elsewhere = $derived($marketRegistry.elsewhere.filter((mod) => installedFor($marketRegistry, mod.id) === null));

  function readView(): View {
    const fallback: View = { q: "", kind: null, verifiedOnly: false, sort: "popular", open: null };
    try {
      const raw = sessionStorage.getItem(ownName(MARKET_VIEW_KEY));
      if (raw === null) {
        return fallback;
      }
      const parsed = JSON.parse(raw) as Partial<View>;
      return {
        q: typeof parsed.q === "string" ? parsed.q.slice(0, 64) : "",
        kind: parsed.kind === "theme" || parsed.kind === "soundpack" || parsed.kind === "plugin" ? parsed.kind : null,
        verifiedOnly: parsed.verifiedOnly === true,
        sort: parsed.sort === "recent" || parsed.sort === "rating" ? parsed.sort : "popular",
        open: typeof parsed.open === "string" && /^\d{1,20}$/.test(parsed.open) ? parsed.open : null,
      };
    } catch {
      return fallback;
    }
  }

  function keepView(): void {
    try {
      sessionStorage.setItem(ownName(MARKET_VIEW_KEY), JSON.stringify({ q: search, kind, verifiedOnly, sort, open: openId }));
    } catch {
      return;
    }
  }

  function query(offset: number): CatalogQuery {
    return { q: search, kind, verifiedOnly, sort, offset };
  }

  async function loadPolicy(): Promise<void> {
    policyError = null;
    try {
      policy = await marketPolicy();
      if (policy.enabled) {
        await load(false);
      } else {
        loading = false;
      }
    } catch (failure) {
      loading = false;
      policyError = marketError(failure, "Le Marketplace ne répond pas : réessayez dans un instant.");
    }
  }

  async function load(append: boolean): Promise<void> {
    const mine = ++ticket;
    if (append) {
      more = true;
    } else {
      loading = true;
    }
    error = null;
    try {
      const page = await fetchCatalog(query(append ? mods.length : 0), PAGE);
      if (mine !== ticket) {
        return;
      }
      mods = append ? [...mods, ...page.mods.filter((mod) => !mods.some((known) => known.id === mod.id))] : page.mods;
      featured = page.featured;
      total = page.total;
    } catch (failure) {
      if (mine === ticket) {
        error = marketError(failure, "Le catalogue n'a pas pu être chargé.");
      }
    } finally {
      if (mine === ticket) {
        loading = false;
        more = false;
      }
    }
    keepView();
  }

  function onSearch(event: Event): void {
    search = (event.currentTarget as HTMLInputElement).value.slice(0, 64);
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
    searchTimer = setTimeout(() => {
      searchTimer = null;
      void load(false);
    }, SEARCH_DELAY_MS);
  }

  function setKind(value: string): void {
    kind = value === "" ? null : (value as MarketClass);
    void load(false);
  }

  function setSort(value: string): void {
    sort = value as MarketSort;
    void load(false);
  }

  function setVerified(on: boolean): void {
    verifiedOnly = on;
    void load(false);
  }

  function clearFilters(): void {
    search = "";
    kind = null;
    verifiedOnly = false;
    void load(false);
  }

  function open(id: Id): void {
    openId = id;
    keepView();
  }

  function back(): void {
    const left = openId;
    openId = null;
    keepView();
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-market-card="${left}"] .card-open`)?.focus());
  }

  function changed(mod: MarketMod): void {
    mods = mods.map((entry) => (entry.id === mod.id ? { ...entry, ...mod } : entry));
    featured = featured.map((entry) => (entry.id === mod.id ? { ...entry, ...mod } : entry));
  }

  function gone(id: Id): void {
    const listed = mods.some((entry) => entry.id === id);
    mods = mods.filter((entry) => entry.id !== id);
    featured = featured.filter((entry) => entry.id !== id);
    if (listed) {
      total = Math.max(0, total - 1);
    }
  }

  function onOnline(): void {
    offline = false;
    if (policy === null || error !== null) {
      void loadPolicy();
    }
  }

  function onOffline(): void {
    offline = true;
  }

  onMount(() => {
    stopRelay = onDispatch((event, payload) => {
      if (event === "MOD_REVOKED" && typeof payload.id === "string") {
        gone(payload.id);
        if (openId === payload.id) {
          back();
        }
      }
    });
    window.addEventListener("online", onOnline);
    window.addEventListener("offline", onOffline);
    watchMods("settings");
    void checkMods();
    void loadPolicy();
  });

  onDestroy(() => {
    stopRelay?.();
    window.removeEventListener("online", onOnline);
    window.removeEventListener("offline", onOffline);
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
  });
</script>

{#snippet card(mod: MarketMod, place: "elsewhere" | "featured" | "grid")}
  {@const installed = installedFor($marketRegistry, mod.id)}
  <li class="card" class:highlighted={place === "featured"} data-testid="market-card" data-market-card={mod.id} data-mod-class={mod.class}>
    <button type="button" class="card-open" data-testid="market-card-open" aria-describedby={`market-card-meta-${place}-${mod.id}`} onclick={() => open(mod.id)}>
      <span class="card-mark" aria-hidden="true">
        <Icon name={mod.class === "theme" ? "layout" : mod.class === "soundpack" ? "volume" : "file"} size={18} />
      </span>
      <span class="card-text">
        <bdi class="card-name" data-testid="market-card-name">{mod.name}</bdi>
        <span class="card-author">par <bdi class="mod-text">{mod.author.username}</bdi></span>
      </span>
    </button>
    {#if mod.summary !== ""}
      <p class="card-summary"><bdi>{mod.summary}</bdi></p>
    {/if}
    <div class="badges">
      {#if mod.verified}
        <span class="ui-badge success" data-testid="market-badge-verified"><Icon name="verified" size={12} />Vérifié</span>
      {/if}
      {#if mod.class === "plugin"}
        <span class="ui-badge warning" data-testid="market-badge-js">JavaScript isolé</span>
      {:else}
        <span class="ui-badge" data-testid="market-badge-declarative">Déclaratif</span>
      {/if}
      <span class="ui-badge">{CLASS_LABEL[mod.class]}</span>
      {#if installed !== null}
        <span class="ui-badge accent" data-testid="market-badge-installed">Installé</span>
      {/if}
    </div>
    <p class="card-meta num" id={`market-card-meta-${place}-${mod.id}`}>
      {CLASS_LABEL[mod.class]}{mod.version !== null ? ` · v${mod.version}` : ""} · {starsText(mod.rating_average, mod.rating_count)} · {installsText(mod.installs)}
    </p>
  </li>
{/snippet}

<section class="ui-section market" id="settings-anchor-marketplace" aria-labelledby="market-title" data-testid="marketplace-panel">
  <h3 class="market-title" id="market-title">Marketplace de l'instance</h3>
  {#if offline}
    <p class="ui-alert warning" role="status" data-testid="market-offline">
      Vous êtes hors ligne : le catalogue reprendra dès le retour de la connexion. Vos mods installés restent actifs.
    </p>
  {/if}
  {#if policyError !== null}
    <div class="ui-alert danger" role="alert" data-testid="market-policy-error">
      <span>{policyError}</span>
      <button type="button" class="button-secondary ui-compact" onclick={() => void loadPolicy()}>Réessayer</button>
    </div>
  {:else if policy === null}
    <p class="ui-hint" role="status" data-testid="market-loading">Chargement du Marketplace…</p>
  {:else if !policy.enabled}
    <p class="ui-empty" data-testid="market-disabled">
      Le Marketplace est désactivé sur cette instance. Vous pouvez toujours importer un fichier .rcordmod depuis les autres
      onglets ; les révocations décidées par l'administration continuent de s'appliquer à vos mods.
    </p>
  {:else if openId !== null}
    {#await loadDetail()}
      <p class="ui-hint" role="status">Chargement de la fiche…</p>
    {:then loaded}
      {#key openId}
        <loaded.default modId={openId} {policy} {safe} onback={back} onchanged={changed} ongone={gone} />
      {/key}
    {:catch}
      <p class="ui-alert warning" role="status" data-testid="lazy-offline">Fiche indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {:else}
    <p class="ui-hint">
      Thèmes, packs de sons et plugins partagés par les membres de cette instance. Chaque archive est revérifiée par le
      serveur à l'envoi, puis par rcord sur votre appareil avant toute installation, avec son empreinte SHA-256. Les plugins
      JavaScript ne sont publiés qu'après une relecture de leur code par l'administration.
    </p>
    <div class="filters" role="search" aria-label="Rechercher dans le Marketplace">
      <label class="search">
        <span class="sr-only">Rechercher un mod</span>
        <Icon name="search" size={16} />
        <input
          class="ui-field"
          type="search"
          maxlength="64"
          placeholder="Rechercher un nom, une description ou un auteur"
          value={search}
          data-testid="market-search"
          oninput={onSearch}
        />
      </label>
      <RcordSelect label="Type de mod" testid="market-kind" value={kind ?? ""} options={kindOptions} onchange={setKind} />
      <RcordSelect label="Tri" testid="market-sort" value={sort} options={SORTS} onchange={setSort} />
      <RcordSwitch label="Vérifiés seulement" checked={verifiedOnly} testid="market-verified-only" onchange={setVerified} />
    </div>
    {#if updates.length > 0 || withdrawn.length > 0}
      <section class="yours" aria-labelledby="market-yours-title" data-testid="market-yours">
        <h4 id="market-yours-title"><Icon name="refresh" size={14} />Vos mods installés</h4>
        <ul class="notes">
          {#each updates as update (update.id)}
            <li data-testid="market-update-available">
              <span class="grow">Mise à jour disponible : « <bdi class="mod-text">{update.name}</bdi> » en version {update.version}.</span>
              <button type="button" class="button-secondary ui-compact" onclick={() => open(update.id)}>Voir la mise à jour</button>
            </li>
          {/each}
          {#each withdrawn as entry (entry.modId)}
            <li data-testid="market-withdrawn">
              <span class="grow">« <bdi class="mod-text">{entry.name}</bdi> » a été retiré du Marketplace par son auteur : il reste installé sur cet appareil pour ce compte.</span>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    {#if elsewhere.length > 0 && !filtered}
      <section class="featured" aria-labelledby="market-elsewhere-title" data-testid="market-elsewhere">
        <h4 id="market-elsewhere-title"><Icon name="server" size={14} />Installés sur vos autres appareils</h4>
        <ul class="grid">
          {#each elsewhere as mod (mod.id)}
            {@render card(mod, "elsewhere")}
          {/each}
        </ul>
      </section>
    {/if}
    {#if featured.length > 0 && !filtered}
      <section class="featured" aria-labelledby="market-featured-title" data-testid="market-featured">
        <h4 id="market-featured-title"><Icon name="star" size={14} />Sélection de l'instance</h4>
        <ul class="grid">
          {#each featured as mod (mod.id)}
            {@render card(mod, "featured")}
          {/each}
        </ul>
      </section>
    {/if}
    {#if error !== null}
      <div class="ui-alert danger" role="alert" data-testid="market-error">
        <span>{error}</span>
        <button type="button" class="button-secondary ui-compact" onclick={() => void load(false)}>Réessayer</button>
      </div>
    {/if}
    {#if loading}
      <p class="ui-hint" role="status" data-testid="market-loading">Chargement du catalogue…</p>
    {:else if mods.length === 0 && error === null}
      <div class="ui-empty" data-testid="market-empty">
        {#if filtered}
          <p>Aucun mod ne correspond à cette recherche.</p>
          <button type="button" class="button-secondary ui-compact" data-testid="market-clear" onclick={clearFilters}>Effacer les filtres</button>
        {:else}
          <p>Aucun mod n'est encore publié sur cette instance. Publiez le vôtre depuis l'onglet « Mes créations ».</p>
        {/if}
      </div>
    {:else if mods.length > 0}
      <p class="ui-hint num" role="status" data-testid="market-total">{total} mod{total > 1 ? "s" : ""}</p>
      <ul class="grid" data-testid="market-grid">
        {#each mods as mod (mod.id)}
          {@render card(mod, "grid")}
        {/each}
      </ul>
      {#if mods.length < total}
        <div class="ui-actions">
          <button type="button" class="button-secondary" data-testid="market-more" disabled={more} onclick={() => void load(true)}>
            {more ? "Chargement…" : "Afficher plus de mods"}
          </button>
        </div>
      {/if}
    {/if}
  {/if}
</section>

<style>
  .market {
    gap: 12px;
  }
  .market-title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .filters {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(150px, auto) minmax(150px, auto) auto;
    align-items: center;
    gap: 8px;
  }
  .search {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
    color: var(--rcord-text-muted);
  }
  .search :global(svg) {
    position: absolute;
    left: 10px;
    pointer-events: none;
  }
  .search input {
    padding-left: 32px;
  }
  .featured {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .featured h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .yours {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
  }
  .yours h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .notes {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .notes li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: var(--rcord-font-size-sm);
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .card.highlighted {
    border-color: var(--rcord-border-strong);
  }
  .card-open {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    text-align: start;
    cursor: pointer;
  }
  .card-open:hover .card-name {
    text-decoration: underline;
  }
  .card-open:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
    border-radius: var(--rcord-radius-xs);
  }
  .card-mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .card-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .card-name {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card-author {
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card-summary {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .card-meta {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .mod-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-raised);
    overflow-wrap: anywhere;
  }
  .ui-alert {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .ui-empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }
  .ui-empty p {
    margin: 0;
  }
  @media (max-width: 767px) {
    .filters {
      grid-template-columns: minmax(0, 1fr);
    }
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
