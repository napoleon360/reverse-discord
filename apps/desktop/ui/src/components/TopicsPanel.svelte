<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { fly } from "svelte/transition";
  import type { Id } from "../lib/api";
  import { escapeLayer } from "../lib/escapeStack";
  import { onDispatch, topicsPanel } from "../lib/panels";
  import { coverConversation, layeredPanels } from "../lib/panelCover";
  import type { TopicsView } from "../lib/panels";
  import { localeTag } from "../lib/format";
  import { PAUSE_NOTES, STATE_NOTES, countLabel, periodLabel } from "../lib/socialText";
  import { app, describe, jumpToMessage } from "../lib/store";
  import { channelSummaries, reportSummary, withdrawSummary } from "../lib/summaries";
  import type { ChannelSummaries, ChannelSummary } from "../lib/summaries";
  import Icon from "./Icon.svelte";

  type Props = { view: TopicsView };

  let { view }: Props = $props();

  const REFRESH_DELAY_MS = 400;

  let loaded = $state<ChannelSummaries | null>(null);
  let topics = $state<ChannelSummary[]>([]);
  let loading = $state(true);
  let loadingMore = $state(false);
  let failure = $state<string | null>(null);
  let offline = $state(false);
  let notice = $state("");
  let acting = $state<Id | null>(null);
  let confirming = $state<Id | null>(null);
  let actionError = $state<string | null>(null);
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;
  let generation = 0;
  let drawer: HTMLElement | undefined = $state();

  const missed = $derived(view.after !== null);
  const channelName = $derived($app.channels.find((entry) => entry.id === view.channelId)?.name ?? "ce salon");
  const titleId = "topics-panel-title";

  async function load(): Promise<void> {
    const ticket = ++generation;
    loading = true;
    failure = null;
    offline = false;
    try {
      const page = await channelSummaries(view.channelId, view.after === null ? {} : { after: view.after });
      if (ticket !== generation) {
        return;
      }
      loaded = page;
      topics = page.topics;
    } catch (error) {
      if (ticket !== generation) {
        return;
      }
      offline = typeof navigator !== "undefined" && navigator.onLine === false;
      failure = describe(error);
    } finally {
      if (ticket === generation) {
        loading = false;
      }
    }
  }

  async function loadOlder(): Promise<void> {
    const oldest = topics[topics.length - 1];
    if (oldest === undefined || loadingMore) {
      return;
    }
    const ticket = generation;
    loadingMore = true;
    actionError = null;
    try {
      const page = await channelSummaries(view.channelId, {
        before: oldest.last_message_id,
        ...(view.after === null ? {} : { after: view.after }),
      });
      if (ticket !== generation) {
        return;
      }
      const known = new Set(topics.map((entry) => entry.id));
      topics = [...topics, ...page.topics.filter((entry) => !known.has(entry.id))];
      loaded = loaded === null ? page : { ...loaded, has_more: page.has_more };
    } catch (error) {
      actionError = describe(error);
    } finally {
      loadingMore = false;
    }
  }

  function forgetTopics(): void {
    generation += 1;
    if (drawer?.contains(document.activeElement)) {
      drawer.focus();
    }
    topics = [];
    loaded = null;
    confirming = null;
    loading = true;
  }

  function scheduleRefresh(): void {
    if (refreshTimer !== null) {
      clearTimeout(refreshTimer);
    }
    refreshTimer = setTimeout(() => {
      refreshTimer = null;
      void load();
    }, REFRESH_DELAY_MS);
  }

  function close(): void {
    topicsPanel.set(null);
  }

  function showAll(): void {
    topicsPanel.set({ channelId: view.channelId, after: null });
  }

  async function jump(topic: ChannelSummary): Promise<void> {
    await jumpToMessage(topic.channel_id, topic.first_message_id);
    if (layeredPanels()) {
      close();
    }
  }

  async function report(topic: ChannelSummary): Promise<void> {
    acting = topic.id;
    actionError = null;
    try {
      const outcome = await reportSummary(topic.channel_id, topic.id);
      if (outcome.withdrawn) {
        topics = topics.filter((entry) => entry.id !== topic.id);
        notice = "Résumé retiré : merci pour votre signalement.";
      } else {
        topics = topics.map((entry) =>
          entry.id === topic.id
            ? { ...entry, reported: true, ...(entry.report_count === undefined ? {} : { report_count: outcome.reports }) }
            : entry,
        );
        notice = "Merci : votre signalement a été transmis.";
      }
    } catch (error) {
      actionError = describe(error);
    } finally {
      acting = null;
    }
  }

  async function withdraw(topic: ChannelSummary): Promise<void> {
    if (confirming !== topic.id) {
      confirming = topic.id;
      return;
    }
    acting = topic.id;
    actionError = null;
    try {
      await withdrawSummary(topic.channel_id, topic.id);
      topics = topics.filter((entry) => entry.id !== topic.id);
      notice = "Résumé retiré pour tous les membres.";
    } catch (error) {
      actionError = describe(error);
    } finally {
      acting = null;
      confirming = null;
    }
  }

  function reconnected(): void {
    if (failure !== null) {
      void load();
    }
  }

  const stop = onDispatch((event, payload) => {
    if (event === "CHANNEL_SUMMARIES_UPDATE" && payload.channel_id === view.channelId) {
      forgetTopics();
      scheduleRefresh();
    }
  });

  onMount(() => {
    window.addEventListener("online", reconnected);
    drawer?.focus();
  });

  onDestroy(() => {
    stop();
    window.removeEventListener("online", reconnected);
    if (refreshTimer !== null) {
      clearTimeout(refreshTimer);
    }
  });

  $effect(() => {
    void view.channelId;
    void view.after;
    topics = [];
    loaded = null;
    notice = "";
    confirming = null;
    void load();
  });
</script>

<aside
  class="drawer ui-glass"
  aria-labelledby={titleId}
  data-testid="topics-panel"
  use:coverConversation
  tabindex="-1"
  bind:this={drawer}
  use:escapeLayer={close}
  transition:fly={{ x: 24, duration: 160 }}
>
  <header>
    <span class="drawer-mark" aria-hidden="true"><Icon name="sparkle" size={16} /></span>
    <h3 id={titleId}>{missed ? "Ce que vous avez manqué" : "Sujets récents"}</h3>
    <button type="button" class="icon-button close" title="Fermer" aria-label="Fermer les sujets récents" data-testid="topics-close" onclick={close}>
      <Icon name="close" size={16} />
    </button>
  </header>
  <p class="notice" role="note">
    <Icon name="info" size={14} />
    <span>
      Résumés produits par l'IA de l'instance à partir des conversations animées de #{channelName}. Ils peuvent être
      inexacts : vérifiez dans les messages.
    </span>
  </p>
  {#if loaded?.ai_pause !== undefined && loaded.state === "active"}
    <p class="ui-alert warning feedback" role="note" data-testid="topics-pause" data-pause={loaded.ai_pause}>
      {PAUSE_NOTES[loaded.ai_pause]}{topics.length > 0 ? " Les sujets déjà écrits restent lisibles." : ""}
    </p>
  {/if}
  <p class="sr-only" role="status" aria-live="polite">{notice}</p>
  {#if notice !== ""}
    <p class="ui-alert success feedback" data-testid="topics-notice">{notice}</p>
  {/if}
  {#if actionError !== null}
    <p class="ui-alert danger feedback" role="alert" data-testid="topics-action-error">{actionError}</p>
  {/if}

  {#if loading && loaded === null}
    <p class="state" role="status" data-testid="topics-loading">Chargement des sujets…</p>
  {:else if failure !== null}
    <div class="state" role="alert" data-testid="topics-error">
      <p>
        {offline
          ? "Hors ligne : les sujets s'afficheront dès le retour de la connexion."
          : `Les sujets n'ont pas pu être chargés : ${failure}.`}
      </p>
      <button type="button" class="button-secondary ui-compact" onclick={() => void load()}>Réessayer</button>
    </div>
  {:else if loaded !== null && loaded.state !== "active"}
    <p class="state" data-testid="topics-state" data-state={loaded.state}>{STATE_NOTES[loaded.state]}</p>
  {:else if loaded !== null && topics.length === 0}
    <div class="state" data-testid="topics-empty">
      {#if missed}
        <p>Aucun sujet résumé depuis votre dernière lecture.</p>
        <button type="button" class="button-secondary ui-compact" onclick={showAll}>Voir tous les sujets</button>
      {:else}
        <p>
          Aucun sujet pour l'instant. Un résumé apparaît après une conversation animée : plus de
          {loaded.burst_messages} messages en {loaded.window_minutes} minutes.
        </p>
      {/if}
    </div>
  {:else}
    <ol class="topics" data-testid="topics-list">
      {#each topics as topic (topic.id)}
        <li data-testid="topic" data-topic-id={topic.id}>
          <article aria-labelledby={`topic-${topic.id}`}>
            <h4 id={`topic-${topic.id}`}>{topic.topic}</h4>
            <p class="meta">
              <span><Icon name="clock" size={12} />{periodLabel(topic.started_at, topic.ended_at, localeTag())}</span>
              <span><Icon name="message" size={12} />{countLabel(topic.message_count, "message", "messages", localeTag())}</span>
              <span><Icon name="users" size={12} />{countLabel(topic.participant_count, "participant", "participants", localeTag())}</span>
            </p>
            <p class="summary">{topic.summary}</p>
            <p class="origin">
              <Icon name="sparkle" size={12} />
              <span>Résumé produit par l'IA de l'instance</span>
              {#if topic.model !== ""}<span class="model">({topic.model})</span>{/if}
            </p>
            {#if topic.report_count !== undefined && topic.report_count > 0}
              <p class="reports" data-testid="topic-report-count">
                <Icon name="flag" size={12} />{countLabel(topic.report_count, "signalement", "signalements")}
              </p>
            {/if}
            <div class="actions">
              <button
                type="button"
                class="button-secondary ui-compact"
                data-testid="topic-jump"
                onclick={() => void jump(topic)}
              >
                <Icon name="arrow-up" size={14} />
                Aller au premier message
              </button>
              <button
                type="button"
                class="button-quiet ui-compact"
                disabled={acting !== null || topic.reported === true}
                data-testid="topic-report"
                onclick={() => void report(topic)}
              >
                <Icon name="flag" size={14} />
                {topic.reported === true ? "Signalé" : "Signaler un résumé inexact"}
              </button>
              {#if loaded?.moderator === true}
                <button
                  type="button"
                  class={confirming === topic.id ? "button-danger ui-compact" : "button-quiet ui-compact withdraw"}
                  disabled={acting !== null}
                  data-testid="topic-withdraw"
                  onclick={() => void withdraw(topic)}
                >
                  <Icon name="trash" size={14} />
                  {confirming === topic.id ? "Confirmer le retrait" : "Retirer"}
                </button>
              {/if}
            </div>
          </article>
        </li>
      {/each}
    </ol>
    {#if loaded?.has_more === true}
      <button type="button" class="button-quiet more" disabled={loadingMore} data-testid="topics-more" onclick={() => void loadOlder()}>
        {loadingMore ? "Chargement…" : "Afficher des sujets plus anciens"}
      </button>
    {/if}
    {#if missed}
      <button type="button" class="button-quiet more" onclick={showAll}>Voir tous les sujets</button>
    {/if}
  {/if}
</aside>

<style>
  .drawer {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    box-sizing: border-box;
    width: clamp(320px, 45%, 380px);
    min-height: 0;
    margin: 8px 12px 12px 0;
    padding: 12px 0;
    overflow-y: auto;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  .drawer:focus-visible {
    outline: 2px solid var(--focus-ring, var(--brand));
    outline-offset: -2px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
  }
  .drawer-mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    border-radius: var(--radius-md);
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  h3 {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
  }
  .close {
    width: 1.75rem;
    height: 1.75rem;
  }
  .notice {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0 12px;
    color: var(--text-muted);
    font-size: 0.75rem;
    line-height: 1.4;
  }
  .notice :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .feedback {
    margin: 0 12px;
  }
  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    padding: 16px 12px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .state p {
    margin: 0;
  }
  .topics {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0 8px;
    list-style: none;
  }
  .topics li {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-primary);
  }
  article {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 10px 12px;
  }
  h4 {
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .meta span,
  .origin,
  .reports {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .summary {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.8125rem;
    line-height: 1.45;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
  .origin {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .model {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .reports {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.6875rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 2px;
  }
  .actions button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .withdraw {
    color: var(--text-danger);
  }
  .more {
    flex: none;
    margin: 0 12px;
  }
  @media (max-width: 767px) {
    .drawer {
      position: absolute;
      inset: 0;
      z-index: 5;
      width: auto;
      margin: 0;
      border-radius: 0;
      background-color: var(--surface-raised);
    }
    .actions button,
    .more,
    .state button {
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .drawer {
      transition: none;
    }
  }
</style>
