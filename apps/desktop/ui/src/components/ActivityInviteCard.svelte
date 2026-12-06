<script lang="ts">
  import { loadActivityCard, openActivity, resumeActivity } from "../lib/activities";
  import { activitySessions, channelActivities } from "../lib/activityState";
  import type { ActivityRole, ActivitySummary } from "../lib/activityState";
  import type { Id } from "../lib/api";
  import Icon from "./Icon.svelte";

  type Props = { sessionId: Id };

  type View =
    | { status: "loading" }
    | { status: "unavailable" }
    | { status: "ended" }
    | { status: "live"; summary: ActivitySummary };

  const PHASES: Record<string, string> = {
    lobby: "Salon d'attente",
    playing: "Partie en cours",
    finished: "Partie terminée",
  };

  let { sessionId }: Props = $props();

  let view = $state<View>({ status: "loading" });
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let verified: ActivitySummary[] | null = null;

  const mine = $derived($activitySessions[sessionId] !== undefined);
  const summary = $derived.by((): ActivitySummary | null => {
    if (view.status !== "live") {
      return null;
    }
    return $channelActivities[view.summary.channel_id]?.find((entry) => entry.session_id === sessionId) ?? view.summary;
  });
  const full = $derived(summary !== null && summary.players >= summary.max_players);

  async function load(target: Id): Promise<void> {
    view = { status: "loading" };
    failure = null;
    try {
      const card = await loadActivityCard(target);
      if (target === sessionId) {
        view = card.session ? { status: "live", summary: card.session } : { status: "ended" };
      }
    } catch {
      if (target === sessionId) {
        view = { status: "unavailable" };
      }
    }
  }

  async function recheck(): Promise<void> {
    try {
      const card = await loadActivityCard(sessionId);
      view = card.session ? { status: "live", summary: card.session } : { status: "ended" };
    } catch {
      view = { status: "unavailable" };
    }
  }

  $effect(() => {
    void load(sessionId);
  });

  $effect(() => {
    if (view.status !== "live") {
      return;
    }
    const listed = $channelActivities[view.summary.channel_id] ?? null;
    if (listed?.some((entry) => entry.session_id === sessionId) === true) {
      verified = listed;
    } else if (listed !== verified) {
      verified = listed;
      void recheck();
    }
  });

  async function enter(role: ActivityRole): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    failure = await openActivity(sessionId, role);
    busy = false;
    if (failure !== null) {
      const refusal = failure;
      await recheck();
      failure = view.status === "live" ? refusal : null;
    }
  }
</script>

<article class="card" data-testid="activity-invite" data-session={sessionId} data-status={view.status}>
  <span class="glyph" class:off={summary === null} aria-hidden="true"><Icon name="gamepad" size={22} /></span>
  {#if view.status === "loading"}
    <p class="lead" role="status">Chargement de l'invitation…</p>
  {:else if view.status === "unavailable"}
    <div class="text">
      <p class="lead">Invitation à une activité</p>
      <p class="detail">L'invitation n'a pas pu être chargée.</p>
    </div>
    <button type="button" class="button-quiet ui-compact" onclick={() => void load(sessionId)}>Réessayer</button>
  {:else if summary === null}
    <div class="text">
      <p class="lead">Invitation à une activité</p>
      <p class="detail" data-testid="activity-invite-ended">Cette activité est terminée.</p>
    </div>
  {:else}
    <div class="text">
      <p class="label">Invitation à une activité</p>
      <p class="lead" data-testid="activity-invite-name">{summary.name}</p>
      <p class="detail" data-testid="activity-invite-counts">
        {summary.players}/{summary.max_players} joueur{summary.max_players > 1 ? "s" : ""}
        {#if summary.spectators > 0}
          · {summary.spectators} spectateur{summary.spectators > 1 ? "s" : ""}
        {/if}
        · {PHASES[summary.state] ?? "En cours"}
      </p>
      {#if failure !== null}
        <p class="failure" role="alert" data-testid="activity-invite-error">{failure}</p>
      {/if}
    </div>
    <div class="actions">
      {#if mine}
        <button type="button" class="button-primary ui-compact" data-testid="activity-invite-resume" onclick={() => resumeActivity(sessionId)}>
          Reprendre
        </button>
      {:else}
        <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="activity-invite-watch" onclick={() => void enter("spectator")}>
          Regarder
        </button>
        <button
          type="button"
          class="button-primary ui-compact"
          disabled={busy || full}
          title={full ? "Toutes les places de joueur sont prises" : undefined}
          data-testid="activity-invite-join"
          onclick={() => void enter("player")}
        >
          {full ? "Complet" : "Rejoindre l'activité"}
        </button>
      {/if}
    </div>
  {/if}
</article>

<style>
  .card {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 12px;
    max-width: 460px;
    margin-top: 6px;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-raised);
  }
  .glyph {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-accent);
  }
  .glyph.off {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-faint);
  }
  .text {
    display: flex;
    flex: 1 1 180px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .label {
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .lead {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .failure {
    color: var(--rcord-text-danger);
    font-size: var(--rcord-font-size-xs);
  }
  .actions {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
