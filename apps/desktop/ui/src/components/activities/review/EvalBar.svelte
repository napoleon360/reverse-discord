<script lang="ts">
  import { barShare, evalText, spokenEval } from "../../../lib/games/chessReviewView";
  import type { Eval } from "../../../lib/games/chessReviewView";

  type Props = { evaluation: Eval | null; flipped: boolean; horizontal?: boolean };

  let { evaluation, flipped, horizontal = false }: Props = $props();

  const share = $derived(barShare(evaluation));
  const text = $derived(evalText(evaluation));
  const whiteAhead = $derived(share >= 50);
</script>

<div
  class="bar"
  class:flipped
  class:horizontal
  role="img"
  aria-label={`Évaluation : ${spokenEval(evaluation)}`}
  data-testid="review-eval-bar"
  data-eval={text}
  data-share={share.toFixed(1)}
>
  <span class="white" style:--share={`${share}%`} aria-hidden="true"></span>
  <span class="score" class:on-white={whiteAhead} class:at-black={!whiteAhead} aria-hidden="true">{text}</span>
</div>

<style>
  .bar {
    position: relative;
    display: flex;
    flex-direction: column-reverse;
    width: 24px;
    height: 100%;
    overflow: hidden;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-eval-black);
    box-shadow: inset 0 0 0 1px var(--rcord-border-subtle);
  }
  .bar.flipped {
    flex-direction: column;
  }
  .white {
    flex: none;
    height: var(--share);
    background-color: var(--rcord-eval-white);
    transition: height 150ms cubic-bezier(0.2, 0, 0, 1);
  }
  .score {
    position: absolute;
    left: 0;
    right: 0;
    font-size: 10px;
    font-weight: 700;
    line-height: 1;
    text-align: center;
    font-variant-numeric: tabular-nums;
    color: var(--rcord-eval-black-ink);
  }
  .score.on-white {
    bottom: 4px;
    color: var(--rcord-eval-white-ink);
  }
  .score.at-black {
    top: 4px;
  }
  .bar.flipped .score.on-white {
    top: 4px;
    bottom: auto;
  }
  .bar.flipped .score.at-black {
    top: auto;
    bottom: 4px;
  }
  .bar.horizontal {
    flex-direction: row;
    width: 100%;
    height: 22px;
  }
  .bar.horizontal.flipped {
    flex-direction: row-reverse;
  }
  .horizontal .white {
    width: var(--share);
    height: auto;
    transition: width 150ms cubic-bezier(0.2, 0, 0, 1);
  }
  .horizontal .score {
    top: 50%;
    bottom: auto;
    left: auto;
    right: auto;
    width: auto;
    padding: 0 6px;
    transform: translateY(-50%);
  }
  .horizontal .score.on-white {
    left: 0;
  }
  .horizontal .score.at-black {
    right: 0;
  }
  .horizontal.flipped .score.on-white {
    top: 50%;
    right: 0;
    left: auto;
  }
  .horizontal.flipped .score.at-black {
    top: 50%;
    right: auto;
    bottom: auto;
    left: 0;
  }
  @media (prefers-reduced-motion: reduce) {
    .white,
    .horizontal .white {
      transition: none;
    }
  }
</style>
