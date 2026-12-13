<script lang="ts">
  import type { PokerBoard, PokerSeat } from "../../lib/games/pokerView";
  import {
    betSpot,
    bestCodes,
    chips,
    lastActBadge,
    madeFor,
    positionBadges,
    potName,
    rankLabel,
    seatOrder,
    seatSpot,
    wonBy,
  } from "../../lib/games/pokerView";
  import PokerCard from "./PokerCard.svelte";

  type Props = {
    board: PokerBoard;
    you: number | null;
    nameOf: (seat: number) => string;
    fourColor: boolean;
    compact: boolean;
    remainingMs: number | null;
    turnMs: number;
    pill: { text: string; key: string; improved: boolean } | null;
  };

  let { board, you, nameOf, fourColor, compact, remainingMs, turnMs, pill }: Props = $props();

  let width = $state(0);
  let height = $state(0);

  const hand = $derived(board.hand);
  const result = $derived(hand?.stage === "payout" ? hand.result : null);
  const order = $derived(seatOrder(board.seats.length, you));
  const portrait = $derived(height > width * 1.05);
  const headsUp = $derived(board.seats.filter((seat) => seat.inHand).length === 2);
  const lead = $derived(result?.pots[0]?.winners.find((winner) => winner.hand !== null) ?? null);
  const highlight = $derived(bestCodes(lead?.hand ?? null));
  const slots = [0, 1, 2, 3, 4];

  function seatAt(index: number): PokerSeat | null {
    return board.seats[index] ?? null;
  }

  function status(seat: PokerSeat): { text: string; tone: string } | null {
    if (seat.out !== null) {
      return { text: `Éliminé · ${rankLabel(seat.out)}`, tone: "muted" };
    }
    if (seat.left) {
      return { text: "Parti", tone: "muted" };
    }
    if (!seat.connected) {
      return { text: "Déconnecté", tone: "warning" };
    }
    if (seat.away) {
      return { text: "Absent", tone: "warning" };
    }
    if (seat.allIn && !seat.folded) {
      return { text: "Tapis", tone: "danger" };
    }
    const last = lastActBadge(seat.last);
    return last === null ? null : { text: last, tone: seat.folded ? "muted" : "plain" };
  }

  function describe(seat: PokerSeat, name: string): string {
    const parts = [name, `${chips(seat.stack)} jetons`];
    if (seat.bet > 0) {
      parts.push(`mise ${chips(seat.bet)}`);
    }
    const state = status(seat);
    if (state !== null) {
      parts.push(state.text);
    }
    return parts.join(", ");
  }
</script>

<div
  class="table"
  class:compact
  class:portrait
  bind:clientWidth={width}
  bind:clientHeight={height}
  data-testid="poker-table"
  data-hand={hand?.number ?? 0}
  data-stage={hand?.stage ?? "idle"}
  data-street={hand?.street ?? ""}
>
  <div class="felt" aria-hidden="true"></div>

  <div class="center">
    <div class="board" role="group" aria-label="Cartes communes" data-testid="poker-board">
      {#each slots as slot (slot)}
        {@const card = hand?.board[slot] ?? null}
        {#if card !== null}
          <PokerCard
            {card}
            size={compact || portrait ? "sm" : "md"}
            {fourColor}
            best={highlight.has(card.code)}
            dim={highlight.size > 0 && !highlight.has(card.code)}
            deal={slot < 3 ? slot : 0}
          />
        {:else}
          <span class="slot" class:sm={compact || portrait} aria-hidden="true"></span>
        {/if}
      {/each}
    </div>
    {#if hand !== null}
      <p class="pot" data-testid="poker-pot">Pot <strong>{chips(hand.pot)}</strong></p>
      {#if hand.pots.length > 1 && result === null}
        <ul class="pots" aria-label="Pots" data-testid="poker-pots">
          {#each hand.pots as pot, index (index)}
            <li>{potName(index, hand.pots.length)} {chips(pot.amount)}</li>
          {/each}
        </ul>
      {/if}
      {#if result !== null}
        <ul class="result" aria-label="Résultat de la main" data-testid="poker-result">
          {#each result.pots as pot, index (index)}
            <li>
              {#if result.pots.length > 1}<span class="which">{potName(index, result.pots.length)}</span>{/if}
              <span class="who">{pot.winners.map((winner) => nameOf(winner.seat)).join(" et ")}</span>
              <span class="gain">+{chips(pot.amount)}</span>
              {#if pot.winners[0]?.hand}<span class="label">{pot.winners[0].hand.label}</span>{/if}
              {#if pot.winners.length > 1}<span class="split">partagé</span>{/if}
            </li>
          {/each}
        </ul>
      {/if}
    {:else}
      <p class="pot idle">Distribution de la prochaine main…</p>
    {/if}
  </div>

  <div class="ring">
    {#each order as index, slot (index)}
      {@const seat = seatAt(index)}
      {#if seat !== null}
        {@const at = seatSpot(slot, order.length)}
        {@const self = seat.seat === you}
        {@const name = self ? "Vous" : nameOf(seat.seat)}
        {@const acting = hand?.stage === "betting" && hand.toAct === seat.seat}
        {@const made = madeFor(result, seat.seat)}
        {@const won = wonBy(result, seat.seat)}
        {@const state = status(seat)}
        {@const own = bestCodes(made)}
        <div
          class="seat"
          class:self
          class:acting
          class:folded={seat.folded}
          class:gone={seat.out !== null || seat.left}
          class:winner={won > 0}
          style:left={`${at.x}%`}
          style:top={`${at.y}%`}
          role="group"
          aria-label={describe(seat, self ? `Vous (${nameOf(seat.seat)})` : name)}
          data-testid="poker-seat"
          data-seat={seat.seat}
          data-self={self}
          data-acting={acting}
          data-folded={seat.folded}
        >
          <div class="hole" data-testid="poker-hole">
            {#if seat.cards !== null && seat.cards.length > 0}
              {#each seat.cards as card, position (card.code)}
                <PokerCard
                  {card}
                  size={self ? (compact || portrait ? "md" : "lg") : compact || portrait ? "xs" : "sm"}
                  {fourColor}
                  best={own.has(card.code)}
                  dim={result !== null && own.size > 0 && !own.has(card.code)}
                  deal={position}
                />
              {/each}
            {:else if seat.inHand && !seat.folded}
              {#each [0, 1] as position (position)}
                <PokerCard card={null} size={compact || portrait ? "xs" : "sm"} deal={position} decorative />
              {/each}
            {/if}
          </div>
          <div class="plate">
            <span class="line">
              <span class="name" title={self ? nameOf(seat.seat) : name}>{name}</span>
              {#each positionBadges(hand, seat.seat, headsUp) as badge (badge.key)}
                <span class={`position ${badge.key}`} title={badge.title} aria-hidden="true">{badge.short}</span>
              {/each}
            </span>
            <span class="line">
              <span class="stack" data-testid="poker-stack">{chips(seat.stack)}</span>
              {#if state !== null}
                <span class={`state ${state.tone}`}>{state.text}</span>
              {/if}
            </span>
            {#if self && pill !== null && made === null}
              {#key pill.key}
                <span class="track" class:improved={pill.improved} data-testid="poker-track-pill">{pill.text}</span>
              {/key}
            {/if}
            {#if made !== null}
              <span class="made" data-testid="poker-made">{made.label}</span>
            {:else if result !== null && result.mucked.includes(seat.seat)}
              <span class="made muted">Main cachée</span>
            {/if}
            {#if acting && remainingMs !== null && turnMs > 0}
              <span class="clock" aria-hidden="true"><span style:width={`${Math.min(100, (remainingMs / turnMs) * 100)}%`}></span></span>
            {/if}
          </div>
          {#if won > 0}
            <span class="won" data-testid="poker-won">+{chips(won)}</span>
          {/if}
        </div>
        {#if seat.bet > 0}
          {@const bet = betSpot(slot, order.length, portrait)}
          <div class="bet" style:left={`${bet.x}%`} style:top={`${bet.y}%`} data-testid="poker-bet" data-seat={seat.seat}>
            <svg class="chip" viewBox="0 0 20 20" aria-hidden="true">
              <circle class="chip-body" cx="10" cy="10" r="9" />
              <circle class="chip-edge" cx="10" cy="10" r="7.5" />
              <circle class="chip-core" cx="10" cy="10" r="4" />
            </svg>
            <span>{chips(seat.bet)}</span>
          </div>
        {/if}
      {/if}
    {/each}
  </div>
</div>

<style>
  .table {
    position: relative;
    flex: 1 1 auto;
    width: 100%;
    min-width: 0;
    min-height: 380px;
  }
  .table.compact {
    min-height: 300px;
  }
  @media (max-width: 767px) {
    .table:not(.compact) {
      min-height: 500px;
    }
  }
  @media (min-width: 768px) and (max-height: 760px) {
    .table:not(.compact) {
      min-height: 300px;
    }
  }
  .felt,
  .ring {
    position: absolute;
    inset: 54px 74px 78px;
  }
  .portrait .felt,
  .portrait .ring {
    inset: 46px 46px 70px;
  }
  .felt {
    border: 10px solid var(--rcord-poker-rail);
    border-radius: 999px;
    background: radial-gradient(ellipse at 50% 45%, var(--rcord-poker-felt-light), var(--rcord-poker-felt) 72%);
    box-shadow:
      inset 0 0 0 2px var(--rcord-poker-rail-line),
      inset 0 8px 28px var(--rcord-poker-shadow),
      0 2px 8px var(--rcord-poker-shadow);
  }
  .center {
    position: absolute;
    top: calc(50% - 12px);
    left: 50%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    max-width: 62%;
    transform: translate(-50%, -50%);
    color: var(--rcord-poker-text);
    text-align: center;
  }
  .board {
    display: flex;
    gap: 6px;
  }
  .compact .board,
  .portrait .board {
    gap: 3px;
  }
  .slot {
    width: 46px;
    height: 64px;
    border: 1px dashed var(--rcord-poker-slot);
    border-radius: 5px;
    box-sizing: border-box;
  }
  .slot.sm {
    width: 32px;
    height: 45px;
  }
  .pot {
    margin: 0;
    padding: 2px 10px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-poker-plaque);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .pot.idle {
    background: none;
    color: var(--rcord-poker-text-muted);
  }
  .pots,
  .result {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 4px 10px;
    margin: 0;
    padding: 0;
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
    list-style: none;
  }
  .pots li {
    color: var(--rcord-poker-text-muted);
  }
  .result {
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }
  .result li {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 2px 6px;
    animation: rise 220ms cubic-bezier(0.2, 0, 0, 1) both;
  }
  .result .which,
  .result .split {
    color: var(--rcord-poker-text-muted);
  }
  .result .who {
    font-weight: var(--rcord-font-weight-semibold);
  }
  .result .gain {
    color: var(--rcord-poker-gold);
    font-weight: var(--rcord-font-weight-bold);
  }
  .seat {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    width: 124px;
    transform: translate(-50%, -62%);
  }
  .compact .seat,
  .portrait .seat {
    width: 84px;
  }
  .seat.self {
    flex-direction: row;
    gap: 6px;
    width: auto;
    transform: translate(-50%, -58%);
  }
  .seat.self .plate {
    width: 124px;
  }
  .portrait .seat.self {
    flex-direction: column;
    gap: 2px;
    width: 104px;
    transform: translate(-50%, -72%);
  }
  .portrait .seat.self .plate {
    width: 100%;
  }
  .hole {
    display: flex;
    justify-content: center;
    gap: 2px;
    min-height: 0;
  }
  .self .hole {
    gap: 4px;
  }
  .plate {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 1px;
    width: 100%;
    min-width: 0;
    padding: 4px 8px;
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
    box-shadow: 0 1px 3px var(--rcord-poker-shadow);
    box-sizing: border-box;
    transition:
      border-color 150ms cubic-bezier(0.2, 0, 0, 1),
      box-shadow 150ms cubic-bezier(0.2, 0, 0, 1);
  }
  .compact .plate,
  .portrait .plate {
    padding: 3px 5px;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    min-width: 0;
  }
  .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stack {
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .state,
  .made {
    overflow: hidden;
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state.plain {
    color: var(--rcord-text-muted);
  }
  .state.muted,
  .made.muted {
    color: var(--rcord-text-muted);
  }
  .state.warning {
    color: var(--rcord-text-warning);
  }
  .state.danger {
    color: var(--rcord-text-danger);
  }
  .made {
    color: var(--rcord-text-accent);
  }
  .track {
    align-self: flex-start;
    max-width: 100%;
    margin-top: 2px;
    padding: 0 6px;
    border: 1px solid var(--rcord-poker-gold);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-poker-plaque);
    color: var(--rcord-poker-text);
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-semibold);
    line-height: 1.5;
    overflow-wrap: break-word;
  }
  .track.improved {
    animation: track-glow 900ms var(--rcord-ease);
  }
  @keyframes track-glow {
    0% {
      box-shadow: 0 0 0 0 var(--rcord-poker-gold);
      transform: scale(0.96);
    }
    40% {
      box-shadow: 0 0 0 4px transparent;
      transform: scale(1.04);
    }
    100% {
      box-shadow: 0 0 0 0 transparent;
      transform: none;
    }
  }
  .position {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    min-width: 18px;
    height: 16px;
    padding: 0 3px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-bold);
    box-sizing: border-box;
  }
  .position.button {
    background-color: var(--rcord-poker-dealer);
    color: var(--rcord-poker-dealer-ink);
  }
  .acting .plate {
    border-color: var(--rcord-accent);
    box-shadow: 0 0 0 2px var(--rcord-accent);
  }
  .winner .plate {
    border-color: var(--rcord-poker-gold);
    box-shadow: 0 0 0 2px var(--rcord-poker-gold);
  }
  .folded .plate,
  .gone .plate {
    border-style: dashed;
    background-color: var(--rcord-surface-main);
    box-shadow: none;
  }
  .folded .name,
  .gone .name,
  .gone .stack {
    color: var(--rcord-text-muted);
  }
  .gone .hole {
    opacity: 0.5;
  }
  .clock {
    display: block;
    height: 3px;
    margin-top: 2px;
    overflow: hidden;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
  }
  .clock span {
    display: block;
    height: 100%;
    background-color: var(--rcord-accent);
    transition: width 250ms linear;
  }
  .won {
    position: absolute;
    top: -6px;
    right: -4px;
    padding: 1px 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-poker-gold);
    color: var(--rcord-poker-gold-ink);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
    animation: rise 260ms cubic-bezier(0.2, 0, 0, 1) both;
  }
  .bet {
    position: absolute;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 8px 1px 2px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-poker-plaque);
    color: var(--rcord-poker-text);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
    transform: translate(-50%, -50%);
    animation: chip-in 200ms cubic-bezier(0.2, 0, 0, 1) both;
  }
  .chip {
    width: 16px;
    height: 16px;
  }
  .chip-body {
    fill: var(--rcord-poker-chip);
  }
  .chip-edge {
    fill: none;
    stroke: var(--rcord-poker-chip-edge);
    stroke-width: 2.5;
    stroke-dasharray: 4 3.85;
  }
  .chip-core {
    fill: var(--rcord-poker-chip-edge);
  }
  @keyframes chip-in {
    from {
      opacity: 0;
      transform: translate(-50%, -20%) scale(0.7);
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .result li,
    .won,
    .bet,
    .track.improved {
      animation: none;
    }
    .plate,
    .clock span {
      transition: none;
    }
  }
</style>
