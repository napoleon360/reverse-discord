<script lang="ts">
  import type { PlayingCard, Suit } from "../../lib/games/pokerView";
  import { cardName, rankIndex } from "../../lib/games/pokerView";

  type Props = {
    card: PlayingCard | null;
    size?: "xs" | "sm" | "md" | "lg";
    fourColor?: boolean;
    best?: boolean;
    dim?: boolean;
    deal?: number;
    decorative?: boolean;
  };

  let { card, size = "md", fourColor = false, best = false, dim = false, deal = 0, decorative = false }: Props = $props();

  const PATHS: Record<Suit, string> = {
    h: "M50 90C22 68 5 51 5 31 5 16 16 6 29 6c9 0 17 5 21 13 4-8 12-13 21-13 13 0 24 10 24 25 0 20-17 37-45 59z",
    d: "M50 4 86 50 50 96 14 50z",
    s: "M50 4C22 30 5 44 5 62c0 13 10 22 22 22 9 0 16-4 20-11-1 9-5 16-12 21h30c-7-5-11-12-12-21 4 7 11 11 20 11 12 0 22-9 22-22 0-18-17-32-45-58z",
    c: "M50 6a19 19 0 1 1 0 38 19 19 0 1 1 0-38zM27 38a19 19 0 1 1 0 38 19 19 0 1 1 0-38zM73 38a19 19 0 1 1 0 38 19 19 0 1 1 0-38zM46 52h8c0 18 4 30 13 42H33c9-12 13-24 13-42z",
  };

  const tone = $derived.by((): string => {
    if (card === null) {
      return "back";
    }
    if (card.suit === "h") {
      return "red";
    }
    if (card.suit === "d") {
      return fourColor ? "blue" : "red";
    }
    if (card.suit === "c") {
      return fourColor ? "green" : "black";
    }
    return "black";
  });
  const index = $derived(card === null ? "" : rankIndex(card.rank));
</script>

<svg
  class={`card ${size} ${tone}`}
  class:best
  class:dim
  viewBox="0 0 60 84"
  role={decorative ? undefined : "img"}
  aria-hidden={decorative ? "true" : undefined}
  aria-label={decorative ? undefined : card === null ? "Carte cachée" : cardName(card)}
  data-card={card?.code ?? "back"}
  data-best={best}
  style:--deal={`${deal * 70}ms`}
>
  {#if card === null}
    <rect class="back-face" x="1" y="1" width="58" height="82" rx="5" />
    <rect class="back-inner" x="5" y="5" width="50" height="74" rx="3" />
    <path class="back-mark" d="M30 24 42 42 30 60 18 42z" />
    <path class="back-mark thin" d="M30 14 50 42 30 70 10 42z" />
  {:else}
    <rect class="face" x="1" y="1" width="58" height="82" rx="5" />
    <text class="index" class:wide={index.length > 1} x="5" y="16">{index}</text>
    <g transform="translate(5 20) scale(0.11)"><path class="ink" d={PATHS[card.suit]} /></g>
    <g transform="translate(17 31) scale(0.26)"><path class="ink" d={PATHS[card.suit]} /></g>
    <g transform="rotate(180 30 42)">
      <text class="index" class:wide={index.length > 1} x="5" y="16">{index}</text>
      <g transform="translate(5 20) scale(0.11)"><path class="ink" d={PATHS[card.suit]} /></g>
    </g>
  {/if}
</svg>

<style>
  .card {
    display: block;
    flex: none;
    overflow: visible;
    border-radius: 5px;
    box-shadow: 0 1px 2px var(--rcord-poker-shadow);
    animation: deal 200ms cubic-bezier(0.2, 0, 0, 1) var(--deal, 0ms) both;
    transition:
      opacity 150ms cubic-bezier(0.2, 0, 0, 1),
      transform 150ms cubic-bezier(0.2, 0, 0, 1);
  }
  .xs {
    width: 22px;
    height: 31px;
  }
  .sm {
    width: 32px;
    height: 45px;
  }
  .md {
    width: 46px;
    height: 64px;
  }
  .lg {
    width: 60px;
    height: 84px;
  }
  .face {
    fill: var(--rcord-poker-card);
    stroke: var(--rcord-poker-card-edge);
    stroke-width: 1;
  }
  .index {
    fill: currentColor;
    font-family: var(--rcord-font-sans, system-ui, sans-serif);
    font-size: 14px;
    font-weight: 700;
  }
  .index.wide {
    font-size: 12px;
    letter-spacing: -1px;
  }
  .ink {
    fill: currentColor;
  }
  .black {
    color: var(--rcord-poker-ink-black);
  }
  .red {
    color: var(--rcord-poker-ink-red);
  }
  .blue {
    color: var(--rcord-poker-ink-blue);
  }
  .green {
    color: var(--rcord-poker-ink-green);
  }
  .back-face {
    fill: var(--rcord-poker-back);
    stroke: var(--rcord-poker-back-edge);
    stroke-width: 1;
  }
  .back-inner {
    fill: none;
    stroke: var(--rcord-poker-back-line);
    stroke-width: 1.5;
  }
  .back-mark {
    fill: var(--rcord-poker-back-line);
  }
  .back-mark.thin {
    fill: none;
    stroke: var(--rcord-poker-back-line);
    stroke-width: 1.5;
  }
  .best {
    outline: 2px solid var(--rcord-poker-gold);
    outline-offset: 1px;
    transform: translateY(-3px);
  }
  .dim {
    opacity: 0.45;
  }
  @keyframes deal {
    from {
      opacity: 0;
      transform: translateY(-10px) scale(0.92);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .card {
      animation: none;
      transition: none;
    }
    .best {
      transform: none;
    }
  }
</style>
