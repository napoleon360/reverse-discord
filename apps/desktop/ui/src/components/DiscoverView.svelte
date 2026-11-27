<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { Id } from "../lib/api";
  import { DISCOVER_QUERY_MAX, DISCOVER_TABS, categoryLabel, countLabel, onlineLabel } from "../lib/discover";
  import type { DiscoverTab, DiscoverableGuild } from "../lib/discover";
  import { joinDiscoverable, listDiscoverable } from "../lib/discoverApi";
  import { avatarSource, initials } from "../lib/format";
  import { adoptGuild, failureText, selectGuild } from "../lib/store";
  import Icon from "./Icon.svelte";

  const SEARCH_DELAY_MS = 250;

  let tab = $state<DiscoverTab>("home");
  let search = $state("");
  let guilds = $state<DiscoverableGuild[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let joining = $state<Id | null>(null);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let generation = 0;

  const heading = $derived(tab === "home" ? "Communautés en vedette" : categoryLabel(tab));

  async function load(): Promise<void> {
    generation += 1;
    const current = generation;
    loading = true;
    error = null;
    try {
      const listed = await listDiscoverable(tab, search);
      if (current === generation) {
        guilds = listed;
      }
    } catch (failure) {
      if (current === generation) {
        error = failureText(failure);
        guilds = [];
      }
    } finally {
      if (current === generation) {
        loading = false;
      }
    }
  }

  function choose(next: DiscoverTab): void {
    if (tab !== next) {
      tab = next;
      void load();
    }
  }

  function typed(): void {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
    searchTimer = setTimeout(() => void load(), SEARCH_DELAY_MS);
  }

  async function join(guild: DiscoverableGuild): Promise<void> {
    if (guild.joined) {
      await selectGuild(guild.id);
      return;
    }
    joining = guild.id;
    error = null;
    try {
      const accepted = await joinDiscoverable(guild.id);
      adoptGuild(accepted.guild);
      guilds = guilds.map((entry) =>
        entry.id === guild.id ? { ...entry, joined: true, member_count: entry.member_count + (accepted.joined ? 1 : 0) } : entry,
      );
      await selectGuild(accepted.guild_id);
    } catch (failure) {
      error = failureText(failure);
    } finally {
      joining = null;
    }
  }

  onMount(() => {
    void load();
  });

  onDestroy(() => {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
  });
</script>

<section class="discover" aria-labelledby="discover-title" data-testid="discover-view">
  <header class="hero">
    <div class="hero-text">
      <h2 id="discover-title">Trouve ta communauté sur rcord</h2>
      <p>Des jeux à la musique en passant par les études, il y a une place pour toi.</p>
    </div>
    <form class="search" role="search" onsubmit={(event) => { event.preventDefault(); void load(); }}>
      <Icon name="search" size={18} />
      <input
        type="search"
        placeholder="Explorer les communautés"
        aria-label="Rechercher une communauté"
        maxlength={DISCOVER_QUERY_MAX}
        bind:value={search}
        oninput={typed}
        data-testid="discover-search"
      />
    </form>
  </header>

  <nav class="tabs" aria-label="Catégories">
    {#each DISCOVER_TABS as entry (entry.id)}
      <button
        type="button"
        class="tab"
        class:active={tab === entry.id}
        aria-pressed={tab === entry.id}
        data-testid={`discover-tab-${entry.id}`}
        onclick={() => choose(entry.id)}
      >
        <Icon name={entry.icon} size={16} />
        {entry.label}
      </button>
    {/each}
  </nav>

  <div class="results">
    <h3>{heading}</h3>
    {#if error}
      <p class="ui-alert danger" role="alert" data-testid="discover-error">{error}</p>
    {/if}
    {#if loading && guilds.length === 0}
      <p class="ui-hint" role="status">Chargement des communautés…</p>
    {:else if guilds.length === 0}
      <div class="empty" data-testid="discover-empty">
        <Icon name="compass" size={36} />
        <p>Aucun serveur public ne correspond pour l'instant.</p>
        <p class="ui-hint">Les propriétaires choisissent de rendre leur serveur visible dans les paramètres du serveur.</p>
      </div>
    {:else}
      <ul class="grid" data-testid="discover-grid">
        {#each guilds as guild (guild.id)}
          {@const banner = avatarSource(guild.banner_url)}
          {@const icon = avatarSource(guild.icon_url)}
          <li class="card" data-testid="discover-card">
            <div class="banner" style:background-image={banner === null ? undefined : `url("${banner}")`}></div>
            <span class="icon" data-initials={initials(guild.name)}>
              {#if icon}
                <img src={icon} alt="" loading="lazy" />
              {/if}
            </span>
            <div class="card-body">
              <h4>{guild.name}</h4>
              <span class="category">{categoryLabel(guild.category)}</span>
              <p class="description">{guild.description || "Aucune description."}</p>
              <p class="counts">
                <span class="dot online" aria-hidden="true"></span>{onlineLabel(guild.online_count)}
                <span class="dot" aria-hidden="true"></span>{countLabel(guild.member_count, "membre")}
              </p>
              <button
                type="button"
                class={guild.joined ? "button-secondary" : "button-primary"}
                disabled={joining !== null}
                data-testid="discover-join"
                onclick={() => void join(guild)}
              >
                {guild.joined ? "Ouvrir" : joining === guild.id ? "Connexion…" : "Rejoindre"}
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</section>

<style>
  .discover {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    background-color: var(--surface-base, var(--rcord-bg-primary));
  }
  .hero {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 18px;
    min-height: 220px;
    margin: 16px;
    padding: 32px 24px;
    border-radius: var(--radius-xl);
    background:
      radial-gradient(circle at 20% 20%, color-mix(in srgb, var(--brand) 55%, transparent), transparent 60%),
      radial-gradient(circle at 80% 80%, color-mix(in srgb, #eb459e 40%, transparent), transparent 55%),
      var(--brand-gradient, var(--accent));
    color: #fff;
    text-align: center;
  }
  .hero h2 {
    margin: 0;
    font-size: 1.75rem;
    font-weight: 800;
  }
  .hero p {
    margin: 6px 0 0;
    font-size: 1rem;
    opacity: 0.9;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    width: min(560px, 100%);
    padding: 0 14px;
    border-radius: var(--radius-lg);
    background-color: color-mix(in srgb, #fff 94%, transparent);
    color: #4e5058;
  }
  .search input {
    flex: 1;
    min-height: 44px;
    padding: 0;
    border: 0;
    background: transparent;
    color: #1e1f22;
    font-size: 1rem;
    box-shadow: none;
  }
  .search input:focus-visible {
    outline: none;
    box-shadow: none;
  }
  .search:focus-within {
    box-shadow: 0 0 0 3px color-mix(in srgb, #fff 45%, transparent);
  }
  .tabs {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 6px;
    padding: 0 16px 8px;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-pill);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .tab:hover {
    color: var(--text-strong);
  }
  .tab.active {
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  .results {
    padding: 8px 16px 24px;
  }
  .results h3 {
    margin: 8px 0 12px;
    color: var(--text-strong);
    font-size: 1.125rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
    transition:
      transform var(--transition),
      box-shadow var(--transition);
  }
  .card:hover {
    box-shadow: var(--shadow-md);
    transform: translateY(-2px);
  }
  .banner {
    height: 96px;
    background-color: color-mix(in srgb, var(--brand) 35%, var(--surface-inset));
    background-position: center;
    background-size: cover;
  }
  .icon {
    position: absolute;
    top: 64px;
    left: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 52px;
    height: 52px;
    overflow: hidden;
    border: 4px solid var(--surface-raised);
    border-radius: 16px;
    background-color: var(--surface-inset);
    color: var(--text-strong);
    font-weight: 800;
  }
  .icon:empty::before {
    content: attr(data-initials);
  }
  .icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .card-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    padding: 30px 14px 14px;
  }
  h4 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1rem;
  }
  .category {
    color: var(--text-accent);
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
  }
  .description {
    flex: 1;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.875rem;
    line-height: 1.35;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .counts {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  .dot {
    width: 8px;
    height: 8px;
    margin-left: 4px;
    border-radius: 50%;
    background-color: var(--text-faint);
  }
  .dot.online {
    margin-left: 0;
    background-color: var(--success);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 48px 16px;
    color: var(--text-muted);
    text-align: center;
  }
  @media (max-width: 767px) {
    .hero {
      min-height: 180px;
      margin: 8px;
      padding: 24px 14px;
    }
    .hero h2 {
      font-size: 1.375rem;
    }
  }
</style>
