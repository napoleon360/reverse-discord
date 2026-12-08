<script lang="ts">
  import { BADGE_VIEWBOX, PIP_RADIUS, PIP_Y, pipCentres, rankedArt, roleArt } from "../lib/badgeArt";
  import type { BadgeSize } from "../lib/badgeArt";
  import { BADGE_HINTS, BADGE_LABELS, rankedHint, rankedName } from "../lib/profileView";
  import type { ProfileBadge, RankedBadge } from "../lib/profileView";
  import { showTooltip, tooltip } from "../lib/tooltip";

  type Props = { item: ProfileBadge | RankedBadge; size?: BadgeSize };

  let { item, size = 22 }: Props = $props();

  const uid = $props.id();
  const fill = `${uid}-fill`;
  const clip = `${uid}-clip`;

  const art = $derived(typeof item === "string" ? roleArt(item) : rankedArt(item));
  const name = $derived(typeof item === "string" ? BADGE_LABELS[item] : rankedName(item));
  const hint = $derived(typeof item === "string" ? BADGE_HINTS[item] : rankedHint(item));
  const text = $derived(`${name} : ${hint}`);
  const extent = $derived(`${size / 16}rem`);

  function reveal(event: MouseEvent & { currentTarget: HTMLButtonElement }): void {
    showTooltip(event.currentTarget, text, true);
  }

  function keepFocus(event: MouseEvent): void {
    event.preventDefault();
  }
</script>

<button
  type="button"
  class="rcord-badge tone-{art.tone}"
  aria-label={name}
  data-testid="rcord-badge"
  data-badge={art.key}
  data-size={size}
  use:tooltip={text}
  onmousedown={keepFocus}
  onclick={reveal}
>
  <svg viewBox={`0 0 ${BADGE_VIEWBOX} ${BADGE_VIEWBOX}`} width={extent} height={extent} aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id={fill} x1="0.2" y1="0" x2="0.55" y2="1">
        <stop offset="0" class="hi" />
        <stop offset="1" class="lo" />
      </linearGradient>
      <clipPath id={clip}>
        {#each art.shape.body as outline, index (index)}
          <path d={outline} />
        {/each}
      </clipPath>
    </defs>
    <g class="rim">
      {#each art.shape.body as outline, index (index)}
        <path d={outline} />
      {/each}
    </g>
    <g fill={`url(#${fill})`}>
      {#each art.shape.body as outline, index (index)}
        <path d={outline} />
      {/each}
    </g>
    <g clip-path={`url(#${clip})`}>
      {#each art.shape.shade as outline, index (index)}
        <path class="shade" d={outline} />
      {/each}
      {#each art.shape.shine as outline, index (index)}
        <path class="shine" d={outline} />
      {/each}
    </g>
    {#each art.shape.ink as outline, index (index)}
      <path class="ink" d={outline} />
    {/each}
    {#each art.shape.line as outline, index (index)}
      <path class="line" d={outline} />
    {/each}
    {#each pipCentres(art.pips) as x, index (index)}
      <circle class="ink" cx={x} cy={PIP_Y} r={PIP_RADIUS} />
    {/each}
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
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    cursor: help;
    transition: transform var(--rcord-motion-fast) cubic-bezier(0.2, 0, 0, 1);
  }
  .rcord-badge:hover {
    transform: translateY(-1px);
  }
  .rcord-badge:focus {
    outline: none;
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
    stroke-width: 1.7;
    stroke-linejoin: round;
  }
  .hi {
    stop-color: var(--hi);
  }
  .lo {
    stop-color: var(--lo);
  }
  .shade {
    fill: var(--lo);
    opacity: 0.45;
  }
  .shine {
    fill: var(--rcord-medal-sheen);
  }
  .ink {
    fill: var(--ink);
  }
  .line {
    fill: none;
    stroke: var(--ink);
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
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
