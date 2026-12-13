<script lang="ts">
  import type { Snippet } from "svelte";
  import { describeActivityError, joinActivity } from "../../../lib/activities";
  import type { ActivitySession } from "../../../lib/activityState";
  import type { Id } from "../../../lib/api";
  import { app } from "../../../lib/store";
  import Icon from "../../Icon.svelte";
  import LobbySeat from "./LobbySeat.svelte";

  type Props = {
    session: ActivitySession;
    selfId: Id | null;
    nameOf: (userId: Id | null) => string;
    testid: string;
    seatTestid?: string;
    heading?: string;
    bots?: Snippet;
    empty?: string;
  };

  let { session, selfId, nameOf, testid, seatTestid, heading = "Joueurs", bots, empty = "Aucun joueur pour l'instant." }: Props = $props();

  const uid = $props.id();
  const players = $derived(session.participants.filter((entry) => entry.role === "player"));
  const watchers = $derived(session.participants.filter((entry) => entry.role !== "player"));
  const watcherNames = $derived(watchers.map((entry) => nameOf(entry.user_id)).join(", "));
  const online = $derived($app.gatewayStatus === "online");
  const readyCount = $derived(players.filter((entry) => entry.ready === true && entry.connected !== false).length);

  let busy = $state(false);
  let failure = $state<string | null>(null);

  async function toggleReady(next: boolean): Promise<void> {
    busy = true;
    failure = null;
    try {
      await joinActivity(session.session_id, "player", next);
    } catch (error) {
      failure = describeActivityError(error, "Impossible de changer votre statut pour le moment.");
    } finally {
      busy = false;
    }
  }
</script>

<div class="roster">
  <p class="heading" id={`${uid}-players`}>
    {heading}
    <span class="count">{players.length}</span>
    {#if players.length > 0}
      <span class="ready-count" data-testid={`${testid}-ready-count`}>{readyCount} prêt{readyCount > 1 ? "s" : ""} sur {players.length}</span>
    {/if}
  </p>
  <ul class="seats" aria-labelledby={`${uid}-players`} data-testid={testid}>
    {#each players as entry (entry.user_id)}
      <LobbySeat
        name={nameOf(entry.user_id)}
        userId={entry.user_id}
        self={entry.user_id === selfId}
        host={entry.user_id === session.host_id}
        state={entry.connected === false ? "lost" : entry.ready === true ? "ready" : "waiting"}
        testid={seatTestid}
      >
        {#snippet trailing()}
          {#if entry.user_id === selfId}
            <button
              type="button"
              class="ready-toggle"
              class:on={entry.ready === true}
              aria-pressed={entry.ready === true}
              disabled={busy || !online}
              data-testid="lobby-ready-toggle"
              onclick={() => void toggleReady(entry.ready !== true)}
            >
              <Icon name={entry.ready === true ? "check" : "hand"} size={14} />
              {entry.ready === true ? "Prêt" : "Je suis prêt"}
            </button>
          {/if}
        {/snippet}
      </LobbySeat>
    {:else}
      <li class="empty">{empty}</li>
    {/each}
    {#if bots}
      {@render bots()}
    {/if}
  </ul>
  {#if failure !== null}
    <p class="failure" role="alert">{failure}</p>
  {/if}
  <p class="watchers" data-testid={`${testid}-spectators`}>
    {#if watchers.length === 0}
      Aucun spectateur.
    {:else}
      {watchers.length} spectateur{watchers.length > 1 ? "s" : ""} : {watcherNames}
    {/if}
  </p>
</div>

<style>
  .roster {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .heading {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .count {
    padding: 0 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .seats {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .empty {
    padding: 10px;
    border: 1px dashed var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .ready-count {
    margin-left: auto;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-medium);
    font-variant-numeric: tabular-nums;
  }
  .ready-toggle {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 28px;
    padding: 2px 10px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-main);
    color: var(--rcord-text-normal);
    font: inherit;
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color var(--rcord-motion-fast) var(--rcord-ease),
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      transform var(--rcord-motion-fast) var(--rcord-ease);
  }
  .ready-toggle:hover:not(:disabled) {
    border-color: var(--rcord-border-strong);
    color: var(--rcord-text-strong);
  }
  .ready-toggle:active:not(:disabled) {
    transform: scale(0.96);
  }
  .ready-toggle.on {
    border-color: transparent;
    background-color: var(--rcord-bg-success-soft);
    color: var(--rcord-text-success);
  }
  .ready-toggle:disabled {
    cursor: default;
    opacity: var(--rcord-state-disabled-opacity);
  }
  .ready-toggle:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .failure {
    margin: 0;
    color: var(--rcord-text-danger);
    font-size: var(--rcord-font-size-xs);
  }
  @media (max-width: 767px) {
    .ready-toggle {
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ready-toggle {
      transition: none;
    }
    .ready-toggle:active:not(:disabled) {
      transform: none;
    }
  }
  .watchers {
    margin: 0;
    overflow-wrap: break-word;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
</style>
