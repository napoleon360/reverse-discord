<script lang="ts">
  import { onDestroy } from "svelte";
  import { COMPARE_SECONDS, describeReduction, filterOffline, floorReduction, playSample, recordRaw } from "../lib/micCompare";
  import type { CompareSample, ComparePlayback } from "../lib/micCompare";
  import type { LocalEngine } from "../lib/noiseSuppression";
  import { captureSlot } from "../lib/captureSlot";
  import { openUnfilteredMicrophone, stopStream } from "../lib/webrtc";
  import Icon from "./Icon.svelte";

  type Props = { deviceId: string | null; outputId: string | null; engine: LocalEngine };

  let { deviceId, outputId, engine }: Props = $props();

  type Phase = "idle" | "recording" | "filtering" | "ready" | "playing" | "error";

  let phase = $state<Phase>("idle");
  let sample = $state<CompareSample | null>(null);
  let summary = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let remaining = $state(0);
  let playing = $state<"raw" | "filtered" | null>(null);
  let playback: ComparePlayback | null = null;
  let countdown: ReturnType<typeof setInterval> | null = null;
  let epoch = 0;
  const microphone = captureSlot(stopStream);

  const engineLabel = $derived(engine === "rnnoise" ? "l'IA locale (RNNoise)" : "le filtre avancé");

  function stopPlayback(): void {
    playback?.stop();
    playback = null;
    playing = null;
  }

  function stopCountdown(): void {
    if (countdown !== null) {
      clearInterval(countdown);
      countdown = null;
    }
  }

  async function record(): Promise<void> {
    stopPlayback();
    epoch += 1;
    const mine = epoch;
    failure = null;
    summary = null;
    sample = null;
    const stream = await microphone.open(() => openUnfilteredMicrophone(deviceId));
    if (mine !== epoch) {
      return;
    }
    if (stream === null) {
      phase = "error";
      failure = "Le micro n'a pas pu être ouvert : vérifiez qu'il est branché et autorisé.";
      return;
    }
    phase = "recording";
    remaining = COMPARE_SECONDS;
    countdown = setInterval(() => (remaining = Math.max(0, remaining - 1)), 1000);
    try {
      const raw = await recordRaw(stream);
      microphone.close();
      stopCountdown();
      if (mine !== epoch) {
        return;
      }
      phase = "filtering";
      const filtered = await filterOffline(raw, engine);
      if (mine !== epoch) {
        return;
      }
      sample = { raw, filtered, floorDb: floorReduction(raw, filtered), engine };
      summary = describeReduction(sample.floorDb);
      phase = "ready";
    } catch {
      microphone.close();
      stopCountdown();
      if (mine === epoch) {
        phase = "error";
        failure = "La comparaison n'a pas pu être préparée sur cet appareil.";
      }
    }
  }

  async function play(which: "raw" | "filtered", chain: boolean): Promise<void> {
    if (sample === null) {
      return;
    }
    stopPlayback();
    playing = which;
    phase = "playing";
    const current = playSample(which === "raw" ? sample.raw : sample.filtered, outputId);
    playback = current;
    await current.done;
    if (playback !== current) {
      return;
    }
    playback = null;
    if (chain && which === "raw") {
      await play("filtered", false);
      return;
    }
    playing = null;
    phase = "ready";
  }

  onDestroy(() => {
    epoch += 1;
    microphone.close();
    stopCountdown();
    stopPlayback();
  });
</script>

<div class="compare" data-testid="mic-compare" data-phase={phase}>
  <p class="ui-hint">
    Enregistrez {COMPARE_SECONDS} secondes, puis réécoutez-les telles quelles et après {engineLabel}. Rien n'est envoyé ni gardé.
  </p>
  <div class="ui-actions">
    <button
      type="button"
      class="button-secondary ui-compact"
      disabled={phase === "recording" || phase === "filtering"}
      data-testid="mic-compare-record"
      onclick={() => void record()}
    >
      <Icon name="mic" size={14} />
      <span>
        {phase === "recording"
          ? `Enregistrement… ${remaining} s`
          : phase === "filtering"
            ? "Filtrage…"
            : sample === null
              ? "Comparer avant / après"
              : "Réenregistrer"}
      </span>
    </button>
    {#if sample !== null}
      <button
        type="button"
        class="button-quiet ui-compact"
        aria-pressed={playing === "raw"}
        data-testid="mic-compare-raw"
        onclick={() => void play("raw", false)}
      >
        Sans filtre
      </button>
      <button
        type="button"
        class="button-quiet ui-compact"
        aria-pressed={playing === "filtered"}
        data-testid="mic-compare-filtered"
        onclick={() => void play("filtered", false)}
      >
        Avec filtre
      </button>
      <button type="button" class="button-quiet ui-compact" data-testid="mic-compare-both" onclick={() => void play("raw", true)}>
        Les deux à la suite
      </button>
      {#if playing !== null}
        <button type="button" class="button-quiet ui-compact" data-testid="mic-compare-stop" onclick={stopPlayback}>
          Arrêter
        </button>
      {/if}
    {/if}
  </div>
  {#if summary !== null}
    <p class="result" role="status" data-testid="mic-compare-result">{summary}</p>
  {/if}
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="mic-compare-error">{failure}</p>
  {/if}
</div>

<style>
  .compare {
    display: grid;
    gap: 8px;
  }
  .compare .ui-hint,
  .result {
    margin: 0;
  }
  .result {
    color: var(--rcord-text-normal);
    font-size: 0.8125rem;
  }
</style>
