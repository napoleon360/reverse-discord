<script lang="ts">
  import { get } from "svelte/store";
  import type { GameRecord } from "../../lib/games/gameSync";
  import { openActivity, sendGameAction } from "../../lib/activities";
  import { idSegment, request } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { displayName } from "../../lib/format";
  import { pgnFileName, timeControlFamily, timeControlLabel } from "../../lib/games/chessView";
  import { endingText, gameRecords, scoreText, seriesLabel } from "../../lib/games/gameSync";
  import { VIRTUAL_CHIPS, blindsLabel, chips, parsePokerOptions, parseRanking, rankLabel } from "../../lib/games/pokerView";
  import type { Ranked as Seated } from "../../lib/games/pokerView";
  import type { Series } from "../../lib/games/gameSync";
  import { app, findUser } from "../../lib/store";
  import Icon from "../Icon.svelte";

  type Props = { resultId: Id };
  type Round = { winner: number | null; reason: string; aborted: boolean };
  type Ranked = { userId: Id; score: number; rank: number };
  type Party = {
    kind: "sketch" | "trivia";
    solo: boolean;
    ranking: Ranked[];
    count: number;
    title: string | null;
    source: string;
  };
  type Summary = {
    kind: "connect4" | "chess";
    bot: { seat: number; label: string } | null;
    seats: Id[];
    score: [number, number];
    series: Series;
    winner: Id | null;
    reason: string;
    rounds: Round[];
    moves: number;
    base: number;
    increment: number;
    pgn: string | null;
  };
  type PokerSummary = { kind: "poker"; hands: number; solo: boolean; ranking: Seated[]; small: number; stack: number };
  type Card =
    | { status: "poker"; sessionId: Id; live: boolean; poker: PokerSummary }
    | { status: "loading" }
    | { status: "offline" }
    | { status: "missing" }
    | { status: "ready"; sessionId: Id; live: boolean; summary: Summary; createdAt: number }
    | { status: "party"; sessionId: Id; live: boolean; party: Party };

  let { resultId }: Props = $props();

  let card = $state<Card>({ status: "loading" });
  let busy = $state(false);
  let note = $state<string | null>(null);

  const selfId = $derived($app.user?.id ?? null);

  function parseParty(raw: Record<string, unknown>): Party | null {
    if ((raw.kind !== "sketch" && raw.kind !== "trivia") || !Array.isArray(raw.ranking)) {
      return null;
    }
    const ranking = raw.ranking
      .map((entry) => (typeof entry === "object" && entry !== null ? (entry as Record<string, unknown>) : null))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.user_id === "string")
      .map((entry) => ({
        userId: String(entry.user_id),
        score: typeof entry.score === "number" ? entry.score : 0,
        rank: typeof entry.rank === "number" ? entry.rank : 1,
      }));
    const count = raw.kind === "sketch" ? raw.turns : raw.questions;
    return {
      kind: raw.kind,
      solo: raw.solo === true,
      ranking,
      count: typeof count === "number" ? count : 0,
      title: typeof raw.title === "string" ? raw.title : null,
      source: typeof raw.source === "string" ? raw.source : "bank",
    };
  }

  function isDuel(value: Summary | Party | PokerSummary): value is Summary {
    return value.kind === "connect4" || value.kind === "chess";
  }

  function parseBot(value: unknown): { seat: number; label: string } | null {
    const raw = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
    return raw !== null && typeof raw.seat === "number" && typeof raw.label === "string" ? { seat: raw.seat, label: raw.label } : null;
  }

  function parsePoker(raw: Record<string, unknown>): PokerSummary {
    const options = parsePokerOptions(raw.options);
    return {
      kind: "poker",
      hands: typeof raw.hands === "number" ? raw.hands : 0,
      solo: raw.solo === true,
      ranking: parseRanking(raw.ranking),
      small: options.small_blind,
      stack: options.stack,
    };
  }

  function rankedName(entry: Seated): string {
    return entry.bot !== null ? entry.bot.label : entry.userId !== null ? nameOf(entry.userId) : "Joueur";
  }

  function parse(value: unknown): Summary | Party | PokerSummary | null {
    const raw = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
    if (raw === null) {
      return null;
    }
    if (raw.kind === "poker") {
      return parsePoker(raw);
    }
    if (raw.kind === "sketch" || raw.kind === "trivia") {
      return parseParty(raw);
    }
    if ((raw.kind !== "connect4" && raw.kind !== "chess") || !Array.isArray(raw.seats) || raw.seats.length !== 2) {
      return null;
    }
    const seats = raw.seats.map((seat) => String(seat));
    const score = Array.isArray(raw.score) ? raw.score.map((points) => (typeof points === "number" ? points : 0)) : [0, 0];
    const rules = (raw.options as { rules?: Record<string, unknown> } | undefined)?.rules ?? {};
    const rounds = Array.isArray(raw.rounds)
      ? raw.rounds.map((entry): Round => {
          const round = typeof entry === "object" && entry !== null ? (entry as Record<string, unknown>) : {};
          return {
            winner: typeof round.winner === "number" ? round.winner : null,
            reason: typeof round.reason === "string" ? round.reason : "",
            aborted: round.aborted === true,
          };
        })
      : [];
    return {
      kind: raw.kind,
      bot: parseBot(raw.bot),
      seats,
      score: [score[0] ?? 0, score[1] ?? 0],
      series: raw.series === "bo3" || raw.series === "bo5" ? raw.series : "single",
      winner: raw.winner === null || raw.winner === undefined ? null : String(raw.winner),
      reason: typeof raw.reason === "string" ? raw.reason : "",
      rounds,
      moves: typeof raw.moves === "number" ? raw.moves : 0,
      base: typeof rules.base_s === "number" ? rules.base_s : 0,
      increment: typeof rules.increment_s === "number" ? rules.increment_s : 0,
      pgn: typeof raw.pgn === "string" ? raw.pgn : null,
    };
  }

  async function load(target: Id): Promise<void> {
    card = { status: "loading" };
    try {
      const body = await request<{ result?: { session_id?: Id; summary?: unknown; created_at?: number } | null; live?: boolean }>(
        "GET",
        `/activities/results/${idSegment(target)}`,
      );
      const summary = parse(body.result?.summary);
      if (target !== resultId) {
        return;
      }
      const sessionId = body.result?.session_id;
      const live = body.live === true;
      if (summary === null || typeof sessionId !== "string") {
        card = { status: "missing" };
      } else if (summary.kind === "poker") {
        card = { status: "poker", sessionId, live, poker: summary };
      } else if (!isDuel(summary)) {
        card = { status: "party", sessionId, live, party: summary };
      } else {
        card = {
          status: "ready",
          sessionId,
          live,
          summary,
          createdAt: typeof body.result?.created_at === "number" ? body.result.created_at : 0,
        };
      }
    } catch {
      if (target === resultId) {
        card = { status: "offline" };
      }
    }
  }

  function nameOf(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function seatName(summary: Summary, seat: number): string {
    return summary.bot !== null && summary.bot.seat === seat ? summary.bot.label : nameOf(summary.seats[seat] ?? "");
  }

  function headline(summary: Summary): string {
    const series = summary.series !== "single";
    if (summary.winner === null) {
      return series ? "Série nulle" : "Partie nulle";
    }
    const seat = summary.seats.indexOf(summary.winner);
    return `${seat >= 0 ? seatName(summary, seat) : nameOf(summary.winner)} ${series ? "remporte la série" : "gagne"}`;
  }

  function partyLabel(party: Party): string {
    if (party.kind === "sketch") {
      return `Sketch & Guess · ${party.count} dessin${party.count > 1 ? "s" : ""}`;
    }
    const origin = party.source === "import" && party.title !== null ? ` · ${party.title}` : party.source === "review" ? " · révision" : "";
    return `Quiz · ${party.count} question${party.count > 1 ? "s" : ""}${origin}`;
  }

  function partyHeadline(party: Party): string {
    const winners = party.ranking.filter((row) => row.rank === 1);
    if (winners.length === 0) {
      return "Partie terminée";
    }
    if (winners.length > 1) {
      return `Égalité en tête : ${winners.map((row) => nameOf(row.userId)).join(", ")}`;
    }
    return `${nameOf(winners[0]?.userId ?? "")} remporte la partie`;
  }

  async function join(sessionId: Id): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    note = null;
    note = await openActivity(sessionId, "player");
    busy = false;
  }

  function recordOf(sessionId: Id, waitMs: number): Promise<GameRecord | null> {
    return new Promise((resolve) => {
      let done = false;
      let stop: (() => void) | null = null;
      const finish = (record: GameRecord | null): void => {
        if (done) {
          return;
        }
        done = true;
        clearTimeout(timer);
        stop?.();
        resolve(record);
      };
      const timer = setTimeout(() => finish(null), waitMs);
      stop = gameRecords.subscribe((records) => {
        const record = records[sessionId];
        if (record !== undefined) {
          finish(record);
        }
      });
      if (done) {
        stop();
      }
    });
  }

  async function rematch(sessionId: Id): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    note = null;
    const issue = await openActivity(sessionId, "player");
    busy = false;
    if (issue !== null) {
      note = issue;
      return;
    }
    const record = get(gameRecords)[sessionId] ?? (await recordOf(sessionId, 3_000));
    if (record?.view.phase === "match_over" && record.view.you !== null && record.view.rematch[record.view.you] !== true) {
      sendGameAction(sessionId, { type: "rematch" });
    }
  }

  async function watch(sessionId: Id): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    note = null;
    note = await openActivity(sessionId, "spectator");
    busy = false;
  }

  function download(summary: Summary): void {
    if (summary.pgn === null) {
      return;
    }
    const white = summary.seats[0] ?? "";
    const black = summary.seats[1] ?? "";
    const whiteName = /\[White "([^"]*)"\]/.exec(summary.pgn)?.[1] ?? nameOf(white);
    const blackName = /\[Black "([^"]*)"\]/.exec(summary.pgn)?.[1] ?? nameOf(black);
    saveBlob(new Blob([summary.pgn], { type: "application/x-chess-pgn" }), pgnFileName(whiteName, blackName, new Date()));
    note = "PGN téléchargé.";
  }

  async function copyPgn(summary: Summary): Promise<void> {
    if (summary.pgn === null) {
      return;
    }
    try {
      await navigator.clipboard.writeText(summary.pgn);
      note = "PGN copié dans le presse-papiers.";
    } catch {
      note = "Copie refusée par le navigateur.";
    }
  }

  $effect(() => {
    void load(resultId);
  });
</script>

<article class="card" aria-label="Résultat de partie" data-testid="game-result-card" data-status={card.status}>
  {#if card.status === "loading"}
    <p class="detail" role="status">Chargement du résultat…</p>
  {:else if card.status === "offline"}
    <p class="detail" role="status" data-testid="game-result-offline">Résultat indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {:else if card.status === "missing"}
    <p class="detail" role="status" data-testid="game-result-missing">Ce résultat n'existe plus ou ce salon ne vous est pas accessible.</p>
  {:else if card.status === "poker"}
    {@const poker = card.poker}
    {@const top = poker.ranking[0] ?? null}
    <div class="head">
      <span class="glyph" aria-hidden="true"><Icon name="cards" size={20} /></span>
      <div class="titles">
        <p class="label">Poker · {poker.hands} main{poker.hands > 1 ? "s" : ""} · tapis {chips(poker.stack)} · blindes {blindsLabel(poker.small, poker.small * 2)}</p>
        <p class="lead" data-testid="game-result-headline">{top === null ? "Partie terminée" : `${rankedName(top)} remporte la table`}</p>
        <p class="detail">{VIRTUAL_CHIPS}</p>
      </div>
    </div>
    <ol class="podium" aria-label="Classement" data-testid="game-result-podium">
      {#each poker.ranking.slice(0, 5) as row (row.seat)}
        <li class:first={row.rank === 1}>
          <span class="place">{rankLabel(row.rank)}</span>
          {#if row.rank === 1}
            <Icon name="crown" size={12} />
          {/if}
          <span class="name">{rankedName(row)}</span>
          <span class="points">{row.stack > 0 ? `${chips(row.stack)} jetons` : "éliminé"}</span>
        </li>
      {/each}
    </ol>
    {#if poker.ranking.length > 5}
      <p class="detail">et {poker.ranking.length - 5} autre{poker.ranking.length - 5 > 1 ? "s" : ""} place{poker.ranking.length - 5 > 1 ? "s" : ""}</p>
    {/if}
    {#if card.live}
      {@const sessionId = card.sessionId}
      <div class="actions">
        <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="game-result-join" onclick={() => void join(sessionId)}>
          Rejoindre la table
        </button>
      </div>
    {/if}
    {#if note !== null}
      <p class="detail" role="status" data-testid="game-result-note">{note}</p>
    {/if}
  {:else if card.status === "party"}
    {@const party = card.party}
    <div class="head">
      <span class="glyph" aria-hidden="true"><Icon name={party.kind === "sketch" ? "image" : "graduation"} size={20} /></span>
      <div class="titles">
        <p class="label">{partyLabel(party)}</p>
        <p class="lead" data-testid="game-result-headline">{partyHeadline(party)}</p>
      </div>
    </div>
    <ol class="podium" aria-label="Classement" data-testid="game-result-podium">
      {#each party.ranking.slice(0, 5) as row (row.userId)}
        <li class:first={row.rank === 1}>
          <span class="place">{row.rank}</span>
          {#if row.rank === 1}
            <Icon name="crown" size={12} />
          {/if}
          <span class="name">{nameOf(row.userId)}</span>
          <span class="points">{row.score} pts</span>
        </li>
      {/each}
    </ol>
    {#if party.ranking.length > 5}
      <p class="detail">et {party.ranking.length - 5} autre{party.ranking.length - 5 > 1 ? "s" : ""} joueur{party.ranking.length - 5 > 1 ? "s" : ""}</p>
    {/if}
    {#if card.live}
      {@const sessionId = card.sessionId}
      <div class="actions">
        <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="game-result-join" onclick={() => void join(sessionId)}>
          Rejoindre la table
        </button>
      </div>
    {/if}
    {#if note !== null}
      <p class="detail" role="status" data-testid="game-result-note">{note}</p>
    {/if}
  {:else}
    {@const summary = card.summary}
    {@const seated = selfId !== null && summary.seats.includes(selfId)}
    <div class="head">
      <span class="glyph" aria-hidden="true"><Icon name={summary.kind === "chess" ? "crown" : "grid"} size={20} /></span>
      <div class="titles">
        <p class="label">{summary.kind === "chess" ? "Échecs" : "Puissance 4"} · {seriesLabel(summary.series)}</p>
        <p class="lead" data-testid="game-result-headline">{headline(summary)}</p>
        <p class="detail">
          {endingText(summary.reason)}
          {#if summary.kind === "chess"}
            · {timeControlLabel(summary.base, summary.increment)} ({timeControlFamily(summary.base, summary.increment)})
          {/if}
          {#if summary.kind === "chess"}
            {@const moves = Math.ceil(summary.moves / 2)}
            · {moves} coup{moves > 1 ? "s" : ""} dans la dernière manche
          {:else}
            · {summary.moves} jeton{summary.moves > 1 ? "s" : ""} dans la dernière manche
          {/if}
        </p>
      </div>
    </div>
    <div class="scores" data-testid="game-result-scores">
      {#each summary.seats as seat, index (seat)}
        <span class="contender" class:winner={summary.winner === seat}>
          {#if summary.winner === seat}
            <Icon name="crown" size={12} />
          {/if}
          <span class="name">{seatName(summary, index)}</span>
          <span class="points">{scoreText(summary.score[index] ?? 0)}</span>
        </span>
      {/each}
    </div>
    {#if summary.rounds.length > 1}
      <ol class="rounds" aria-label="Manches">
        {#each summary.rounds as round, index (index)}
          <li>
            Manche {index + 1} :
            {round.aborted ? "annulée" : round.winner === null ? "nulle" : seatName(summary, round.winner)}
          </li>
        {/each}
      </ol>
    {/if}
    <div class="actions">
      {#if card.live && seated}
        {@const sessionId = card.sessionId}
        <button type="button" class="button-primary ui-compact" disabled={busy} data-testid="game-result-rematch" onclick={() => void rematch(sessionId)}>
          <Icon name="replay" size={14} /> Revanche
        </button>
      {:else if card.live}
        {@const sessionId = card.sessionId}
        <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="game-result-watch" onclick={() => void watch(sessionId)}>
          Regarder la table
        </button>
      {/if}
      {#if summary.pgn !== null}
        <button type="button" class="button-quiet ui-compact" data-testid="game-result-pgn" onclick={() => download(summary)}>
          <Icon name="download" size={14} /> Exporter le PGN
        </button>
        <button type="button" class="button-quiet ui-compact" data-testid="game-result-copy-pgn" onclick={() => void copyPgn(summary)}>
          <Icon name="copy" size={14} /> Copier
        </button>
      {/if}
    </div>
    {#if note !== null}
      <p class="detail" role="status" data-testid="game-result-note">{note}</p>
    {/if}
  {/if}
</article>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 460px;
    margin-top: 6px;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-raised);
  }
  p {
    margin: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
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
  .titles {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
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
  .scores {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .contender {
    display: inline-flex;
    flex: 1 1 160px;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 6px 8px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-normal);
  }
  .contender.winner {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .points {
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
  }
  .rounds {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    padding: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    list-style: none;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .podium {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .podium li {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 4px 8px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-normal);
  }
  .podium li.first {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .podium .points {
    font-size: var(--rcord-font-size-sm);
  }
  .place {
    min-width: 2ch;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
</style>
