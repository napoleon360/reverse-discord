<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import type { Id } from "../lib/api";
  import {
    APP_DISCOVER_TABS,
    DISCOVER_HERO,
    DISCOVER_QUERY_MAX,
    DISCOVER_SECTIONS,
    DISCOVER_TABS,
    appCategoryLabel,
    bannerTone,
    categoryLabel,
    countLabel,
    filterApps,
    filterGuilds,
    onlineLabel,
  } from "../lib/discover";
  import type { AppDiscoverTab, DiscoverTab, DiscoverableApp, DiscoverableGuild } from "../lib/discover";
  import { joinDiscoverable, listDiscoverable, listDiscoverableApps } from "../lib/discoverApi";
  import { discoverSection } from "../lib/discoverSection";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { needsApplication } from "../lib/admission";
  import { openApplication } from "../lib/applicationScreen";
  import { onboardingPanel } from "../lib/panels";
  import { selectGuild } from "../lib/store";
  import { adoptGuild } from "../lib/guildActions";
  import { failureText } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";

  type Details = { kind: "server"; guild: DiscoverableGuild } | { kind: "app"; app: DiscoverableApp };

  const SEARCH_DELAY_MS = 220;
  const SKELETONS = [0, 1, 2, 3, 4, 5, 6, 7];

  let serverTab = $state<DiscoverTab>("home");
  let appTab = $state<AppDiscoverTab>("now");
  let search = $state("");
  let guilds = $state<DiscoverableGuild[]>([]);
  let apps = $state<DiscoverableApp[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let joining = $state<Id | null>(null);
  let details = $state<Details | null>(null);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let generation = 0;

  const section = $derived($discoverSection);
  const hero = $derived(DISCOVER_HERO[section]);
  const shownGuilds = $derived(filterGuilds(guilds, serverTab, search));
  const shownApps = $derived(filterApps(apps, appTab, search));
  const shownCount = $derived(section === "servers" ? shownGuilds.length : shownApps.length);
  const heading = $derived(
    section === "servers"
      ? serverTab === "home"
        ? "Serveurs en vedette"
        : categoryLabel(serverTab)
      : appTab === "now"
        ? "Populaires en ce moment"
        : appCategoryLabel(appTab),
  );
  const searched = $derived(search.trim() !== "");

  async function load(): Promise<void> {
    generation += 1;
    const current = generation;
    loading = true;
    error = null;
    try {
      if (section === "servers") {
        const listed = await listDiscoverable(serverTab, search);
        if (current === generation) {
          guilds = listed;
        }
      } else {
        const listed = await listDiscoverableApps(appTab, search);
        if (current === generation) {
          apps = listed;
        }
      }
    } catch (failure) {
      if (current === generation) {
        error = failureText(failure);
      }
    } finally {
      if (current === generation) {
        loading = false;
      }
    }
  }

  $effect(() => {
    const current = $discoverSection;
    untrack(() => {
      details = null;
      search = "";
      if (current === "servers") {
        guilds = [];
      } else {
        apps = [];
      }
      void load();
    });
  });

  function chooseServerTab(next: DiscoverTab): void {
    if (serverTab !== next) {
      serverTab = next;
      void load();
    }
  }

  function chooseAppTab(next: AppDiscoverTab): void {
    if (appTab !== next) {
      appTab = next;
      void load();
    }
  }

  function typed(): void {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
    searchTimer = setTimeout(() => {
      searchTimer = null;
      void load();
    }, SEARCH_DELAY_MS);
  }

  function clearSearch(): void {
    search = "";
    typed();
  }

  async function join(guild: DiscoverableGuild): Promise<void> {
    if (guild.joined) {
      await selectGuild(guild.id);
      return;
    }
    if (guild.applications === true) {
      details = null;
      await openApplication({ kind: "discover", guildId: guild.id });
      return;
    }
    joining = guild.id;
    error = null;
    try {
      const accepted = await joinDiscoverable(guild.id);
      adoptGuild(accepted.guild);
      guilds = guilds.map((entry) =>
        entry.id === guild.id
          ? { ...entry, joined: true, member_count: entry.member_count + (accepted.joined ? 1 : 0) }
          : entry,
      );
      await selectGuild(accepted.guild_id);
      if (accepted.joined) {
        onboardingPanel.set({ guildId: accepted.guild_id, mode: "welcome" });
      }
    } catch (failure) {
      if (needsApplication(failure)) {
        void openApplication({ kind: "discover", guildId: guild.id });
      } else {
        error = failureText(failure);
      }
    } finally {
      joining = null;
    }
  }

  function verifiedGuild(id: Id, verified: boolean): void {
    guilds = guilds.map((entry) => (entry.id === id ? { ...entry, verified } : entry));
  }

  function verifiedApp(id: Id, verified: boolean): void {
    apps = apps.map((entry) => (entry.id === id ? { ...entry, verified } : entry));
  }

  function installedApp(id: Id, stillInstallable: boolean): void {
    apps = apps.map((entry) =>
      entry.id === id ? { ...entry, guild_count: entry.guild_count + 1, can_install: stillInstallable } : entry,
    );
  }

  onDestroy(() => {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
  });
  let hoveredCard = $state<string | null>(null);
</script>

{#snippet verifiedBadge(kind: string)}
  <span class="verified" title={`${kind} vérifié par l'administration de l'instance`} data-testid="discover-verified">
    <Icon name="verified" size={16} />
    <span class="sr-only">Vérifié</span>
  </span>
{/snippet}

{#snippet banner(id: Id, image: string | null)}
  <div
    class={`banner tone-${bannerTone(id)}`}
    style:background-image={image === null ? undefined : `url("${image}")`}
    aria-hidden="true"
  ></div>
{/snippet}

{#snippet emblem(name: string, image: string | null)}
  <span class="emblem" data-initials={initials(name)} aria-hidden="true">
    {#if image}
      <img src={image} alt="" loading="lazy" />
    {/if}
  </span>
{/snippet}

{#snippet serverCard(guild: DiscoverableGuild)}
  {@const icon = avatarPicture(guild.icon_url, { motion: $motion, hovering: hoveredCard === guild.id })}
  <li
    class="card"
    data-testid="discover-card"
    data-guild-id={guild.id}
    data-category={guild.category ?? ""}
    onpointerenter={() => (hoveredCard = guild.id)}
    onpointerleave={() => (hoveredCard = null)}
  >
    <button
      type="button"
      class="card-hit"
      aria-label={`Aperçu du serveur ${guild.name}`}
      data-testid="discover-card-open"
      onclick={() => (details = { kind: "server", guild })}
    ></button>
    {@render banner(guild.id, avatarPicture(guild.banner_url, { motion: $motion, hovering: hoveredCard === guild.id }))}
    {@render emblem(guild.name, icon)}
    <div class="card-body">
      <h4>
        <span class="name">{guild.name}</span>
        {#if guild.verified}
          {@render verifiedBadge("Serveur")}
        {/if}
      </h4>
      <p class="description">{guild.description || "Aucune description pour l'instant."}</p>
      <footer class="card-foot">
        <span class="stats">
          <span class="stat" data-testid="discover-online"><span class="dot online" aria-hidden="true"></span>{onlineLabel(guild.online_count)}</span>
          <span class="stat" data-testid="discover-members"><span class="dot" aria-hidden="true"></span>{countLabel(guild.member_count, "membre")}</span>
        </span>
        <button
          type="button"
          class={`card-action ${guild.joined ? "button-secondary" : "button-primary"}`}
          disabled={joining !== null}
          data-testid="discover-join"
          onclick={() => void join(guild)}
        >
          {guild.joined ? "Ouvrir" : joining === guild.id ? "Connexion…" : guild.applications === true ? "Postuler" : "Rejoindre"}
        </button>
      </footer>
    </div>
  </li>
{/snippet}

{#snippet appCard(entry: DiscoverableApp)}
  <li
    class="card"
    data-testid="discover-app-card"
    data-app-id={entry.id}
    data-category={entry.category ?? ""}
    onpointerenter={() => (hoveredCard = entry.id)}
    onpointerleave={() => (hoveredCard = null)}
  >
    <button
      type="button"
      class="card-hit"
      aria-label={`Détails de l'application ${entry.name}`}
      data-testid="discover-app-open"
      onclick={() => (details = { kind: "app", app: entry })}
    ></button>
    {@render banner(entry.id, avatarPicture(entry.banner_url, { motion: $motion, hovering: hoveredCard === entry.id }))}
    {@render emblem(entry.name, avatarPicture(entry.icon_url, { motion: $motion, hovering: hoveredCard === entry.id }))}
    <div class="card-body">
      <h4>
        <span class="name">{entry.name}</span>
        {#if entry.verified}
          {@render verifiedBadge("Application")}
        {/if}
      </h4>
      <p class="description">{entry.description || "Aucune description pour l'instant."}</p>
      <footer class="card-foot">
        <ul class="tags" aria-label="Catégories">
          <li class="tag primary">{appCategoryLabel(entry.category)}</li>
          {#each entry.tags as tag (tag)}
            <li class="tag">{tag}</li>
          {/each}
        </ul>
        <button
          type="button"
          class={`card-action ${entry.can_install ? "button-primary" : "button-secondary"}`}
          data-testid={entry.can_install ? "discover-app-add" : "discover-app-details"}
          onclick={() => (details = { kind: "app", app: entry })}
        >
          {entry.can_install ? "Ajouter" : "Détails"}
        </button>
      </footer>
    </div>
  </li>
{/snippet}

<section class="discover" aria-labelledby="discover-hero-title" data-testid="discover-view" data-section={section}>
  <header class="topbar">
    <div class="mobile-sections" role="group" aria-label="Section de Découvrir">
      {#each DISCOVER_SECTIONS as entry (entry.id)}
        <button
          type="button"
          class="tab"
          class:active={section === entry.id}
          aria-pressed={section === entry.id}
          onclick={() => discoverSection.set(entry.id)}
        >
          <Icon name={entry.icon} size={16} />
          {entry.label}
        </button>
      {/each}
    </div>
    <nav class="tabs" aria-label="Catégories" data-testid="discover-tabs">
      {#if section === "servers"}
        {#each DISCOVER_TABS as entry (entry.id)}
          <button
            type="button"
            class="tab"
            class:active={serverTab === entry.id}
            aria-pressed={serverTab === entry.id}
            data-testid={`discover-tab-${entry.id}`}
            onclick={() => chooseServerTab(entry.id)}
          >
            <Icon name={entry.icon} size={16} />
            {entry.label}
          </button>
        {/each}
      {:else}
        {#each APP_DISCOVER_TABS as entry (entry.id)}
          <button
            type="button"
            class="tab"
            class:active={appTab === entry.id}
            aria-pressed={appTab === entry.id}
            data-testid={`discover-app-tab-${entry.id}`}
            onclick={() => chooseAppTab(entry.id)}
          >
            <Icon name={entry.icon} size={16} />
            {entry.label}
          </button>
        {/each}
      {/if}
    </nav>
    <form
      class="search"
      role="search"
      onsubmit={(event) => {
        event.preventDefault();
        void load();
      }}
    >
      <Icon name="search" size={16} />
      <input
        type="search"
        placeholder="Rechercher"
        aria-label={hero.search}
        maxlength={DISCOVER_QUERY_MAX}
        bind:value={search}
        oninput={typed}
        data-testid="discover-search"
      />
    </form>
  </header>

  <div class="scroller">
    <div class="hero" data-testid="discover-hero">
      <span class="glow one" aria-hidden="true"></span>
      <span class="glow two" aria-hidden="true"></span>
      <h2 id="discover-hero-title">{hero.title}</h2>
      <p>{hero.subtitle}</p>
    </div>

    <div class="results" aria-busy={loading}>
      <div class="results-head">
        <h3>{heading}</h3>
        {#if !loading && shownCount > 0}
          <span class="results-count" data-testid="discover-count">{shownCount} résultat{shownCount > 1 ? "s" : ""}</span>
        {/if}
      </div>
      {#if error}
        <div class="ui-alert danger failure" role="alert" data-testid="discover-error">
          <span>{error}</span>
          <button type="button" class="button-secondary ui-compact" onclick={() => void load()}>Réessayer</button>
        </div>
      {/if}
      {#if loading && shownCount === 0}
        <ul class="grid" aria-hidden="true">
          {#each SKELETONS as index (index)}
            <li class="card skeleton">
              <div class="banner"></div>
              <div class="card-body">
                <span class="line wide"></span>
                <span class="line"></span>
                <span class="line short"></span>
              </div>
            </li>
          {/each}
        </ul>
        <p class="sr-only" role="status">Chargement…</p>
      {:else if shownCount === 0}
        <div class="empty" data-testid="discover-empty" role="status">
          <span class="empty-glyph" aria-hidden="true"><Icon name={searched ? "search" : "compass"} size={32} /></span>
          {#if searched}
            <p class="empty-title">Aucun résultat pour « {search.trim()} »</p>
            <p class="ui-hint">Vérifiez l'orthographe ou essayez un autre mot-clé.</p>
            <button type="button" class="button-secondary" data-testid="discover-clear" onclick={clearSearch}>
              Effacer la recherche
            </button>
          {:else if section === "servers"}
            <p class="empty-title">Aucun serveur public dans cette catégorie pour l'instant.</p>
            <p class="ui-hint">Les propriétaires rendent leur serveur visible depuis les paramètres du serveur.</p>
          {:else}
            <p class="empty-title">Aucune application publique dans cette catégorie pour l'instant.</p>
            <p class="ui-hint">Les développeurs rendent leur application visible depuis le portail développeur.</p>
          {/if}
        </div>
      {:else if section === "servers"}
        <ul class="grid" data-testid="discover-grid">
          {#each shownGuilds as guild (guild.id)}
            {@render serverCard(guild)}
          {/each}
        </ul>
      {:else}
        <ul class="grid" data-testid="discover-app-grid">
          {#each shownApps as entry (entry.id)}
            {@render appCard(entry)}
          {/each}
        </ul>
      {/if}
    </div>
  </div>
</section>

{#if details !== null}
  {#await import("./DiscoverDetails.svelte") then loaded}
    {#if details !== null}
      <loaded.default
        target={details}
        joining={details.kind === "server" && joining === details.guild.id}
        onclose={() => (details = null)}
        onjoin={(guild) => void join(guild)}
        onverifiedguild={verifiedGuild}
        onverifiedapp={verifiedApp}
        oninstalled={installedApp}
      />
    {/if}
  {:catch}
    <p class="ui-alert danger floating" role="alert">Les détails n'ont pas pu être chargés.</p>
  {/await}
{/if}

<style>
  .discover {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background-color: var(--rcord-bg-primary);
  }
  .topbar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    min-height: var(--rcord-header-height);
    padding: 8px 16px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-bg-primary);
  }
  .mobile-sections {
    display: none;
  }
  .tabs {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tab {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    min-height: 2rem;
    padding: 0 12px;
    border: 0;
    border-radius: var(--rcord-radius-md);
    background-color: transparent;
    color: var(--rcord-text-muted);
    font: inherit;
    font-size: var(--rcord-font-size-base);
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .tab:hover {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong);
  }
  .tab.active {
    background-color: var(--rcord-bg-selected-strong);
    color: var(--rcord-text-strong);
  }
  .search {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    box-sizing: border-box;
    width: 15rem;
    height: 2.125rem;
    margin-left: auto;
    padding: 0 10px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    transition:
      border-color var(--rcord-transition),
      box-shadow var(--rcord-transition);
  }
  .search:focus-within {
    border-color: var(--rcord-brand);
    box-shadow: 0 0 0 3px var(--rcord-glow-brand);
  }
  .search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-base);
    box-shadow: none;
  }
  .search input:focus-visible {
    outline: none;
    box-shadow: none;
  }
  .scroller {
    flex: 1;
    min-height: 0;
    padding: 16px 24px 32px;
    overflow-y: auto;
  }
  .hero {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 13rem;
    padding: 32px 24px;
    overflow: hidden;
    border-radius: var(--rcord-radius-xl);
    background-image: linear-gradient(120deg, var(--rcord-discover-hero-start) 0%, var(--rcord-discover-hero-end) 100%);
    color: var(--rcord-discover-hero-text);
    text-align: center;
  }
  .glow {
    position: absolute;
    border-radius: 50%;
    background-color: var(--rcord-discover-hero-glow);
    pointer-events: none;
  }
  .glow.one {
    top: -5rem;
    left: -3rem;
    width: 16rem;
    height: 16rem;
  }
  .glow.two {
    right: -4rem;
    bottom: -6rem;
    width: 20rem;
    height: 20rem;
  }
  .hero h2 {
    position: relative;
    max-width: 40rem;
    margin: 0;
    color: var(--rcord-discover-hero-text);
    font-size: 1.875rem;
    font-weight: 900;
    line-height: 1.15;
    letter-spacing: 0.01em;
  }
  .hero p {
    position: relative;
    max-width: 36rem;
    margin: 0;
    color: var(--rcord-discover-hero-muted);
    font-size: var(--rcord-font-size-lg);
    line-height: 1.45;
  }
  .results {
    container-type: inline-size;
    padding-top: 24px;
  }
  .results-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    margin-bottom: 14px;
  }
  .results-head h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xl);
    font-weight: 800;
  }
  .results-count {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-md);
  }
  .failure {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 14px;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  @container (min-width: 460px) {
    .grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @container (min-width: 720px) {
    .grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  @container (min-width: 960px) {
    .grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-raised);
    box-shadow: var(--rcord-shadow-sm);
    transition:
      transform var(--rcord-transition),
      box-shadow var(--rcord-transition),
      background-color var(--rcord-transition);
  }
  .card:not(.skeleton):hover,
  .card:focus-within {
    background-color: var(--rcord-bg-hover);
    box-shadow: var(--rcord-shadow-md);
    transform: translateY(-2px);
  }
  .card-hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: inherit;
    background-color: transparent;
    cursor: pointer;
  }
  .card-hit:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .banner {
    flex: none;
    height: 8.5rem;
    background-color: var(--rcord-surface-inset);
    background-position: center;
    background-size: cover;
  }
  .banner.tone-0 {
    background-image: var(--rcord-discover-tone-0);
  }
  .banner.tone-1 {
    background-image: var(--rcord-discover-tone-1);
  }
  .banner.tone-2 {
    background-image: var(--rcord-discover-tone-2);
  }
  .banner.tone-3 {
    background-image: var(--rcord-discover-tone-3);
  }
  .banner.tone-4 {
    background-image: var(--rcord-discover-tone-4);
  }
  .banner.tone-5 {
    background-image: var(--rcord-discover-tone-5);
  }
  .emblem {
    position: absolute;
    top: calc(8.5rem - 1.75rem);
    left: 14px;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: 3.5rem;
    height: 3.5rem;
    overflow: hidden;
    border: 4px solid var(--rcord-surface-raised);
    border-radius: 1rem;
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-weight: 800;
    pointer-events: none;
    transition: border-color var(--rcord-transition);
  }
  .card:hover .emblem,
  .card:focus-within .emblem {
    border-color: var(--rcord-bg-hover);
  }
  .emblem:empty::before {
    content: attr(data-initials);
  }
  .emblem img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .card-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    padding: 2.25rem 14px 14px;
  }
  h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: 700;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .verified {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.25rem;
    height: 1.25rem;
    border-radius: 50%;
    background-color: var(--rcord-discover-verified);
    color: var(--rcord-discover-verified-text);
  }
  .description {
    display: -webkit-box;
    flex: 1;
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-base);
    line-height: 1.4;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  .card-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 6px;
  }
  .stats {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    min-width: 0;
  }
  .stat {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-md);
    white-space: nowrap;
  }
  .dot {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background-color: var(--rcord-discover-offline);
  }
  .dot.online {
    background-color: var(--rcord-discover-online);
  }
  .card-action {
    position: relative;
    z-index: 2;
    flex: none;
    min-height: 2rem;
    padding: 0 14px;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tag {
    padding: 2px 8px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-weight: 600;
    white-space: nowrap;
  }
  .tag.primary {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .skeleton .banner {
    background-image: none;
  }
  .line {
    display: block;
    width: 70%;
    height: 0.75rem;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
    animation: shimmer 1.4s ease-in-out infinite alternate;
  }
  .line.wide {
    width: 85%;
    height: 1rem;
  }
  .line.short {
    width: 45%;
  }
  @keyframes shimmer {
    from {
      opacity: 0.55;
    }
    to {
      opacity: 1;
    }
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 56px 16px;
    color: var(--rcord-text-muted);
    text-align: center;
  }
  .empty-glyph {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 4rem;
    height: 4rem;
    border-radius: 50%;
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
  }
  .empty-title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: 700;
  }
  .empty p {
    margin: 0;
  }
  .floating {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: var(--z-popover);
  }
  @media (prefers-reduced-motion: reduce) {
    .card,
    .line {
      transition: none;
      animation: none;
    }
    .card:not(.skeleton):hover,
    .card:focus-within {
      transform: none;
    }
  }
  @media (max-width: 767px) {
    .topbar {
      flex-wrap: wrap;
      gap: 8px;
      padding: 8px;
    }
    .mobile-sections {
      display: flex;
      flex: 1 1 100%;
      gap: 4px;
    }
    .mobile-sections .tab,
    .tab {
      min-height: 44px;
    }
    .tabs {
      flex: 1 1 100%;
      order: 3;
    }
    .search {
      flex: 1 1 100%;
      width: auto;
      height: 44px;
      margin-left: 0;
    }
    .scroller {
      padding: 12px 8px 24px;
    }
    .hero {
      min-height: 10rem;
      padding: 24px 14px;
    }
    .hero h2 {
      font-size: 1.375rem;
    }
    .card-action {
      min-height: 44px;
    }
  }
</style>
