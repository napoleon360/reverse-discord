<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { VOICE_NOTE_MIN_MS, formatClock } from "../lib/voiceNote";
  import { recordNote } from "../lib/voiceRecorder";
  import type { NoteRecorder, RecordedNote } from "../lib/voiceRecorder";
  import Icon from "./Icon.svelte";

  type Props = {
    deviceId: string | null;
    onrecorded: (note: RecordedNote) => void;
    oncancel: () => void;
    onerror: (message: string) => void;
  };

  const TICK_MS = 200;
  const VISIBLE_BARS = 40;

  let { deviceId, onrecorded, oncancel, onerror }: Props = $props();

  let recorder = $state<NoteRecorder | null>(null);
  let elapsed = $state(0);
  let levels = $state<number[]>([]);
  let busy = $state(true);
  let ticker: ReturnType<typeof setInterval> | null = null;
  let closed = false;

  function stopTicker(): void {
    if (ticker !== null) {
      clearInterval(ticker);
      ticker = null;
    }
  }

  async function start(): Promise<void> {
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          deviceId: deviceId === null ? undefined : { ideal: deviceId },
          echoCancellation: true,
          noiseSuppression: true,
        },
      });
      if (closed) {
        for (const track of stream.getTracks()) {
          track.stop();
        }
        return;
      }
      const started = await recordNote(stream);
      if (closed) {
        started.cancel();
        return;
      }
      recorder = started;
      ticker = setInterval(() => {
        elapsed = performance.now() - started.startedAt;
        levels = started.levels().slice(-VISIBLE_BARS);
      }, TICK_MS);
    } catch (failure) {
      onerror(
        failure instanceof Error && failure.message !== ""
          ? `Micro indisponible : ${failure.message}`
          : "Micro indisponible",
      );
    } finally {
      busy = false;
    }
  }

  function cancel(): void {
    stopTicker();
    recorder?.cancel();
    recorder = null;
    oncancel();
  }

  async function finish(): Promise<void> {
    const active = recorder;
    if (active === null || busy) {
      return;
    }
    busy = true;
    stopTicker();
    try {
      const note = await active.stop();
      recorder = null;
      if (note.durationMs < VOICE_NOTE_MIN_MS) {
        onerror("Message vocal trop court");
      } else {
        onrecorded(note);
      }
    } catch (failure) {
      recorder = null;
      onerror(failure instanceof Error ? failure.message : "Enregistrement impossible");
    }
  }

  onMount(() => {
    void start();
  });

  onDestroy(() => {
    closed = true;
    stopTicker();
    recorder?.cancel();
    recorder = null;
  });
</script>

<div class="recording" role="status" aria-live="polite" data-testid="voice-recording">
  <span class="rec-dot" aria-hidden="true"></span>
  <span class="rec-time">{formatClock(elapsed)}</span>
  <svg class="rec-wave" viewBox="0 0 160 24" preserveAspectRatio="none" aria-hidden="true">
    {#each levels as level, index (index)}
      <rect
        x={index * 4}
        y={12 - Math.max(level, 0.05) * 11}
        width="2.5"
        height={Math.max(level, 0.05) * 22}
        rx="1"
      ></rect>
    {/each}
  </svg>
  <button type="button" class="button-quiet" onclick={cancel} data-testid="voice-cancel">
    Annuler
  </button>
  <button
    type="button"
    class="button-primary"
    disabled={busy || recorder === null}
    onclick={() => void finish()}
    data-testid="voice-send"
  >
    <Icon name="send" size={16} />
    Envoyer
  </button>
</div>

<style>
  .recording {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--danger-line);
    border-radius: 12px;
    background-color: var(--surface-glass);
    color: var(--text-strong);
    font-size: 0.8125rem;
  }
  .rec-dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background-color: var(--danger-line);
    animation: pulse 1.2s ease-in-out infinite;
  }
  .rec-time {
    min-width: 2.75rem;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .rec-wave {
    flex: 1;
    height: 24px;
    min-width: 0;
    fill: var(--brand);
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .rec-dot {
      animation: none;
    }
  }
</style>
