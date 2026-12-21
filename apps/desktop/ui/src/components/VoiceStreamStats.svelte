<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { Id, VideoSource } from "../lib/api";
  import { displayName } from "../lib/format";
  import { setAudioPrefs } from "../lib/lateActions";
  import { fetchSfuStats } from "../lib/sfuApi";
  import type { SfuStats } from "../lib/sfuApi";
  import { changeShareProfile } from "../lib/sharedActions";
  import { AdviceTracker, LAYER_LABELS, profileLabel } from "../lib/sharePresets";
  import type { BroadcastAdvice } from "../lib/sharePresets";
  import { VIEWER_QUALITY_LABELS, shownQuality } from "../lib/streamQualityPref";
  import { app, findUser } from "../lib/store";
  import { codecLabel, encoderLabel } from "../lib/videoCodecs";
  import { broadcastStats, streamStats } from "../lib/voiceActions";
  import { formatKbps } from "../lib/voiceStats";
  import type { LayerStats, ShareProfile, VideoStats } from "../lib/webrtc";

  type Watched = { userId: Id; source: VideoSource; stats: VideoStats | null };
  type Broadcast = { source: VideoSource; layers: LayerStats[] };

  const SAMPLE_MS = 2_000;
  const SOURCE_LABELS: Record<VideoSource, string> = { screen: "Écran", camera: "Caméra" };
  const LIMITATIONS: Record<string, string> = {
    cpu: "processeur",
    bandwidth: "bande passante",
    other: "autre",
  };

  let watched = $state<Watched[]>([]);
  let broadcasts = $state<Broadcast[]>([]);
  let relay = $state<SfuStats | null>(null);
  let relayFailed = $state(false);
  let advice = $state<BroadcastAdvice | null>(null);
  let switching = $state(false);
  let loaded = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;
  let busy = false;
  const tracker = new AdviceTracker();

  const sfu = $derived($app.voice.mode === "sfu" && $app.voice.connected);
  const empty = $derived($app.watching.length === 0 && !$app.screenSharing && !$app.cameraOn);

  function name(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function size(width: number | null, height: number | null, fps: number | null): string {
    if (width === null || height === null) {
      return "—";
    }
    return `${width}×${height}${fps === null ? "" : ` · ${Math.round(fps)} i/s`}`;
  }

  function layerOf(userId: Id, source: VideoSource): string {
    const found = relay?.watching.find((entry) => entry.userId === userId && entry.source === source);
    return found?.layer ? LAYER_LABELS[found.layer] : "—";
  }

  function audienceOf(source: VideoSource): number[] | null {
    const found = relay?.publishing.find((entry) => entry.source === source);
    return found === undefined || found.audience.length === 0 ? null : found.audience;
  }

  function audienceText(source: VideoSource): string {
    const audience = audienceOf(source);
    if (audience === null) {
      return "—";
    }
    return ["high", "mid", "low"]
      .map((layer, index) => `${LAYER_LABELS[layer]} ${audience[2 - index] ?? 0}`)
      .join(" · ");
  }

  function sentLayers(layers: LayerStats[]): string {
    const active = layers.filter((layer) => layer.active && layer.height !== null);
    return active.length === 0 ? "—" : active.map((layer) => `${layer.height}p`).join(" · ");
  }

  function sentKbps(layers: LayerStats[]): number | null {
    const measured = layers.filter((layer) => layer.kbps !== null);
    return measured.length === 0 ? null : measured.reduce((sum, layer) => sum + (layer.kbps ?? 0), 0);
  }

  function encoderOf(layers: LayerStats[]): string {
    const first = layers.find((layer) => layer.encoder !== null || layer.encoderName !== null);
    if (first === undefined) {
      return "—";
    }
    return first.encoderName === null ? encoderLabel(first.encoder) : `${encoderLabel(first.encoder)} — ${first.encoderName}`;
  }

  function limitationOf(layers: LayerStats[]): string | null {
    return layers.map((layer) => layer.limitation).find((reason) => reason !== null && reason !== "none") ?? null;
  }

  async function sample(): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    try {
      const state = $app;
      watched = await Promise.all(
        state.watching.map(async (entry) => ({
          userId: entry.userId,
          source: entry.source,
          stats: await streamStats(entry.userId, entry.source).catch(() => null),
        })),
      );
      const sources: VideoSource[] = [];
      if (state.screenSharing) {
        sources.push("screen");
      }
      if (state.cameraOn) {
        sources.push("camera");
      }
      broadcasts = await Promise.all(
        sources.map(async (source) => ({ source, layers: await broadcastStats(source).catch(() => []) })),
      );
      if (sfu) {
        try {
          relay = await fetchSfuStats();
          relayFailed = false;
        } catch {
          relayFailed = true;
        }
      } else {
        relay = null;
        relayFailed = false;
      }
      const screen = broadcasts.find((entry) => entry.source === "screen");
      if (screen === undefined) {
        tracker.reset();
        advice = null;
      } else {
        advice = tracker.observe({
          profile: state.shareProfile,
          audience: audienceOf("screen"),
          limitation: limitationOf(screen.layers),
          encoder: screen.layers.find((layer) => layer.encoder !== null)?.encoder ?? null,
        });
      }
      loaded = true;
    } finally {
      busy = false;
    }
  }

  async function lighten(profile: ShareProfile): Promise<void> {
    switching = true;
    try {
      setAudioPrefs({ shareProfile: profile });
      await changeShareProfile(profile);
      tracker.reset();
      advice = null;
    } finally {
      switching = false;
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

<section class="streams" aria-label="Statistiques de diffusion" data-testid="voice-stream-stats">
  <p class="head">
    <span class="key">Diffusion vidéo</span>
    {#if sfu && relay !== null}
      <span class="link" data-testid="voice-stream-downlink">
        Débit estimé {formatKbps(relay.downlinkKbps)}{relay.lossPermille === null ? "" : ` · perte ${(relay.lossPermille / 10).toLocaleString("fr-FR")} %`}
      </span>
    {/if}
  </p>

  {#if empty}
    <p class="hint" data-testid="voice-stream-empty">Aucun stream regardé ni diffusé pour l'instant.</p>
  {:else if !loaded}
    <p class="hint" role="status">Mesure en cours…</p>
  {/if}

  {#each watched as entry (`${entry.userId}:${entry.source}`)}
    <div class="block" data-testid="voice-stream-watched">
      <p class="title">{SOURCE_LABELS[entry.source]} de {name(entry.userId)}</p>
      <dl class="grid">
        <div>
          <dt>Codec</dt>
          <dd data-testid="voice-stream-codec">{codecLabel(entry.stats?.codec ?? null)}</dd>
        </div>
        <div>
          <dt>Image reçue</dt>
          <dd>{size(entry.stats?.width ?? null, entry.stats?.height ?? null, entry.stats?.fps ?? null)}</dd>
        </div>
        <div>
          <dt>Couche reçue</dt>
          <dd data-testid="voice-stream-layer">{sfu ? layerOf(entry.userId, entry.source) : "Une seule (relais)"}</dd>
        </div>
        <div>
          <dt>Qualité choisie</dt>
          <dd>{VIEWER_QUALITY_LABELS[shownQuality($app.watching.find((item) => item.userId === entry.userId && item.source === entry.source)?.quality ?? "auto")]}</dd>
        </div>
        <div>
          <dt>Débit reçu</dt>
          <dd>{formatKbps(entry.stats?.kbps ?? null)}</dd>
        </div>
        <div>
          <dt>Perte</dt>
          <dd>{entry.stats === null || entry.stats.lossPercent === null ? "—" : `${entry.stats.lossPercent.toLocaleString("fr-FR")} %`}</dd>
        </div>
      </dl>
    </div>
  {/each}

  {#each broadcasts as entry (entry.source)}
    <div class="block" data-testid="voice-stream-broadcast">
      <p class="title">Votre {SOURCE_LABELS[entry.source].toLowerCase()}{entry.source === "screen" ? ` · ${profileLabel($app.shareProfile)}` : ""}</p>
      <dl class="grid">
        <div>
          <dt>Codec</dt>
          <dd data-testid="voice-stream-broadcast-codec">{codecLabel(entry.layers.find((layer) => layer.codec !== null)?.codec ?? null)}</dd>
        </div>
        <div>
          <dt>Encodeur</dt>
          <dd data-testid="voice-stream-encoder">{encoderOf(entry.layers)}</dd>
        </div>
        <div>
          <dt>Couches envoyées</dt>
          <dd>{sentLayers(entry.layers)}</dd>
        </div>
        <div>
          <dt>Débit envoyé</dt>
          <dd>{formatKbps(sentKbps(entry.layers))}</dd>
        </div>
        <div>
          <dt>Spectateurs par couche</dt>
          <dd data-testid="voice-stream-audience">{sfu ? audienceText(entry.source) : "—"}</dd>
        </div>
        <div>
          <dt>Limité par</dt>
          <dd>{LIMITATIONS[limitationOf(entry.layers) ?? ""] ?? "rien"}</dd>
        </div>
      </dl>
    </div>
  {/each}

  {#if advice !== null}
    <div class="ui-alert advice" role="status" data-testid="voice-stream-advice" data-kind={advice.kind}>
      <p>{advice.text}</p>
      {#if advice.lighter !== null}
        {@const lighter = advice.lighter}
        <button
          type="button"
          class="button-secondary ui-compact"
          disabled={switching}
          data-testid="voice-stream-lighter"
          onclick={() => void lighten(lighter)}
        >
          Passer en {profileLabel(lighter)}
        </button>
      {/if}
    </div>
  {/if}

  {#if relayFailed}
    <p class="hint" role="status" data-testid="voice-stream-relay-error">Les mesures du relais sont momentanément indisponibles.</p>
  {/if}
</section>

<style>
  .streams {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
    margin: 0;
  }
  .key {
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  .link {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .title {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  dt {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  dd {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .advice {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }
  .advice p {
    margin: 0;
  }
</style>
