<script lang="ts">
  import { DETAILED_FROM, glyphTransform, medalOutline, pipCentres, rankedMedal, roleMedal } from "../lib/badgeArt";
  import type { MedalSize } from "../lib/badgeArt";
  import { BADGE_HINTS, BADGE_LABELS, rankedHint, rankedName } from "../lib/profileView";
  import type { ProfileBadge, RankedBadge } from "../lib/profileView";
  import { showTooltip, tooltip } from "../lib/tooltip";

  type Props = { item: ProfileBadge | RankedBadge; size?: MedalSize };

  let { item, size = 22 }: Props = $props();

  const uid = $props.id();
  const fill = `${uid}-medal`;

  const medal = $derived(typeof item === "string" ? roleMedal(item) : rankedMedal(item));
  const name = $derived(typeof item === "string" ? BADGE_LABELS[item] : rankedName(item));
  const hint = $derived(typeof item === "string" ? BADGE_HINTS[item] : rankedHint(item));
  const text = $derived(`${name} : ${hint}`);
  const detailed = $derived(size >= DETAILED_FROM);
  const extent = $derived(`${size / 16}rem`);

  function reveal(event: MouseEvent & { currentTarget: HTMLButtonElement }): void {
    showTooltip(event.currentTarget, text, true);
  }
</script>

<button
  type="button"
  class="rcord-badge tone-{medal.tone}"
  class:detailed
  aria-label={name}
  data-testid="rcord-badge"
  data-badge={medal.key}
  data-size={size}
  use:tooltip={text}
  onclick={reveal}
>
  <svg viewBox="0 0 32 32" width={extent} height={extent} aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id={fill} x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" class="hi" />
        <stop offset="1" class="lo" />
      </linearGradient>
    </defs>
    <path class="rim" d={medalOutline(medal.shape, 14)} />
    <path class="body" d={medalOutline(medal.shape, 13)} fill={`url(#${fill})`} />
    {#if detailed}
      <path class="sheen" d="M5.2 14.2a11 11 0 0 1 21.6 0c-6.5-2.4-15.1-2.4-21.6 0z" />
      <path class="ring" d={medalOutline(medal.shape, 10.9)} />
    {/if}
    <g transform={glyphTransform(detailed, medal.pips)}>
      {#each medal.glyph.fill as outline, index (index)}
        <path class="ink-fill" d={outline} />
      {/each}
      {#each medal.glyph.stroke as outline, index (index)}
        <path class="ink-line" d={outline} />
      {/each}
      {#each medal.glyph.cut as outline, index (index)}
        <path class="cut" d={outline} />
      {/each}
    </g>
    {#if detailed}
      {#each pipCentres(medal.pips) as x, index (index)}
        <circle class="pip" cx={x} cy="25.6" r="1.3" />
      {/each}
    {/if}
  </svg>
</button>

<style>
  .rcord-badge {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    min-width: 24px;
    min-height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: inherit;
    cursor: help;
    transition: transform var(--rcord-motion-fast) cubic-bezier(0.2, 0, 0, 1);
  }
  .rcord-badge:hover {
    transform: translateY(-1px);
  }
  .rcord-badge:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  svg {
    display: block;
    overflow: visible;
    pointer-events: none;
  }
  .rim {
    fill: var(--rcord-medal-rim);
    stroke: var(--rcord-medal-rim);
    stroke-width: 2;
    stroke-linejoin: round;
  }
  .body {
    stroke: var(--lo);
    stroke-width: 1;
    stroke-linejoin: round;
  }
  .hi {
    stop-color: var(--hi);
  }
  .lo {
    stop-color: var(--lo);
  }
  .sheen {
    fill: var(--rcord-medal-sheen);
  }
  .ring {
    fill: none;
    stroke: var(--ink);
    stroke-opacity: 0.38;
    stroke-width: 0.9;
    stroke-linejoin: round;
  }
  .ink-fill {
    fill: var(--ink);
  }
  .ink-line {
    fill: none;
    stroke: var(--ink);
    stroke-width: 2.9;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .cut {
    fill: none;
    stroke: var(--lo);
    stroke-width: 2.3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .detailed .ink-line {
    stroke-width: 2.4;
  }
  .detailed .cut {
    stroke-width: 2;
  }
  .pip {
    fill: var(--ink);
  }
  .tone-bronze {
    --hi: var(--rcord-medal-bronze-hi);
    --lo: var(--rcord-medal-bronze-lo);
    --ink: var(--rcord-medal-ink-light);
  }
  .tone-silver {
    --hi: var(--rcord-medal-silver-hi);
    --lo: var(--rcord-medal-silver-lo);
    --ink: var(--rcord-medal-ink-dark);
  }
  .tone-gold {
    --hi: var(--rcord-medal-gold-hi);
    --lo: var(--rcord-medal-gold-lo);
    --ink: var(--rcord-medal-ink-dark);
  }
  .tone-platinum {
    --hi: var(--rcord-medal-platinum-hi);
    --lo: var(--rcord-medal-platinum-lo);
    --ink: var(--rcord-medal-ink-dark);
  }
  .tone-violet {
    --hi: var(--rcord-medal-violet-hi);
    --lo: var(--rcord-medal-violet-lo);
    --ink: var(--rcord-medal-ink-light);
  }
  .tone-indigo {
    --hi: var(--rcord-medal-indigo-hi);
    --lo: var(--rcord-medal-indigo-lo);
    --ink: var(--rcord-medal-ink-light);
  }
  .tone-emerald {
    --hi: var(--rcord-medal-emerald-hi);
    --lo: var(--rcord-medal-emerald-lo);
    --ink: var(--rcord-medal-ink-light);
  }
  .tone-teal {
    --hi: var(--rcord-medal-teal-hi);
    --lo: var(--rcord-medal-teal-lo);
    --ink: var(--rcord-medal-ink-light);
  }
  .tone-sky {
    --hi: var(--rcord-medal-sky-hi);
    --lo: var(--rcord-medal-sky-lo);
    --ink: var(--rcord-medal-ink-light);
  }
  .tone-slate {
    --hi: var(--rcord-medal-slate-hi);
    --lo: var(--rcord-medal-slate-lo);
    --ink: var(--rcord-medal-ink-light);
  }
  .tone-accent {
    --hi: var(--rcord-accent);
    --lo: color-mix(in srgb, var(--rcord-accent) 62%, var(--rcord-medal-ink-dark));
    --ink: var(--rcord-text-on-accent);
  }
  @media (prefers-reduced-motion: reduce) {
    .rcord-badge {
      transition: none;
    }
    .rcord-badge:hover {
      transform: none;
    }
  }
</style>
