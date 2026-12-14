<script lang="ts">
  import { chessReview } from "../../../lib/activityState";
  import { ApiError, UnreachableError } from "../../../lib/api";
  import type { Id } from "../../../lib/api";
  import { percentText } from "../../../lib/games/chessReviewView";
  import { reviewCard } from "../../../lib/games/chessReviewApi";
  import type { ReviewCard } from "../../../lib/games/chessReviewApi";
  import GameIcon from "../../GameIcon.svelte";
  import Icon from "../../Icon.svelte";

  type Props = { resultId: Id };
  type State = { kind: "loading" } | { kind: "ready"; card: ReviewCard } | { kind: "denied" } | { kind: "offline" };

  let { resultId }: Props = $props();

  let state = $state<State>({ kind: "loading" });

  async function load(id: Id): Promise<void> {
    state = { kind: "loading" };
    try {
      const card = await reviewCard(id);
      if (id === resultId) {
        state = { kind: "ready", card };
      }
    } catch (failure) {
      if (id !== resultId) {
        return;
      }
      state = failure instanceof UnreachableError || (failure instanceof ApiError && failure.status >= 500) ? { kind: "offline" } : { kind: "denied" };
    }
  }

  $effect(() => {
    void load(resultId);
  });

  function statusText(card: ReviewCard): string {
    if (card.status === "ready") {
      return "Bilan prêt";
    }
    if (card.status === "queued" || card.status === "running") {
      return "Analyse en cours";
    }
    if (card.status === "engine_unavailable") {
      return "Bilan sans moteur d'analyse";
    }
    return "Bilan à préparer à l'ouverture";
  }
</script>

<article class="card" aria-label="Bilan de partie d'échecs" data-testid="review-share-card" data-status={state.kind}>
  <div class="head">
    <span class="glyph" aria-hidden="true"><GameIcon name="chess" size={20} /></span>
    <div class="titles">
      <p class="label">Échecs · Bilan de partie</p>
      {#if state.kind === "ready"}
        {@const card = state.card}
        <p class="lead" data-testid="review-share-players">{card.white.name} contre {card.black.name}</p>
        <p class="detail">
          {statusText(card)}
          {#if card.opening !== null}
            · {card.opening.name} ({card.opening.eco})
          {/if}
          · {Math.ceil(card.totalPlies / 2)} coup{Math.ceil(card.totalPlies / 2) > 1 ? "s" : ""}
        </p>
      {:else if state.kind === "loading"}
        <p class="detail" role="status">Chargement du bilan…</p>
      {:else if state.kind === "offline"}
        <p class="detail" role="status" data-testid="review-share-offline">Bilan indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {:else}
        <p class="detail" role="status" data-testid="review-share-denied">Ce bilan n'existe plus ou cette partie ne vous est pas accessible.</p>
      {/if}
    </div>
  </div>
  {#if state.kind === "ready"}
    {@const card = state.card}
    <div class="scores" data-testid="review-share-scores">
      <span class="side"><span class="dot white" aria-hidden="true"></span>{card.white.name}<strong>{percentText(card.white.accuracy)}</strong></span>
      <span class="side"><span class="dot black" aria-hidden="true"></span>{card.black.name}<strong>{percentText(card.black.accuracy)}</strong></span>
    </div>
    <div class="actions">
      <button type="button" class="button-primary ui-compact" data-testid="review-share-open" onclick={() => chessReview.set({ kind: "review", resultId, ply: null })}>
        <Icon name="graduation" size={14} /> Ouvrir le bilan
      </button>
    </div>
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
    gap: 10px;
    align-items: flex-start;
  }
  .glyph {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-accent);
  }
  .titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: 600;
  }
  .lead {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .scores {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 16px;
  }
  .side {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
  }
  .side strong {
    color: var(--rcord-text-strong);
  }
  .dot {
    width: 10px;
    height: 10px;
    border: 1px solid var(--rcord-text-muted);
    border-radius: 50%;
  }
  .dot.white {
    background-color: var(--rcord-text-strong);
  }
  .dot.black {
    background-color: var(--rcord-surface-main);
  }
  .actions {
    display: flex;
    gap: 6px;
  }
</style>
