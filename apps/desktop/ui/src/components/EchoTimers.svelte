<script lang="ts">
  import { timerClock } from "../lib/companion";
  import { echoTimers } from "../lib/echoFeed";
  import { cancelTimer, extendEchoTimer, pauseEchoTimer, resumeEchoTimer } from "../lib/echoRun";
  import { remainingMs } from "../lib/echoTimerModel";
  import Icon from "./Icon.svelte";

  let now = $state(Date.now());
  const running = $derived($echoTimers.some((timer) => timer.pausedLeft === null));

  $effect(() => {
    if (!running) {
      return;
    }
    const timer = setInterval(() => {
      now = Date.now();
    }, 1000);
    return () => clearInterval(timer);
  });
</script>

{#if $echoTimers.length > 0}
  <ul class="timers" aria-label="Minuteurs d'Echo" data-testid="echo-timers">
    {#each $echoTimers as timer (timer.id)}
      <li data-testid="echo-timer" data-kind={timer.kind} class:paused={timer.pausedLeft !== null}>
        <Icon name={timer.kind === "pomodoro" ? "clock" : "hourglass"} size={14} />
        <span class="label">{timer.label}</span>
        <span class="clock" role="timer" data-testid="echo-timer-clock">{timerClock(remainingMs(timer, now))}</span>
        {#if timer.pausedLeft === null}
          <button
            type="button"
            title={`Mettre ${timer.label} en pause`}
            aria-label={`Mettre le minuteur ${timer.label} en pause`}
            data-testid="echo-timer-pause"
            onclick={() => pauseEchoTimer(timer.id)}
          >
            <Icon name="pause" size={12} />
          </button>
        {:else}
          <button
            type="button"
            title={`Reprendre ${timer.label}`}
            aria-label={`Reprendre le minuteur ${timer.label}`}
            data-testid="echo-timer-resume"
            onclick={() => resumeEchoTimer(timer.id)}
          >
            <Icon name="play" size={12} />
          </button>
        {/if}
        <button
          type="button"
          title={`Ajouter 5 minutes à ${timer.label}`}
          aria-label={`Ajouter 5 minutes au minuteur ${timer.label}`}
          data-testid="echo-timer-extend"
          onclick={() => extendEchoTimer(timer.id, 300_000)}
        >
          <Icon name="plus" size={12} />
        </button>
        <button
          type="button"
          title={`Arrêter ${timer.label}`}
          aria-label={`Arrêter le minuteur ${timer.label}`}
          data-testid="echo-timer-cancel"
          onclick={() => cancelTimer(timer.id)}
        >
          <Icon name="close" size={12} />
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .timers {
    position: fixed;
    top: 56px;
    right: 16px;
    z-index: 30;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
    pointer-events: none;
  }
  li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px 4px 10px;
    border: 1px solid var(--rcord-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: var(--rcord-radius-pill, 999px);
    background-color: var(--rcord-surface-raised, var(--bg-secondary));
    box-shadow: var(--rcord-shadow-sm, 0 2px 8px rgba(0, 0, 0, 0.3));
    color: var(--rcord-text-normal, var(--text-normal));
    font-size: 0.8125rem;
    pointer-events: auto;
  }
  .label {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .clock {
    color: var(--rcord-text-link, #38bdf8);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .paused .clock {
    color: var(--rcord-text-muted, var(--text-muted));
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--rcord-text-muted, var(--text-muted));
    cursor: pointer;
  }
  button:hover,
  button:focus-visible {
    background-color: var(--rcord-bg-hover, rgba(255, 255, 255, 0.06));
    color: var(--rcord-text-normal, var(--text-normal));
  }
  @media (max-width: 767px) {
    .timers {
      top: 64px;
    }
    button {
      width: 44px;
      height: 44px;
    }
  }
</style>
