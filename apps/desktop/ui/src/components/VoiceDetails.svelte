<script lang="ts">
  import type { Id } from "../lib/api";
  import { app } from "../lib/store";
  import { nearestPoint, pingSummary, sparkline } from "../lib/voicePopover";
  import type { VoiceStatus } from "../lib/voicePopover";
  import type { PeerStatus, QualityLevel, VoiceTransport } from "../lib/webrtc";
  import Icon from "./Icon.svelte";
  import VoiceParticipants from "./VoiceParticipants.svelte";

  type Props = { history: number[]; status: VoiceStatus; place: string; rosterId: Id | null };

  const loadStats = () => import("./VoiceStatsPopover.svelte");
  const loadInvite = () => import("./VoiceInvitePicker.svelte");

  const GRAPH_HEIGHT = 56;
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
  const RELAY_HINT = "La connexion directe a échoué : le son passe par le serveur";

  let { history, status, place, rosterId }: Props = $props();

  let graphWidth = $state(256);
  let hovered = $state<number | null>(null);
  let inviting = $state(false);

  const transport = $derived($app.voice.transport);
  const relayedCount = $derived($app.voice.relayPeers.length);
  const quality = $derived($app.voice.quality);
  const summary = $derived(pingSummary(history));
  const chart = $derived(sparkline(history, graphWidth, GRAPH_HEIGHT));
  const marked = $derived(
    chart.points.length === 0 ? null : (chart.points[hovered ?? chart.points.length - 1] ?? null),
  );
  const shownPing = $derived(hovered === null ? summary.last : (history[hovered] ?? null));
  const inviteChannel = $derived(
    $app.voice.connected && $app.voice.guildId !== null ? $app.voice.channelId : null,
  );
  const modeLabel = $derived(
    $app.voice.mode === "sfu" ? "relais SFU chiffré (DTLS-SRTP)" : "pair-à-pair",
  );

  function formatMs(value: number | null): string {
    return value === null ? "—" : `${Math.round(value)} ms`;
  }

  function formatPercent(value: number | null): string {
    return value === null ? "—" : `${value.toFixed(1)} %`;
  }

  function track(event: PointerEvent): void {
    const box = (event.currentTarget as SVGSVGElement).getBoundingClientRect();
    hovered = box.width === 0 ? null : nearestPoint(chart.points, ((event.clientX - box.left) / box.width) * graphWidth);
  }
</script>

<div class="summary">
  <span class="state {status.tone}">{status.label}</span>
  <span class="place" title={place}>{place}</span>
</div>

<figure class="graph" data-testid="voice-ping-graph" data-samples={history.length}>
  <figcaption>
    <span>Ping</span>
    <strong data-testid="voice-ping-value">{formatMs(shownPing)}</strong>
  </figcaption>
  <div class="plot" bind:clientWidth={graphWidth}>
    {#if history.length === 0}
      <p class="empty">Mesure du réseau…</p>
    {:else}
      <svg
        viewBox={`0 0 ${graphWidth} ${GRAPH_HEIGHT}`}
        width={graphWidth}
        height={GRAPH_HEIGHT}
        role="img"
        aria-label={`Ping des ${history.length} dernières mesures : moyen ${formatMs(summary.average)}, au plus ${formatMs(summary.peak)}`}
        onpointermove={track}
        onpointerleave={() => (hovered = null)}
      >
        <line class="rule" x1="0" x2={graphWidth} y1="2" y2="2" />
        <line class="rule base" x1="0" x2={graphWidth} y1={GRAPH_HEIGHT - 0.5} y2={GRAPH_HEIGHT - 0.5} />
        <path class="area" d={chart.area} />
        <path class="line" d={chart.line} />
        {#if marked !== null}
          {#if hovered !== null}
            <line class="cross" x1={marked.x} x2={marked.x} y1="0" y2={GRAPH_HEIGHT} />
          {/if}
          <circle class="mark" cx={marked.x} cy={marked.y} r="4" />
        {/if}
      </svg>
      <span class="ceiling" aria-hidden="true">{chart.ceiling} ms</span>
    {/if}
  </div>
</figure>

<dl class="metrics">
  <div>
    <dt>Ping moyen</dt>
    <dd data-testid="voice-ping-average">{formatMs(summary.average)}</dd>
  </div>
  <div>
    <dt>Dernier ping</dt>
    <dd>{formatMs(summary.last)}</dd>
  </div>
  <div>
    <dt>Perte de paquets</dt>
    <dd>{formatPercent(quality?.lossPercent ?? null)}</dd>
  </div>
  <div>
    <dt>Gigue</dt>
    <dd>{formatMs(quality?.jitterMs ?? null)}</dd>
  </div>
</dl>

<p class="quality" data-testid="voice-quality" data-level={quality?.level ?? "unknown"}>
  <span class="ui-pip {quality?.level ?? 'unknown'}" aria-hidden="true"></span>
  <span>{quality ? `Réseau ${QUALITY_LABELS[quality.level]}` : "Mesure du réseau…"}</span>
</p>

<div class="rows">
  <p class="row">
    <span class="key">Transport</span>
    <span class="value" data-testid="voice-mode">
      {modeLabel}{$app.voice.mode === "sfu" && $app.voice.link ? ` · ${LINK_LABELS[$app.voice.link]}` : ""}
    </span>
  </p>
  <p class="row">
    <span class="key">Acheminement</span>
    <span class="value" data-testid="voice-transport" data-transport={transport}>
      {ROUTE_LABELS[transport]}{relayedCount > 0 && transport !== "relay"
        ? ` · ${relayedCount} participant${relayedCount > 1 ? "s" : ""} entendu${relayedCount > 1 ? "s" : ""} par le serveur`
        : ""}
    </span>
  </p>
</div>

{#await loadStats() then loaded}
  {@const VoiceStatsPopover = loaded.default}
  <VoiceStatsPopover />
{/await}

{#if $app.voice.connected && transport === "relay"}
  <p class="note" title={RELAY_HINT} data-testid="voice-relay">
    <Icon name="server" size={14} />
    <span>Relais serveur : {RELAY_HINT.toLowerCase()}</span>
  </p>
{/if}

{#if inviteChannel !== null}
  <div class="invite">
    <button
      type="button"
      class="button-secondary ui-compact"
      aria-expanded={inviting}
      data-testid="voice-invite-open"
      onclick={() => (inviting = !inviting)}
    >
      <Icon name="phone-incoming" size={14} />
      <span>{inviting ? "Fermer" : "Inviter au vocal"}</span>
    </button>
    {#if inviting}
      {#await loadInvite() then loaded}
        {@const VoiceInvitePicker = loaded.default}
        <VoiceInvitePicker channelId={inviteChannel} />
      {/await}
    {/if}
  </div>
{/if}

{#if rosterId !== null}
  <div class="roster">
    <p class="key">Dans le salon</p>
    <VoiceParticipants channelId={rosterId} />
  </div>
{/if}

<style>
  .summary {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .state {
    color: var(--rcord-text-success);
    font-size: var(--rcord-font-size-md);
    font-weight: 700;
  }
  .state.pending {
    color: var(--rcord-text-warning);
  }
  .state.bad {
    color: var(--rcord-text-danger);
  }
  .place {
    overflow: hidden;
    color: var(--rcord-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .graph {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 8px;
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
    min-height: 56px;
  }
  .plot svg {
    display: block;
    overflow: visible;
    touch-action: none;
  }
  .empty {
    margin: 0;
    padding-top: 18px;
    color: var(--rcord-text-faint);
    text-align: center;
  }
  .rule {
    stroke: var(--rcord-border-muted);
    stroke-width: 1;
    stroke-dasharray: 2 3;
  }
  .rule.base {
    stroke-dasharray: none;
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
  .ceiling {
    position: absolute;
    top: -2px;
    left: 2px;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-2xs);
    pointer-events: none;
  }
  .metrics {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 10px;
    margin: 0;
  }
  .metrics div {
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
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
  }
  .quality {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-normal);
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
  .invite {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .invite > button {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .roster {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .roster :global(.participants) {
    padding-left: 0;
  }
</style>
