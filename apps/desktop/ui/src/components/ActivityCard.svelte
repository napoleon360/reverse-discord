<script lang="ts">
  import {
    activityHeading,
    activityIcon,
    activitySubtitle,
    activityTitle,
    elapsedLabel,
    formatClock,
    progressOf,
  } from "../lib/activityView";
  import type { UserActivity } from "../lib/richPresence";
  import Icon from "./Icon.svelte";

  type Props = { activity: UserActivity };

  let { activity }: Props = $props();

  let now = $state(Date.now());

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  const progress = $derived(progressOf(activity, now));
  const elapsed = $derived(elapsedLabel(activity, now));
  const subtitle = $derived(activitySubtitle(activity));
  const spotify = $derived(activity.app_icon_hint === "spotify");
</script>

<section
  class="card"
  class:spotify
  aria-label={activityHeading(activity)}
  data-testid={`activity-card-${activity.kind}`}
>
  <h4>{activityHeading(activity)}</h4>
  <div class="body">
    <span class="art" aria-hidden="true">
      <Icon name={activityIcon(activity)} size={26} />
    </span>
    <span class="text">
      <strong class="title" data-testid="activity-title">{activityTitle(activity)}</strong>
      {#if subtitle}
        <span class="line" data-testid="activity-subtitle">{subtitle}</span>
      {/if}
      {#if elapsed}
        <span class="line elapsed" data-testid="activity-elapsed">{elapsed}</span>
      {/if}
    </span>
  </div>
  {#if progress}
    <div class="progress" data-testid="activity-progress">
      <div
        class="track"
        role="progressbar"
        aria-label="Progression"
        aria-valuemin={0}
        aria-valuemax={Math.round(progress.totalMs / 1000)}
        aria-valuenow={Math.round(progress.elapsedMs / 1000)}
      >
        <span class="fill" style:width={`${(progress.ratio * 100).toFixed(2)}%`} data-testid="activity-progress-fill"></span>
      </div>
      <div class="times">
        <span data-testid="activity-position">{formatClock(progress.elapsedMs)}</span>
        <span>{formatClock(progress.totalMs)}</span>
      </div>
    </div>
  {/if}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 10px;
    background: var(--rcord-bg-secondary);
  }
  .card.spotify {
    border-color: color-mix(in srgb, var(--rcord-emerald) 45%, var(--rcord-border-subtle));
  }
  h4 {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .body {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .art {
    display: grid;
    flex: none;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 8px;
    background: var(--rcord-bg-tertiary);
    color: var(--rcord-accent);
  }
  .spotify .art {
    color: var(--rcord-emerald);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title,
  .line {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    color: var(--rcord-text-strong);
    font-size: 0.875rem;
  }
  .line {
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
  }
  .elapsed {
    font-variant-numeric: tabular-nums;
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .track {
    height: 4px;
    overflow: hidden;
    border-radius: 2px;
    background: var(--rcord-bg-tertiary);
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--rcord-text-strong);
    transition: width 1s linear;
  }
  .spotify .fill {
    background: var(--rcord-emerald);
  }
  .times {
    display: flex;
    justify-content: space-between;
    color: var(--rcord-text-faint);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
  }
  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }
</style>
