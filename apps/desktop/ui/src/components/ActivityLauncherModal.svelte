<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { launchActivity, loadCatalog, openActivity, resumeActivity } from "../lib/activities";
  import { activityLauncher, activitySessions, channelActivities } from "../lib/activityState";
  import type { ActivityPlace, ActivityRole, ActivitySummary } from "../lib/activityState";
  import { absoluteUrl } from "../lib/api";
  import type { CatalogEntry } from "../lib/embeddedBridge";
  import type { IconName } from "../lib/icons";
  import { DESKTOP } from "../lib/platform";
  import { app, connectVoice, selectVoiceChannel } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { place: ActivityPlace; onclose: () => void };
  type Filter = "all" | CatalogEntry["kind"];
  type Catalog = { status: "loading" } | { status: "failed" } | { status: "ready"; entries: CatalogEntry[] };

  const FILTERS: Array<{ id: Filter; label: string }> = [
    { id: "all", label: "Toutes" },
    { id: "game", label: "Jeux" },
    { id: "collaborative", label: "Collaboratif" },
    { id: "application", label: "Applications" },
  ];
  const EMPTY: Record<Filter, string> = {
    all: "Aucune activité n'est disponible sur cette instance.",
    game: "Aucun jeu n'est encore installé sur cette instance.",
    collaborative: "Aucune activité collaborative n'est disponible.",
    application: "Aucune application tierce n'a été approuvée par l'administrateur de cette instance.",
  };
  const KINDS: Record<CatalogEntry["kind"], string> = {
    game: "Jeu",
    collaborative: "Collaboratif",
    application: "Application tierce",
  };

  let { place, onclose }: Props = $props();

  let catalog = $state<Catalog>({ status: "loading" });
  let filter = $state<Filter>("all");
  let query = $state("");
  let pending = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let replacing = $state<{ entry: CatalogEntry; message: string } | null>(null);

  const inVoice = $derived(place.voice && $app.voice.connected && $app.voice.channelId === place.channelId);
  const joinable = $derived(
    place.guildId === null || place.voice
      ? []
      : $app.channels.filter((channel) => channel.kind === "voice" && channel.guild_id === place.guildId).slice(0, 3),
  );
  let joining = $state<string | null>(null);
  const active = $derived($channelActivities[place.channelId] ?? []);
  const needle = $derived(query.trim().toLocaleLowerCase("fr"));
  const shown = $derived.by(() => {
    if (catalog.status !== "ready") {
      return [];
    }
    return catalog.entries.filter(
      (entry) =>
        (filter === "all" || entry.kind === filter) &&
        (needle === "" ||
          entry.name.toLocaleLowerCase("fr").includes(needle) ||
          (entry.description ?? "").toLocaleLowerCase("fr").includes(needle)),
    );
  });

  function glyph(entry: CatalogEntry): IconName {
    if (entry.activity_id === "rcord:whiteboard") {
      return "pencil";
    }
    if (entry.activity_id === "rcord:watch") {
      return "play";
    }
    if (entry.activity_id === "rcord:chess") {
      return "crown";
    }
    if (entry.activity_id === "rcord:connect4") {
      return "grid";
    }
    if (entry.activity_id === "rcord:sketch") {
      return "image";
    }
    if (entry.activity_id === "rcord:trivia") {
      return "graduation";
    }
    if (entry.activity_id === "rcord:poker") {
      return "cards";
    }
    if (entry.activity_id === "rcord:codenames") {
      return "key";
    }
    if (entry.activity_id === "rcord:gartic") {
      return "notebook";
    }
    if (entry.activity_id === "rcord:petitbac") {
      return "file";
    }
    return entry.kind === "application" ? "sparkle" : "gamepad";
  }

  function seats(entry: CatalogEntry): string {
    if (entry.min_players >= entry.max_players) {
      return `${entry.max_players} joueur${entry.max_players > 1 ? "s" : ""}`;
    }
    return `${entry.min_players} à ${entry.max_players} joueurs`;
  }

  function blocker(entry: CatalogEntry): string | null {
    if (entry.kind === "application" && DESKTOP) {
      return "Disponible dans le client web : rcord.exe n'ouvre pas les applications tierces.";
    }
    if (entry.voice_only === true && !inVoice) {
      return "Rejoignez un salon vocal pour lancer cette activité.";
    }
    return null;
  }

  async function joinVoice(channelId: string, name: string): Promise<void> {
    if (joining !== null) {
      return;
    }
    joining = channelId;
    failure = null;
    selectVoiceChannel(channelId);
    const joined = await connectVoice();
    joining = null;
    if (joined && $app.voice.channelId === channelId) {
      activityLauncher.set({ channelId, guildId: place.guildId, title: name, voice: true });
    } else {
      failure = "Connexion au salon vocal impossible : vérifiez vos droits et votre micro, puis réessayez.";
    }
  }

  async function load(): Promise<void> {
    catalog = { status: "loading" };
    try {
      catalog = { status: "ready", entries: await loadCatalog() };
    } catch {
      catalog = { status: "failed" };
    }
  }

  async function launch(entry: CatalogEntry, replace: boolean): Promise<void> {
    if (pending !== null) {
      return;
    }
    failure = null;
    replacing = null;
    if (entry.launch === "panel") {
      const watch = await import("../lib/watchTogether").catch(() => null);
      if (watch === null) {
        failure = "Watch Together est indisponible hors ligne : reconnectez-vous puis réessayez.";
        return;
      }
      watch.openWatch();
      onclose();
      return;
    }
    pending = entry.activity_id;
    const outcome = await launchActivity(place, entry.activity_id, replace);
    pending = null;
    if (outcome.status === "launched") {
      onclose();
    } else if (outcome.status === "busy") {
      replacing = { entry, message: outcome.message };
    } else {
      failure = outcome.message;
    }
  }

  async function enter(summary: ActivitySummary, role: ActivityRole): Promise<void> {
    if (pending !== null) {
      return;
    }
    failure = null;
    pending = summary.session_id;
    const issue = await openActivity(summary.session_id, role);
    pending = null;
    if (issue === null) {
      onclose();
    } else {
      failure = issue;
    }
  }

  function resume(summary: ActivitySummary): void {
    resumeActivity(summary.session_id);
    onclose();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      onclose();
    }
  }

  onMount(() => {
    void load();
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer les activités" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="activity-launcher-title"
    data-testid="activity-launcher"
    data-status={catalog.status}
    use:focusTrap
  >
    <div class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="gamepad" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="activity-launcher-title">Activités</h2>
        <p class="ui-dialog-subtitle" data-testid="activity-launcher-place" data-voice={place.voice ? "true" : "false"}>
          {#if place.voice}
            <Icon name="volume" size={12} />
          {/if}
          Dans {place.title}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" data-testid="activity-launcher-close" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </div>

    <div class="filters">
      <div class="chips" role="group" aria-label="Filtrer les activités">
        {#each FILTERS as entry (entry.id)}
          <button
            type="button"
            class="ui-tab"
            aria-pressed={filter === entry.id}
            data-testid={`activity-filter-${entry.id}`}
            onclick={() => (filter = entry.id)}
          >
            {entry.label}
          </button>
        {/each}
      </div>
      <label class="search">
        <Icon name="search" size={16} />
        <span class="sr-only">Rechercher une activité</span>
        <input
          class="ui-field"
          type="search"
          placeholder="Rechercher une activité"
          autocomplete="off"
          bind:value={query}
          data-testid="activity-search"
        />
      </label>
    </div>

    <div class="ui-dialog-body">
      {#if failure !== null}
        <p class="ui-alert danger" role="alert" data-testid="activity-launcher-error">{failure}</p>
      {/if}

      {#if replacing !== null}
        {@const target = replacing.entry}
        <div class="ui-alert warning replace" role="alert" data-testid="activity-replace">
          <p>
            Une activité est déjà en cours dans ce salon vocal. La remplacer par <strong>{target.name}</strong> la fermera pour tous
            ses participants.
          </p>
          <div class="ui-actions">
            <button type="button" class="button-quiet ui-compact" onclick={() => (replacing = null)}>Annuler</button>
            <button type="button" class="button-danger ui-compact" data-testid="activity-replace-confirm" onclick={() => void launch(target, true)}>
              Remplacer l'activité
            </button>
          </div>
        </div>
      {/if}

      {#if active.length > 0}
        <section class="running" aria-labelledby="activity-running-title" data-testid="activity-active">
          <h3 class="ui-label" id="activity-running-title">En cours dans ce salon</h3>
          <ul>
            {#each active as summary (summary.session_id)}
              {@const mine = $activitySessions[summary.session_id] !== undefined}
              {@const full = summary.players >= summary.max_players}
              <li data-testid="activity-active-item" data-session={summary.session_id}>
                <span class="live" aria-hidden="true"></span>
                <span class="what">
                  <strong>{summary.name}</strong>
                  <span>
                    {summary.players}/{summary.max_players} joueur{summary.max_players > 1 ? "s" : ""}
                    {#if summary.spectators > 0}
                      · {summary.spectators} spectateur{summary.spectators > 1 ? "s" : ""}
                    {/if}
                  </span>
                </span>
                {#if mine}
                  <button type="button" class="button-primary ui-compact" data-testid="activity-active-resume" onclick={() => resume(summary)}>
                    Reprendre
                  </button>
                {:else}
                  <button
                    type="button"
                    class="button-quiet ui-compact"
                    disabled={pending !== null}
                    data-testid="activity-active-watch"
                    onclick={() => void enter(summary, "spectator")}
                  >
                    Regarder
                  </button>
                  <button
                    type="button"
                    class="button-primary ui-compact"
                    disabled={pending !== null || full}
                    title={full ? "Toutes les places de joueur sont prises" : undefined}
                    data-testid="activity-active-join"
                    onclick={() => void enter(summary, "player")}
                  >
                    {full ? "Complet" : "Rejoindre l'activité"}
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if catalog.status === "loading"}
        <p class="ui-empty" role="status" data-testid="activity-launcher-loading">Chargement des activités…</p>
      {:else if catalog.status === "failed"}
        <div class="ui-empty" role="alert" data-testid="activity-launcher-failed">
          <p>Le catalogue des activités n'a pas pu être chargé. Vérifiez la connexion au serveur.</p>
          <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
        </div>
      {:else if shown.length === 0}
        <p class="ui-empty" role="status" data-testid="activity-launcher-empty">
          {needle === "" ? EMPTY[filter] : `Aucune activité ne correspond à « ${query.trim()} ».`}
        </p>
      {:else}
        <ul class="grid" aria-label="Activités disponibles" data-testid="activity-grid">
          {#each shown as entry (entry.activity_id)}
            {@const blocked = blocker(entry)}
            {@const icon = entry.kind === "application" ? absoluteUrl(entry.icon_url) : null}
            {@const verb = pending === entry.activity_id ? "Lancement…" : entry.launch === "panel" ? "Ouvrir" : "Lancer"}
            <li class="card" data-testid="activity-card" data-activity={entry.activity_id} data-kind={entry.kind}>
              <div class="top">
                <span class="glyph" data-kind={entry.kind} aria-hidden="true">
                  {#if icon !== null}
                    <img src={icon} alt="" width="40" height="40" loading="lazy" />
                  {:else}
                    <Icon name={glyph(entry)} size={22} />
                  {/if}
                </span>
                <div class="heading">
                  <h3>{entry.name}</h3>
                  <p class="kind">{KINDS[entry.kind]}</p>
                </div>
              </div>
              <p class="description">{entry.description || "Aucune description."}</p>
              <ul class="facts" aria-label="Caractéristiques">
                <li><Icon name="users" size={13} /> {seats(entry)}</li>
                {#if typeof entry.duration_minutes === "number"}
                  <li><Icon name="clock" size={13} /> ≈ {entry.duration_minutes} min</li>
                {/if}
                {#if entry.voice_only === true}
                  <li><Icon name="volume" size={13} /> Salon vocal</li>
                {/if}
                {#if entry.spectators === true}
                  <li><Icon name="eye" size={13} /> Spectateurs</li>
                {/if}
                {#if entry.kind === "application" && typeof entry.origin === "string"}
                  <li class="origin" title="Application approuvée par l'administrateur de l'instance">
                    <Icon name="verified" size={13} />
                    {entry.origin.replace("https://", "")}
                  </li>
                {/if}
              </ul>
              {#if blocked !== null}
                <p class="blocked" data-testid="activity-card-blocked">{blocked}</p>
                {#if entry.voice_only === true && !inVoice && joinable.length > 0}
                  <div class="joins" data-testid="activity-card-join-voice">
                    {#each joinable as room (room.id)}
                      <button
                        type="button"
                        class="button-quiet ui-compact"
                        disabled={joining !== null}
                        onclick={() => void joinVoice(room.id, room.name)}
                      >
                        <Icon name="volume" size={13} />
                        {joining === room.id ? "Connexion…" : `Rejoindre ${room.name}`}
                      </button>
                    {/each}
                  </div>
                {/if}
              {/if}
              <button
                type="button"
                class="button-primary launch"
                disabled={blocked !== null || pending !== null}
                aria-label={`${verb} ${entry.name}`}
                data-testid="activity-launch"
                onclick={() => void launch(entry, false)}
              >
                {verb}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
</div>

<style>
  .panel {
    width: min(880px, calc(100vw - 32px));
    height: min(680px, calc(100vh - 32px));
  }
  .filters {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 8px 14px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .chips {
    display: flex;
    flex: 1 1 auto;
    flex-wrap: wrap;
    gap: 2px;
  }
  .search {
    position: relative;
    display: flex;
    flex: 1 1 220px;
    align-items: center;
    max-width: 320px;
    color: var(--rcord-text-faint);
  }
  .search :global(.icon) {
    position: absolute;
    left: 10px;
    pointer-events: none;
  }
  .search .ui-field {
    padding-left: 32px;
  }
  .replace {
    flex-direction: column;
    gap: 8px;
  }
  .replace p {
    margin: 0;
  }
  .running {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .running ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .running li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 10px;
    padding: 8px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-success-tint);
  }
  .live {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background-color: var(--rcord-success);
  }
  .what {
    display: flex;
    flex: 1 1 160px;
    flex-direction: column;
    min-width: 0;
  }
  .what strong {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .what span {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding: 14px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-raised);
    transition:
      border-color var(--rcord-transition),
      box-shadow var(--rcord-transition);
  }
  .card:hover,
  .card:focus-within {
    border-color: var(--rcord-border-strong);
    box-shadow: var(--rcord-shadow-md);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .glyph {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .glyph[data-kind="collaborative"] {
    background-color: var(--rcord-bg-warning-soft);
  }
  .glyph[data-kind="application"] {
    background-color: var(--rcord-bg-success-tint);
  }
  .glyph img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .heading {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .heading h3 {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  .description {
    display: -webkit-box;
    flex: 1;
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    line-height: 1.45;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .facts li {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    padding: 2px 8px;
    overflow: hidden;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
    white-space: nowrap;
  }
  .facts .origin {
    background-color: var(--rcord-bg-success-tint);
  }
  .blocked {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.4;
  }
  .launch {
    align-self: stretch;
  }
  .joins {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .joins button {
    min-width: 0;
  }
  @media (max-width: 767px) {
    .panel {
      width: 100%;
      height: 100%;
    }
    .search {
      max-width: none;
    }
    .grid {
      grid-template-columns: 1fr;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .card {
      transition: none;
    }
  }
</style>
