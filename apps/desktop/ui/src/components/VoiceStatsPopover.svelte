<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { app, voiceStatsLinks } from "../lib/store";
  import { qualityColor } from "../lib/voiceQuality";
  import { formatKbps, ratesBetween, readCounters, transportName } from "../lib/voiceStats";
  import type { StatsCounters, StatsRates } from "../lib/voiceStats";

  const SAMPLE_MS = 1_000;
  const COLOR_LABELS = { green: "vert", yellow: "jaune", red: "rouge" } as const;

  let previous: StatsCounters | null = null;
  let rates = $state<StatsRates | null>(null);
  let audioCodec = $state<string | null>(null);
  let videoCodec = $state<string | null>(null);
  let empty = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;
  let busy = false;

  const mode = $derived(transportName($app.voice.mode, $app.voice.transport));
  const color = $derived(qualityColor($app.voice.quality?.level ?? null));

  async function sample(): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    try {
      const links = voiceStatsLinks();
      const reports = await Promise.all(
        links.map((link) =>
          link
            .getStats()
            .then((report) => {
              const stats: Record<string, unknown>[] = [];
              report.forEach((stat: Record<string, unknown>) => stats.push(stat));
              return stats;
            })
            .catch(() => null),
        ),
      );
      const listed = reports.filter((report): report is Record<string, unknown>[] => report !== null);
      if (listed.length === 0) {
        previous = null;
        rates = null;
        audioCodec = null;
        videoCodec = null;
        empty = true;
        return;
      }
      const next = readCounters(listed, performance.now());
      rates = previous === null ? rates : ratesBetween(previous, next);
      previous = next;
      audioCodec = next.audioCodec;
      videoCodec = next.videoCodec;
      empty = false;
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void sample();
    timer = setInterval(() => void sample(), SAMPLE_MS);
  });

  onDestroy(() => {
    if (timer !== null) {
      clearInterval(timer);
    }
  });
</script>

<section class="stats" aria-label="Statistiques techniques de la connexion" data-testid="voice-stats" data-color={color}>
  <p class="mode">
    <span class="key">Mode</span>
    <strong data-testid="voice-stats-mode">{mode ?? "—"}</strong>
    <span class="tone {color}" data-testid="voice-stats-color" title={`Indicateur ${COLOR_LABELS[color]}`}>
      {COLOR_LABELS[color]}
    </span>
  </p>
  <dl class="grid">
    <div>
      <dt>Audio entrant</dt>
      <dd data-testid="voice-stats-audio-in">{formatKbps(rates?.audioInKbps ?? null)}</dd>
    </div>
    <div>
      <dt>Audio sortant</dt>
      <dd data-testid="voice-stats-audio-out">{formatKbps(rates?.audioOutKbps ?? null)}</dd>
    </div>
    <div>
      <dt>Vidéo entrante</dt>
      <dd data-testid="voice-stats-video-in">{formatKbps(rates?.videoInKbps ?? null)}</dd>
    </div>
    <div>
      <dt>Vidéo sortante</dt>
      <dd data-testid="voice-stats-video-out">{formatKbps(rates?.videoOutKbps ?? null)}</dd>
    </div>
    <div>
      <dt>Codec audio</dt>
      <dd data-testid="voice-stats-audio-codec">{audioCodec ?? "—"}</dd>
    </div>
    <div>
      <dt>Codec vidéo</dt>
      <dd data-testid="voice-stats-video-codec">{videoCodec ?? "—"}</dd>
    </div>
  </dl>
  {#if empty}
    <p class="hint" data-testid="voice-stats-empty">
      {$app.voice.transport === "relay"
        ? "Le relais du serveur ne fournit pas de statistiques WebRTC."
        : "Aucune liaison WebRTC active pour l'instant."}
    </p>
  {/if}
</section>

<style>
  .stats {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .mode {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin: 0;
  }
  .key,
  dt {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  strong {
    color: var(--rcord-text-strong);
  }
  .tone {
    margin-left: auto;
    padding: 0 6px;
    border-radius: var(--rcord-radius-sm);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
  }
  .tone.green {
    background-color: color-mix(in srgb, var(--rcord-status-online) 22%, transparent);
    color: var(--rcord-text-success);
  }
  .tone.yellow {
    background-color: color-mix(in srgb, var(--rcord-status-idle) 22%, transparent);
    color: var(--rcord-text-warning);
  }
  .tone.red {
    background-color: color-mix(in srgb, var(--rcord-status-dnd) 22%, transparent);
    color: var(--rcord-text-danger);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 10px;
    margin: 0;
  }
  .grid div {
    min-width: 0;
  }
  dd {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
</style>
