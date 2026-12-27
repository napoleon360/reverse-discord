<script lang="ts">
  import { display } from "../lib/displayPrefs";
  import { voiceTools } from "../lib/panels";
  import { app } from "../lib/store";
  import { exportDiagnostics } from "../lib/voiceDiagnostics";
  import type { LinkSample } from "../lib/voiceDiagnostics";
  import { latencyChart, nearestPoint, pingSummary, voiceNode } from "../lib/voicePopover";
  import type { PingSample } from "../lib/voicePopover";
  import { qualityColor } from "../lib/voiceQuality";
  import { formatKbps, transportName, turnRoute } from "../lib/voiceStats";
  import type { EncryptionStatus, StatsRates } from "../lib/voiceStats";
  import type { PeerStatus, QualityLevel, VoiceTransport } from "../lib/webrtc";
  import Icon from "./Icon.svelte";
  import NoiseStatusLine from "./NoiseStatusLine.svelte";
  import VoiceMlsStatus from "./VoiceMlsStatus.svelte";

  type Props = {
    history: PingSample[];
    now: number;
    samples: LinkSample[];
    rates: StatsRates | null;
    lossOut: number | null;
    audioCodec: string | null;
    videoCodec: string | null;
    sampled: boolean;
    encryption: EncryptionStatus;
  };

  const GRAPH_HEIGHT = 72;
  const LINK_LABELS: Record<PeerStatus, string> = {
    connecting: "connexion…",
    connected: "connecté",
    failed: "échec",
  };
  const QUALITY_LABELS: Record<QualityLevel, string> = {
    good: "bonne",
    fair: "moyenne",
    poor: "mauvaise",
  };
  const ROUTE_LABELS: Record<VoiceTransport, string> = {
    pending: "recherche d'un chemin…",
    direct: "liaison directe",
    relay: "relais du serveur",
  };
  const COLOR_LABELS = { green: "vert", yellow: "jaune", red: "rouge" } as const;
  const RELAY_HINT = "La connexion directe a échoué : le son passe par le serveur";

  let { history, now, samples, rates, lossOut, audioCodec, videoCodec, sampled, encryption }: Props = $props();

  let graphWidth = $state(300);
  let hovered = $state<number | null>(null);
  let exported = $state<string | null>(null);

  const transport = $derived($app.voice.transport);
  const relayedCount = $derived($app.voice.relayPeers.length);
  const turn = $derived(samples.map((sample) => turnRoute(sample.stats)).find((route) => route !== null) ?? null);
  const quality = $derived($app.voice.quality);
  const summary = $derived(pingSummary(history.map((sample) => sample.ms)));
  const chart = $derived(latencyChart(history, now, graphWidth, GRAPH_HEIGHT));
  const marked = $derived(
    chart.points.length === 0 ? null : (chart.points[hovered ?? chart.points.length - 1] ?? null),
  );
  const shownPing = $derived(hovered === null ? summary.last : (chart.points[hovered]?.ms ?? null));
  const node = $derived(voiceNode($app.voice.mode, transport, $app.voice.endpoint, $app.baseUrl));
  const mode = $derived(transportName($app.voice.mode, transport));
  const color = $derived(qualityColor(quality?.level ?? null));
  const modeLabel = $derived(
    $app.voice.mode === "sfu" ? "SFU (serveur vocal)" : $app.voice.mode === "p2p" ? "pair-à-pair" : "—",
  );

  function formatMs(value: number | null): string {
    return value === null ? "—" : `${Math.round(value)} ms`;
  }

  function formatPercent(value: number | null): string {
    return value === null ? "—" : `${value.toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} %`;
  }

  function track(event: PointerEvent): void {
    const box = (event.currentTarget as SVGSVGElement).getBoundingClientRect();
    hovered = box.width === 0 ? null : nearestPoint(chart.points, ((event.clientX - box.left) / box.width) * graphWidth);
  }

  function exportLogs(): void {
    exportDiagnostics(samples, history, lossOut);
    exported = "Diagnostic enregistré (JSON anonymisé, sans jeton ni adresse).";
  }
</script>

<figure class="graph" data-testid="voice-ping-graph" data-samples={chart.points.length}>
  <figcaption>
    <span>Latence</span>
    <strong data-testid="voice-ping-value">{formatMs(shownPing)}</strong>
  </figcaption>
  <div class="plot" bind:clientWidth={graphWidth}>
    <svg
      viewBox={`0 0 ${graphWidth} ${GRAPH_HEIGHT}`}
      width={graphWidth}
      height={GRAPH_HEIGHT}
      role="img"
      aria-label={chart.points.length === 0
        ? "Latence : mesure en cours"
        : `Latence des ${chart.points.length} dernières mesures sur 60 secondes : moyenne ${formatMs(summary.average)}, au plus ${formatMs(summary.peak)}`}
      data-testid="voice-ping-svg"
      onpointermove={track}
      onpointerleave={() => (hovered = null)}
    >
      {#each chart.yTicks as tick, index (index)}
        <line class="rule" class:base={index === chart.yTicks.length - 1} x1="0" x2={graphWidth} y1={tick.position} y2={tick.position} />
      {/each}
      {#each chart.xTicks as tick, index (index)}
        <line class="tick" x1={tick.position} x2={tick.position} y1={GRAPH_HEIGHT - 4} y2={GRAPH_HEIGHT} />
      {/each}
      {#if chart.points.length > 0}
        <path class="area" d={chart.area} />
        <path class="line" d={chart.line} data-testid="voice-ping-line" />
        {#if marked !== null}
          {#if hovered !== null}
            <line class="cross" x1={marked.x} x2={marked.x} y1="0" y2={GRAPH_HEIGHT} />
          {/if}
          <circle class="mark" cx={marked.x} cy={marked.y} r="3.5" />
        {/if}
      {/if}
    </svg>
    <ul class="y-axis" aria-hidden="true" data-testid="voice-ping-scale">
      {#each chart.yTicks as tick, index (index)}
        <li class:under={index === 0} style:top={`${tick.position}px`}>{tick.label}</li>
      {/each}
    </ul>
    {#if chart.points.length === 0}
      <p class="empty">Mesure du réseau…</p>
    {/if}
  </div>
  <ol class="x-axis" aria-hidden="true" data-testid="voice-ping-axis">
    {#each chart.xTicks as tick, index (index)}
      <li>{tick.label}</li>
    {/each}
  </ol>
</figure>

<div class="rows">
  <p class="row">
    <span class="key">Nœud</span>
    <span class="value node" data-testid="voice-node" data-kind={node.kind ?? ""}>{node.label}</span>
  </p>
  <p class="row">
    <span class="key">Transport</span>
    <span class="value" data-testid="voice-mode">
      {modeLabel}{$app.voice.mode === "sfu" && $app.voice.link ? ` · ${LINK_LABELS[$app.voice.link]}` : ""}
    </span>
  </p>
  <p class="row">
    <span class="key">Acheminement</span>
    <span class="value" data-testid="voice-transport" data-transport={transport}>
      {ROUTE_LABELS[transport]}{turn !== null && transport === "direct" ? ` · via ${turn}` : ""}{relayedCount > 0 && transport !== "relay"
        ? ` · ${relayedCount} participant${relayedCount > 1 ? "s" : ""} entendu${relayedCount > 1 ? "s" : ""} par le serveur`
        : ""}
    </span>
  </p>
</div>

<dl class="metrics">
  <div>
    <dt>Latence moyenne</dt>
    <dd data-testid="voice-ping-average">{formatMs(summary.average)}</dd>
  </div>
  <div>
    <dt>Dernière latence enregistrée</dt>
    <dd data-testid="voice-ping-last">{formatMs(summary.last)}</dd>
  </div>
  <div>
    <dt>Perte de paquets sortants</dt>
    <dd data-testid="voice-loss-out">{formatPercent(lossOut)}</dd>
  </div>
  <div>
    <dt>Perte de paquets entrants</dt>
    <dd data-testid="voice-loss-in">{formatPercent(quality?.lossPercent ?? null)}</dd>
  </div>
  <div>
    <dt>Gigue</dt>
    <dd>{formatMs(quality?.jitterMs ?? null)}</dd>
  </div>
  <div>
    <dt>Réseau</dt>
    <dd class="quality" data-testid="voice-quality" data-level={quality?.level ?? "unknown"}>
      <span class="ui-pip {quality?.level ?? 'unknown'}" aria-hidden="true"></span>
      <span>{quality ? QUALITY_LABELS[quality.level] : "mesure…"}</span>
    </dd>
  </div>
</dl>

{#if $app.voice.connected}
  <NoiseStatusLine testid="voice-noise" />
{/if}

<section class="stats" aria-label="Débits et codecs" data-testid="voice-stats" data-color={color}>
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
  {#if sampled && samples.length === 0}
    <p class="hint" data-testid="voice-stats-empty">
      {transport === "relay"
        ? "Le relais du serveur ne fournit pas de statistiques WebRTC."
        : "Aucune liaison WebRTC active pour l'instant."}
    </p>
  {/if}
</section>

{#if $display.developer && $app.voice.connected}
  <VoiceMlsStatus />
{/if}

<p class="help" data-testid="voice-help">
  <Icon name="info" size={14} />
  <span>
    Au-delà de 250 ms de latence, un décalage devient perceptible ; au-delà de 10 % de paquets perdus, la voix
    devient robotique ou hachée.
  </span>
</p>

<div class="actions">
  <button
    type="button"
    class="button-secondary ui-compact"
    data-testid="voice-debug-open"
    onclick={() => voiceTools.set({ kind: "debug" })}
  >
    <Icon name="activity" size={14} />
    <span>Débug</span>
  </button>
  <button type="button" class="button-secondary ui-compact" data-testid="voice-export" onclick={exportLogs}>
    <Icon name="download" size={14} />
    <span>Exporter les logs</span>
  </button>
</div>
{#if exported !== null}
  <p class="hint" role="status" data-testid="voice-export-done">{exported}</p>
{/if}

{#if $app.voice.connected && transport === "relay"}
  <p class="note" title={RELAY_HINT} data-testid="voice-relay">
    <Icon name="server" size={14} />
    <span>Relais serveur : {RELAY_HINT.toLowerCase()}</span>
  </p>
{/if}

<p class="sr-only" data-testid="voice-encryption-detail">{encryption.detail}</p>

<style>
  .graph {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 8px 8px 6px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
  }
  figcaption {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  figcaption strong {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-variant-numeric: tabular-nums;
  }
  .plot {
    position: relative;
    min-height: 72px;
  }
  .plot svg {
    display: block;
    overflow: visible;
    touch-action: none;
  }
  .empty {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    margin: 0;
    color: var(--rcord-text-faint);
    pointer-events: none;
  }
  .rule {
    stroke: var(--rcord-border-muted);
    stroke-width: 1;
    stroke-dasharray: 2 3;
  }
  .rule.base {
    stroke-dasharray: none;
  }
  .tick {
    stroke: var(--rcord-border-muted);
    stroke-width: 1;
  }
  .area {
    fill: color-mix(in srgb, var(--rcord-text-accent) 16%, transparent);
    stroke: none;
  }
  .line {
    fill: none;
    stroke: var(--rcord-text-accent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .cross {
    stroke: var(--rcord-text-faint);
    stroke-width: 1;
  }
  .mark {
    fill: var(--rcord-text-accent);
    stroke: var(--rcord-surface-inset);
    stroke-width: 2;
  }
  .y-axis {
    position: absolute;
    inset: 0;
    margin: 0;
    padding: 0;
    list-style: none;
    pointer-events: none;
  }
  .y-axis li {
    position: absolute;
    left: 2px;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-2xs);
    font-variant-numeric: tabular-nums;
    line-height: 1;
    transform: translateY(-110%);
  }
  .y-axis li.under {
    transform: translateY(10%);
  }
  .x-axis {
    display: flex;
    justify-content: space-between;
    margin: 0;
    padding: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-2xs);
    font-variant-numeric: tabular-nums;
    list-style: none;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
  }
  .value {
    color: var(--rcord-text-normal);
  }
  .node {
    overflow: hidden;
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .metrics,
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 10px;
    margin: 0;
  }
  .metrics div,
  .grid div {
    min-width: 0;
  }
  dt,
  .key {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  dd {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .quality {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .ui-pip {
    width: 0.5rem;
    height: 0.5rem;
  }
  .ui-pip.good {
    background-color: var(--rcord-status-online);
  }
  .ui-pip.fair {
    background-color: var(--rcord-status-idle);
  }
  .ui-pip.poor {
    background-color: var(--rcord-status-dnd);
  }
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
    background-color: color-mix(in srgb, var(--rcord-status-online) 14%, transparent);
    color: color-mix(in srgb, var(--rcord-text-success) 62%, var(--rcord-text-strong));
  }
  .tone.yellow {
    background-color: color-mix(in srgb, var(--rcord-status-idle) 14%, transparent);
    color: color-mix(in srgb, var(--rcord-text-warning) 62%, var(--rcord-text-strong));
  }
  .tone.red {
    background-color: color-mix(in srgb, var(--rcord-status-dnd) 14%, transparent);
    color: color-mix(in srgb, var(--rcord-text-danger) 62%, var(--rcord-text-strong));
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  .help {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.4;
  }
  .help :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .actions button {
    display: inline-flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .note {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    padding: 6px 8px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-warning);
    font-weight: 600;
  }
</style>
