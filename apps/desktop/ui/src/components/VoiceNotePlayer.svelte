<script lang="ts">
  import { onDestroy } from "svelte";
  import { WAVEFORM_BARS, decodeWaveform, downsample, formatClock } from "../lib/voiceNote";
  import Icon from "./Icon.svelte";

  type Props = {
    url: string;
    durationMs: number;
    waveform: string | null;
    onerror?: () => void;
  };

  const SEEK_STEP = 0.05;

  let { url, durationMs, waveform, onerror }: Props = $props();

  let audio = $state<HTMLAudioElement | undefined>(undefined);
  let playing = $state(false);
  let position = $state(0);
  let frame: number | null = null;

  const bars = $derived.by((): number[] => {
    const decoded = decodeWaveform(waveform);
    return decoded.length === 0
      ? Array.from({ length: WAVEFORM_BARS }, () => 0.3)
      : downsample(decoded, WAVEFORM_BARS);
  });
  const total = $derived(Math.max(durationMs, 1));
  const progress = $derived(Math.min(Math.max(position / total, 0), 1));
  const width = $derived(bars.length * 4);

  function follow(): void {
    if (audio !== undefined) {
      position = audio.currentTime * 1000;
    }
    frame = playing ? requestAnimationFrame(follow) : null;
  }

  async function toggle(): Promise<void> {
    if (audio === undefined) {
      return;
    }
    if (playing) {
      audio.pause();
      return;
    }
    try {
      await audio.play();
    } catch {
      onerror?.();
    }
  }

  function seekTo(fraction: number): void {
    if (audio === undefined) {
      return;
    }
    const clamped = Math.min(Math.max(fraction, 0), 1);
    audio.currentTime = (clamped * total) / 1000;
    position = clamped * total;
  }

  function seekPointer(event: PointerEvent): void {
    const target = event.currentTarget as SVGSVGElement;
    const box = target.getBoundingClientRect();
    if (box.width > 0) {
      seekTo((event.clientX - box.left) / box.width);
    }
  }

  function seekKey(event: KeyboardEvent): void {
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      event.preventDefault();
      seekTo(progress + (event.key === "ArrowRight" ? SEEK_STEP : -SEEK_STEP));
    } else if (event.key === "Home" || event.key === "End") {
      event.preventDefault();
      seekTo(event.key === "Home" ? 0 : 1);
    } else if (event.key === " " || event.key === "Enter") {
      event.preventDefault();
      void toggle();
    }
  }

  function onPlay(): void {
    playing = true;
    follow();
  }

  function onStop(): void {
    playing = false;
    if (frame !== null) {
      cancelAnimationFrame(frame);
      frame = null;
    }
  }

  function onEnded(): void {
    onStop();
    position = 0;
  }

  onDestroy(() => {
    onStop();
    audio?.pause();
  });
</script>

<div class="voice-note" data-testid="voice-note">
  <button
    type="button"
    class="toggle"
    aria-label={playing ? "Mettre en pause le message vocal" : "Lire le message vocal"}
    onclick={() => void toggle()}
  >
    <Icon name={playing ? "pause" : "play"} size={16} />
  </button>
  <svg
    class="wave"
    viewBox={`0 0 ${width} 32`}
    preserveAspectRatio="none"
    role="slider"
    tabindex="0"
    aria-label="Position dans le message vocal"
    aria-valuemin="0"
    aria-valuemax={Math.round(total / 1000)}
    aria-valuenow={Math.round(position / 1000)}
    aria-valuetext={`${formatClock(position)} sur ${formatClock(total)}`}
    onpointerdown={seekPointer}
    onkeydown={seekKey}
    data-testid="voice-note-wave"
  >
    {#each bars as level, index (index)}
      {@const height = Math.max(level, 0.08) * 28}
      <rect
        class:played={(index + 0.5) / bars.length <= progress}
        x={index * 4 + 0.5}
        y={16 - height / 2}
        width="2.5"
        {height}
        rx="1.25"
      ></rect>
    {/each}
  </svg>
  <span class="clock">{formatClock(playing || position > 0 ? position : total)}</span>
  <audio
    bind:this={audio}
    preload="none"
    src={url}
    onplay={onPlay}
    onpause={onStop}
    onended={onEnded}
    onerror={() => onerror?.()}
  ></audio>
</div>

<style>
  .voice-note {
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    width: min(360px, 100%);
    padding: 8px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-pill);
    background-color: var(--surface-glass-soft);
  }
  .toggle {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    border: 0;
    border-radius: 50%;
    background-color: var(--accent);
    background-image: var(--accent-gradient);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .wave {
    flex: 1;
    height: 32px;
    min-width: 0;
    cursor: pointer;
  }
  .wave:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  rect {
    fill: var(--text-faint);
    transition: fill var(--transition);
  }
  rect.played {
    fill: var(--brand);
  }
  .clock {
    flex: none;
    min-width: 2.5rem;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  audio {
    display: none;
  }
  @media (max-width: 767px) {
    .toggle {
      width: 44px;
      height: 44px;
    }
  }
</style>
