<script lang="ts">
  import { CLASS_META } from "../../../lib/games/chessReviewView";
  import type { MoveClass } from "../../../lib/games/chessReviewView";

  type Props = { cls: MoveClass; size?: "xs" | "sm" | "md" | "board"; spoken?: boolean };

  let { cls, size = "sm", spoken = true }: Props = $props();

  const meta = $derived(CLASS_META[cls]);
</script>

<span
  class={`badge ${size}`}
  data-class={cls}
  data-testid="review-badge"
  title={meta.label}
  role={spoken ? "img" : undefined}
  aria-label={spoken ? meta.label : undefined}
  aria-hidden={spoken ? undefined : "true"}
>
  {#if meta.glyph === "star"}
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path class="fill" d="M12 3.5l2.6 5.3 5.9.9-4.25 4.1 1 5.85L12 16.9l-5.25 2.75 1-5.85L3.5 9.7l5.9-.9z" /></svg>
  {:else if meta.glyph === "thumb"}
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path class="stroke" d="M8 11v8.5M8 11l3.4-6.2c1.4 0 2.3 1.1 2 2.4l-.6 3h4.9c1.2 0 2 1.1 1.8 2.2l-1.3 5.9c-.2.9-1 1.7-2 1.7H8M4.5 11H8v8.5H4.5z" />
    </svg>
  {:else if meta.glyph === "check"}
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path class="stroke wide" d="M5 12.5l4.5 4.5L19 7.5" /></svg>
  {:else if meta.glyph === "cross"}
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path class="stroke wide" d="M7 7l10 10M17 7L7 17" /></svg>
  {:else if meta.glyph === "book"}
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path class="stroke" d="M4 5.5c2.5-1 5.5-1 8 .8 2.5-1.8 5.5-1.8 8-.8v13c-2.5-1-5.5-1-8 .8-2.5-1.8-5.5-1.8-8-.8zM12 6.3v13.5" />
    </svg>
  {:else}
    <span class="mark" aria-hidden="true">{meta.mark}</span>
  {/if}
</span>

<style>
  .badge {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background-color: var(--rcord-class-best);
    color: var(--rcord-review-ink);
    font-weight: 800;
    line-height: 1;
    box-shadow: 0 0 0 1px var(--rcord-review-ink);
  }
  .badge.xs {
    width: 14px;
    height: 14px;
  }
  .badge.md {
    width: 24px;
    height: 24px;
  }
  .badge.board {
    width: 100%;
    height: 100%;
    box-shadow: 0 1px 3px var(--rcord-piece-shadow), 0 0 0 1.5px var(--rcord-review-ink);
  }
  .mark {
    font-size: 10px;
    letter-spacing: -0.5px;
  }
  .xs .mark {
    font-size: 8px;
  }
  .md .mark {
    font-size: 12px;
  }
  .board .mark {
    font-size: max(9px, 1.9cqw);
  }
  svg {
    width: 68%;
    height: 68%;
  }
  .fill {
    fill: currentColor;
  }
  .stroke {
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .stroke.wide {
    stroke-width: 3.2;
  }
  .badge[data-class="brilliant"] {
    background-color: var(--rcord-class-brilliant);
  }
  .badge[data-class="great"] {
    background-color: var(--rcord-class-great);
  }
  .badge[data-class="excellent"] {
    background-color: var(--rcord-class-excellent);
  }
  .badge[data-class="good"] {
    background-color: var(--rcord-class-good);
  }
  .badge[data-class="book"] {
    background-color: var(--rcord-class-book);
  }
  .badge[data-class="inaccuracy"] {
    background-color: var(--rcord-class-inaccuracy);
    color: var(--rcord-review-ink-dark);
  }
  .badge[data-class="mistake"] {
    background-color: var(--rcord-class-mistake);
  }
  .badge[data-class="miss"] {
    background-color: var(--rcord-class-miss);
  }
  .badge[data-class="blunder"] {
    background-color: var(--rcord-class-blunder);
  }
</style>
