<script lang="ts">
  import { motion } from "../../../lib/avatarMotion";
  import { accentColor, avatarPicture, displayName, initials } from "../../../lib/format";
  import {
    CLASS_META,
    CLASS_ORDER,
    CONFIDENCE_LABELS,
    PHASE_LABELS,
    acplText,
    classButtonLabel,
    percentText,
    phaseBand,
  } from "../../../lib/games/chessReviewView";
  import type { MoveClass, Report, ReviewPhase, ReviewPlayer, ReviewSide } from "../../../lib/games/chessReviewView";
  import type { ResultFacts } from "../../../lib/games/chessReviewApi";
  import { app, findUser } from "../../../lib/store";
  import Icon from "../../Icon.svelte";
  import ClassBadge from "./ClassBadge.svelte";

  type Props = {
    report: Report;
    facts: ResultFacts | null;
    onclass: (cls: MoveClass, side: ReviewSide) => void;
  };

  let { report, facts, onclass }: Props = $props();

  const PHASES: readonly ReviewPhase[] = ["opening", "middlegame", "endgame"];
  const BAND_LABELS = { excellent: "excellente", good: "bonne", fair: "moyenne", poor: "faible" } as const;
  const RING = 2 * Math.PI * 26;

  const players = $derived([report.white, report.black]);

  function seatOf(side: ReviewSide): number | null {
    if (facts === null) {
      return null;
    }
    return side === "white" ? facts.whiteSeat : 1 - facts.whiteSeat;
  }

  function userOf(side: ReviewSide): { id: string; url: string | null; name: string; bot: boolean } | null {
    const seat = seatOf(side);
    if (seat === null || facts === null) {
      return null;
    }
    if (facts.botSeat === seat) {
      return { id: `bot-${seat}`, url: null, name: "", bot: true };
    }
    const id = facts.seats[seat];
    if (id === undefined) {
      return null;
    }
    const user = findUser($app, id);
    return { id, url: user?.avatar_url ?? null, name: displayName(user, id), bot: false };
  }

  function phaseOf(player: ReviewPlayer, phase: ReviewPhase): { moves: number; accuracy: number | null } | null {
    const found = player.phases.find((entry) => entry.phase === phase);
    return found === undefined || found.moves === 0 ? null : found;
  }

  function sideWord(side: ReviewSide): string {
    return side === "white" ? "Blancs" : "Noirs";
  }
</script>

<section class="summary" aria-label="Synthèse du bilan" data-testid="review-summary">
  <div class="duel">
    {#each players as player (player.side)}
      {@const person = userOf(player.side)}
      {@const accuracy = player.accuracy}
      <div class="player" data-side={player.side} data-testid={`review-player-${player.side}`}>
        <span class="avatar" style:background={person !== null && !person.bot && avatarPicture(person.url, { motion: $motion }) === null ? accentColor(person.id) : undefined} aria-hidden="true">
          {#if person?.bot}
            <Icon name="bot" size={20} />
          {:else if person !== null && avatarPicture(person.url, { motion: $motion }) !== null}
            <img src={avatarPicture(person.url, { motion: $motion })} alt="" referrerpolicy="no-referrer" />
          {:else}
            {initials(player.name)}
          {/if}
        </span>
        <p class="name">{player.name}</p>
        <p class="side-label"><span class={`piece-dot ${player.side}`} aria-hidden="true"></span>{sideWord(player.side)}</p>
        <div class="gauge" role="img" aria-label={`Précision des ${sideWord(player.side)} : ${percentText(accuracy)}`} data-testid={`review-accuracy-${player.side}`} data-value={accuracy ?? ""}>
          <svg viewBox="0 0 60 60" aria-hidden="true" focusable="false">
            <circle class="track" cx="30" cy="30" r="26" />
            {#if accuracy !== null}
              <circle class="value" cx="30" cy="30" r="26" stroke-dasharray={`${(RING * accuracy) / 100} ${RING}`} />
            {/if}
          </svg>
          <span class="gauge-text" aria-hidden="true">{accuracy === null ? "–" : Math.round(accuracy)}</span>
        </div>
        <p class="caption">Précision</p>
        <dl class="facts">
          <div>
            <dt>Performance estimée</dt>
            <dd data-testid={`review-performance-${player.side}`}>
              {#if player.performance !== null}
                {player.performance.elo}
                <span class="muted">({CONFIDENCE_LABELS[player.performance.confidence]})</span>
              {:else}
                –
              {/if}
            </dd>
          </div>
          <div>
            <dt><abbr title="Perte moyenne en centièmes de pion par coup">Perte moyenne</abbr></dt>
            <dd data-testid={`review-acpl-${player.side}`}>{acplText(player.acpl)}</dd>
          </div>
        </dl>
      </div>
    {/each}
  </div>

  {#if report.opening !== null}
    <p class="opening" data-testid="review-opening">
      <ClassBadge cls="book" />
      <span>{report.opening.name} <span class="muted">({report.opening.eco})</span></span>
    </p>
  {/if}

  <table class="phases" data-testid="review-phases">
    <caption class="sr-only">Précision par phase de jeu</caption>
    <thead>
      <tr>
        <th scope="col">Phase</th>
        <th scope="col">Blancs</th>
        <th scope="col">Noirs</th>
      </tr>
    </thead>
    <tbody>
      {#each PHASES as phase (phase)}
        <tr>
          <th scope="row">{PHASE_LABELS[phase]}</th>
          {#each players as player (player.side)}
            {@const score = phaseOf(player, phase)}
            {@const band = phaseBand(score?.accuracy ?? null)}
            <td data-band={band ?? ""}>
              {#if score === null}
                <span class="muted">–</span>
              {:else}
                <span class={`band ${band ?? "none"}`} aria-hidden="true"></span>
                {percentText(score.accuracy)}
                {#if band !== null}
                  <span class="sr-only">, précision {BAND_LABELS[band]}</span>
                {/if}
              {/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>

  <table class="classes" data-testid="review-classes">
    <caption class="sr-only">Classement des coups : choisissez un nombre pour parcourir ces coups</caption>
    <thead>
      <tr>
        <th scope="col">Coup</th>
        <th scope="col">Blancs</th>
        <th scope="col">Noirs</th>
      </tr>
    </thead>
    <tbody>
      {#each CLASS_ORDER as cls (cls)}
        <tr data-class={cls}>
          <th scope="row">
            <span class="class-name"><ClassBadge {cls} spoken={false} /> {CLASS_META[cls].label}</span>
          </th>
          {#each players as player (player.side)}
            {@const count = player.classes[cls]}
            <td>
              <button
                type="button"
                class="count"
                disabled={count === 0}
                aria-label={classButtonLabel(cls, count, sideWord(player.side))}
                data-testid={`review-class-${player.side}-${cls}`}
                onclick={() => onclass(cls, player.side)}
              >
                {count}
              </button>
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</section>

<style>
  .summary {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .duel {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .player {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 12px 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    text-align: center;
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-review-ink);
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  p {
    margin: 0;
  }
  .name {
    max-width: 100%;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .side-label,
  .caption {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .piece-dot {
    width: 10px;
    height: 10px;
    border: 1px solid var(--rcord-text-muted);
    border-radius: 50%;
  }
  .piece-dot.white {
    background-color: var(--rcord-eval-white);
  }
  .piece-dot.black {
    background-color: var(--rcord-eval-black);
  }
  .gauge {
    position: relative;
    width: 64px;
    height: 64px;
    margin-top: 4px;
  }
  .gauge svg {
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
  }
  .track {
    fill: none;
    stroke: var(--rcord-border-subtle);
    stroke-width: 6;
  }
  .value {
    fill: none;
    stroke: var(--rcord-text-success);
    stroke-width: 6;
    stroke-linecap: round;
  }
  .gauge-text {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    margin: 6px 0 0;
  }
  .facts div {
    display: flex;
    flex-direction: column;
  }
  dt {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  dt abbr {
    text-decoration: none;
  }
  dd {
    margin: 0;
    color: var(--rcord-text-strong);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .muted {
    color: var(--rcord-text-muted);
    font-weight: 400;
  }
  .opening {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-strong);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--rcord-font-size-sm);
  }
  th,
  td {
    padding: 4px 6px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    text-align: left;
    font-variant-numeric: tabular-nums;
  }
  thead th {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: 600;
  }
  tbody th {
    color: var(--rcord-text-normal);
    font-weight: 500;
  }
  td {
    color: var(--rcord-text-strong);
  }
  .band {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 6px;
    border-radius: 50%;
  }
  .band.excellent {
    background-color: var(--rcord-class-best);
  }
  .band.good {
    background-color: var(--rcord-class-good);
  }
  .band.fair {
    background-color: var(--rcord-class-inaccuracy);
  }
  .band.poor {
    background-color: var(--rcord-class-blunder);
  }
  .class-name {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .count {
    min-width: 40px;
    min-height: 28px;
    padding: 2px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-strong);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .count:hover:not(:disabled) {
    background-color: var(--rcord-bg-hover);
  }
  .count:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  .count:disabled {
    color: var(--rcord-text-muted);
    cursor: default;
    opacity: 0.75;
  }
  @media (max-width: 767px) {
    .count {
      min-height: 44px;
    }
  }
</style>
