<script lang="ts">
  import { noiseStatus } from "../lib/noiseStatus";
  import LevelMeter from "./LevelMeter.svelte";

  type Props = { meter?: boolean; testid?: string };

  let { meter = false, testid = "noise-status" }: Props = $props();

  const noise = $derived($noiseStatus);
  const latency = $derived(
    noise.latencyMs === null
      ? null
      : `${noise.latencyMs.toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} ms`,
  );
  const label = $derived.by(() => {
    if (noise.phase === "loading") {
      return noise.engine === "rnnoise" ? "IA locale : chargement du modèle…" : "Filtre avancé : démarrage…";
    }
    if (noise.phase === "active") {
      return noise.engine === "rnnoise" ? "IA locale (RNNoise) active" : "Filtre avancé (spectral) actif";
    }
    if (noise.phase === "fallback") {
      return "Filtre avancé (spectral) actif à la place de l'IA locale";
    }
    return "Aucun filtre local en cours";
  });
</script>

<div class="noise" data-testid={testid} data-engine={noise.engine ?? "none"} data-phase={noise.phase}>
  <p class="line" role="status">
    <span class="pip {noise.phase}" aria-hidden="true"></span>
    <span>{label}</span>
    {#if latency !== null}
      <span class="latency" data-testid={`${testid}-latency`}>· latence ajoutée {latency}</span>
    {/if}
  </p>
  {#if noise.notice}
    <p class="ui-alert warning" data-testid={`${testid}-fallback`}>{noise.notice}</p>
  {/if}
  {#if meter && noise.engine === "rnnoise" && noise.phase === "active"}
    <LevelMeter value={noise.voice} label="Voix détectée par l'IA locale" testid={`${testid}-voice`} segments={20} />
  {/if}
</div>

<style>
  .noise {
    display: grid;
    gap: 6px;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  .latency {
    color: var(--rcord-text-faint);
    font-variant-numeric: tabular-nums;
  }
  .pip {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background-color: var(--rcord-text-faint);
  }
  .pip.active {
    background-color: var(--rcord-status-online);
  }
  .pip.loading {
    background-color: var(--rcord-status-idle);
  }
  .pip.fallback {
    background-color: var(--rcord-status-dnd);
  }
  .ui-alert {
    margin: 0;
  }
</style>
