<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { fetchBoard } from "../../lib/activityStats";
  import { STATS_UPDATE_EVENT, gameName, scoredGame, winRate } from "../../lib/activityStatsView";
  import type { StatsBoard, StatsEntry } from "../../lib/activityStatsView";
  import type { Id } from "../../lib/api";
  import { displayName } from "../../lib/format";
  import { onDispatch } from "../../lib/panels";
  import { app, findUser } from "../../lib/store";
  import GameIcon from "../GameIcon.svelte";
  import Icon from "../Icon.svelte";

  type Props = { guildId: Id; gameId: string; ondisabled?: () => void };
  type Load = { status: "loading" } | { status: "failed" } | { status: "ready"; board: StatsBoard };

  let { guildId, gameId, ondisabled }: Props = $props();

  let load = $state<Load>({ status: "loading" });
  let requested = 0;

  const selfId = $derived($app.user?.id ?? null);
  const scored = $derived(scoredGame(gameId));
  const youOutside = $derived.by(() => {
    if (load.status !== "ready" || load.board.you === null) {
      return false;
    }
    const you = load.board.you.userId;
    return !load.board.entries.some((entry) => entry.userId === you);
  });

  function nameOf(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  async function refresh(): Promise<void> {
    const ticket = ++requested;
    if (load.status !== "ready") {
      load = { status: "loading" };
    }
    try {
      const board = await fetchBoard(guildId, gameId);
      if (ticket !== requested) {
        return;
      }
      load = { status: "ready", board };
      if (!board.enabled) {
        ondisabled?.();
      }
    } catch {
      if (ticket === requested) {
        load = { status: "failed" };
      }
    }
  }

  function rowLabel(entry: StatsEntry): string {
    const best = scored && entry.bestScore !== null ? `, meilleur score ${entry.bestScore}` : "";
    return `${entry.rank}e : ${nameOf(entry.userId)}, ${entry.wins} victoire${entry.wins > 1 ? "s" : ""} sur ${entry.gamesPlayed} partie${entry.gamesPlayed > 1 ? "s" : ""}${best}`;
  }

  $effect(() => {
    void [guildId, gameId];
    untrack(() => void refresh());
  });

  onMount(() =>
    onDispatch((event, payload) => {
      if (event !== STATS_UPDATE_EVENT || payload.guild_id !== guildId) {
        return;
      }
      if (payload.game_id === null || payload.game_id === undefined || payload.game_id === gameId) {
        void refresh();
      }
    }),
  );
</script>

<section class="board" aria-labelledby="leaderboard-title" data-testid="activity-leaderboard" data-status={load.status}>
  <h3 id="leaderboard-title"><GameIcon name="trophy" size={16} /> Classement du serveur · {gameName(gameId)}</h3>
  {#if load.status === "loading"}
    <p class="ui-hint" role="status">Chargement du classement…</p>
  {:else if load.status === "failed"}
    <div class="ui-alert danger" role="alert" data-testid="activity-leaderboard-failed">
      <span>Classement indisponible pour le moment.</span>
      <button type="button" class="button-quiet ui-compact" onclick={() => void refresh()}>Réessayer</button>
    </div>
  {:else if !load.board.enabled}
    <p class="ui-hint" role="status" data-testid="activity-leaderboard-disabled">Les classements sont désactivés sur ce serveur.</p>
  {:else if load.board.entries.length === 0}
    <p class="ui-hint" role="status" data-testid="activity-leaderboard-empty">
      Aucune partie classée pour l'instant : terminez une partie à deux joueurs ou plus pour ouvrir le classement.
    </p>
  {:else}
    <table class="table" data-testid="activity-leaderboard-table">
      <thead>
        <tr>
          <th scope="col"><span class="sr-only">Rang</span>#</th>
          <th scope="col">Joueur</th>
          <th scope="col">Victoires</th>
          <th scope="col">Parties</th>
          {#if scored}
            <th scope="col">Record</th>
          {:else}
            <th scope="col">Réussite</th>
          {/if}
        </tr>
      </thead>
      <tbody>
        {#each load.board.entries as entry (entry.userId)}
          <tr class:self={entry.userId === selfId} aria-label={rowLabel(entry)} data-testid="activity-leaderboard-row">
            <td class="rank">
              {#if entry.rank === 1}
                <GameIcon name="trophy" size={14} />
              {:else}
                {entry.rank}
              {/if}
            </td>
            <td class="who">{nameOf(entry.userId)}{entry.userId === selfId ? " (vous)" : ""}</td>
            <td class="num">{entry.wins}</td>
            <td class="num">{entry.gamesPlayed}</td>
            <td class="num">{scored ? (entry.bestScore ?? "—") : winRate(entry)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if youOutside && load.board.you !== null}
      <p class="you" data-testid="activity-leaderboard-you">
        Votre rang : <strong>{load.board.you.rank}</strong> · {load.board.you.wins} victoire{load.board.you.wins > 1 ? "s" : ""} sur {load.board.you.gamesPlayed} partie{load.board.you.gamesPlayed > 1 ? "s" : ""}
      </p>
    {:else if load.board.you === null}
      <p class="ui-hint" data-testid="activity-leaderboard-you">Vous n'avez pas encore de partie classée sur ce jeu.</p>
    {/if}
  {/if}
</section>

<style>
  .board {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;
    max-width: 720px;
    margin: 0 auto;
    padding: 16px;
    box-sizing: border-box;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
  }
  .table {
    width: 100%;
    border-collapse: collapse;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  th,
  td {
    padding: 6px 8px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    text-align: left;
  }
  th {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    text-transform: uppercase;
  }
  .rank,
  .num {
    font-variant-numeric: tabular-nums;
  }
  .rank {
    width: 32px;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-bold);
  }
  .who {
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  tr.self td {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .you {
    margin: 0;
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
  }
  .ui-alert {
    display: flex;
    align-items: center;
    gap: 8px;
  }
</style>
