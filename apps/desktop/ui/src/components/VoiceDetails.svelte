<script lang="ts">
  import { app, broadcastStats, changeShareProfile, nativeCaptureStats, voiceInput } from "../lib/store";
  import type { NativeShareStats } from "../lib/desktopCapture";
  import { relayedBroadcast } from "../lib/voiceDock";
  import { SHARE_PROFILES, profileCeilingKbps, profileFrameRate } from "../lib/webrtc";
  import type { LayerStats, PeerStatus, QualityLevel, ShareProfile, VoiceTransport } from "../lib/webrtc";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { onvoicesettings?: () => void };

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
  const PROFILE_LABELS = {
    isolation: "isolement de la voix",
    studio: "studio",
    custom: "personnalisé",
  } as const;
  const SINGLE_LAYER_HINT =
    "Votre vidéo passe par le serveur : une seule qualité est envoyée (720p au plus pour l'écran, 15 i/s).";

  let { onvoicesettings }: Props = $props();

  let layers = $state<LayerStats[]>([]);
  let capture = $state<NativeShareStats | null>(null);

  const transport = $derived($app.voice.transport);
  const allowed = $derived($app.voice.canStream);
  const videoReady = $derived($app.voice.videoReady);
  const singleLayer = $derived(relayedBroadcast($app.voice));
  const relayedCount = $derived($app.voice.relayPeers.length);
  const sampling = $derived($app.screenSharing && videoReady);
  const quality = $derived($app.voice.quality);
  const input = $derived(voiceInput($app));
  const modeLabel = $derived(
    $app.voice.mode === "sfu" ? "relais SFU chiffré (DTLS-SRTP)" : "pair-à-pair",
  );
  const inputLabel = $derived(
    `${PROFILE_LABELS[input.profile]} · ${input.pushToTalk ? "appuyer pour parler" : input.gate ? "détection de la voix" : "micro ouvert"}`,
  );

  function formatMs(value: number | null): string {
    return value === null ? "—" : `${Math.round(value)} ms`;
  }

  function formatPercent(value: number | null): string {
    return value === null ? "—" : `${value.toFixed(1)} %`;
  }

  function profileLabel(profile: ShareProfile): string {
    const height = profile.slice(0, profile.indexOf("p"));
    const mbps = profileCeilingKbps(profile) / 1000;
    return `${height}p · ${profileFrameRate(profile)} i/s (jusqu'à ${mbps.toLocaleString("fr-FR")} Mbit/s)`;
  }

  function captureLabel(profile: ShareProfile): string {
    return `Capture en ${profile.slice(0, profile.indexOf("p"))}p · ${profileFrameRate(profile)} i/s`;
  }

  function pickProfile(value: ShareProfile): void {
    void changeShareProfile(SHARE_PROFILES.includes(value) ? value : "720p30");
  }

  function describeLayer(layer: LayerStats): string {
    const size = layer.width !== null && layer.height !== null ? `${layer.width}×${layer.height}` : "—";
    const fps = layer.fps === null ? "—" : `${Math.round(layer.fps)} i/s`;
    const kbps = layer.kbps === null ? "—" : `${layer.kbps} kbit/s`;
    return `${layer.rid ?? "flux unique"} : ${size} · ${fps} · ${kbps}`;
  }

  function describeCapture(stats: NativeShareStats): string {
    const native = stats.native;
    const page = `copie ${stats.page.decode.mean_ms.toFixed(2)} ms`;
    if (native === null) {
      return `${Math.round(stats.page.receivedFps)} i/s reçues · ${page}`;
    }
    const ms = (value: number): string => `${value.toFixed(2)} ms`;
    return [
      `${native.backend.toUpperCase()} ${native.width}×${native.height}`,
      `${Math.round(stats.page.receivedFps)} i/s`,
      `acquisition ${ms(native.acquire.mean_ms)}`,
      `conversion ${ms(native.convert.mean_ms)}`,
      `envoi ${ms(native.send.mean_ms)}`,
      page,
    ].join(" · ");
  }

  $effect(() => {
    if (!sampling) {
      layers = [];
      capture = null;
      return;
    }
    const timer = setInterval(() => {
      void broadcastStats("screen").then((value) => (layers = value));
      void nativeCaptureStats().then((value) => (capture = value));
    }, 1000);
    return () => clearInterval(timer);
  });
</script>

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
<div class="quality" data-testid="voice-quality" data-level={quality?.level ?? "unknown"}>
  <span class="ui-pip {quality?.level ?? 'unknown'}" aria-hidden="true"></span>
  {#if quality}
    <span>Réseau {QUALITY_LABELS[quality.level]}</span>
    <span class="metrics">
      ping {formatMs(quality.rttMs)} · perte {formatPercent(quality.lossPercent)} · gigue {formatMs(quality.jitterMs)}
    </span>
  {:else}
    <span class="metrics">Mesure du réseau…</span>
  {/if}
</div>
<button type="button" class="link-button" data-testid="open-voice-settings" onclick={() => onvoicesettings?.()}>
  Profil d'entrée : {inputLabel}
</button>
<div class="share" data-testid="share-panel">
  {#if !allowed}
    <p class="hint" data-testid="share-forbidden">
      Vous n'avez pas la permission de diffuser de la vidéo dans ce salon.
    </p>
  {:else if !videoReady}
    <p class="hint">La vidéo n'est pas disponible sur cette connexion pour l'instant.</p>
  {:else if singleLayer}
    <p class="hint" data-testid="share-single-layer">{SINGLE_LAYER_HINT}</p>
  {/if}
  <label class="profile">
    Qualité d'envoi
    <RcordSelect
      testid="share-profile"
      value={$app.shareProfile}
      options={SHARE_PROFILES.map((profile) => ({
        value: profile,
        label: singleLayer ? captureLabel(profile) : profileLabel(profile),
      }))}
      onchange={pickProfile}
    />
  </label>
  {#if capture !== null}
    <p class="row">
      <span class="key">Capture native</span>
      <span
        class="value"
        data-testid="native-capture-stats"
        data-backend={capture.native?.backend ?? ""}
        data-fps={capture.page.receivedFps.toFixed(1)}
        data-written={capture.page.written}
        data-skipped={capture.page.skipped}
        data-sent={capture.native?.sent ?? 0}
        data-acquire-ms={capture.native?.acquire.mean_ms.toFixed(3) ?? ""}
        data-convert-ms={capture.native?.convert.mean_ms.toFixed(3) ?? ""}
        data-send-ms={capture.native?.send.mean_ms.toFixed(3) ?? ""}
        data-copy-ms={capture.page.decode.mean_ms.toFixed(3)}
        data-interval-ms={capture.native?.interval.mean_ms.toFixed(3) ?? ""}
      >
        {describeCapture(capture)}
      </span>
    </p>
  {/if}
  {#if layers.length > 0}
    <ul class="layers" data-testid="share-layers">
      {#each layers as layer (layer.rid ?? "unique")}
        <li data-rid={layer.rid ?? ""} class:idle={!layer.active}>{describeLayer(layer)}</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .row {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
  }
  .key {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .value {
    color: var(--text-normal);
  }
  .quality {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    color: var(--text-normal);
  }
  .metrics {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .ui-pip {
    width: 0.5rem;
    height: 0.5rem;
  }
  .ui-pip.good {
    background-color: var(--status-online);
  }
  .ui-pip.fair {
    background-color: var(--status-idle);
  }
  .ui-pip.poor {
    background-color: var(--status-dnd);
  }
  .link-button {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background-color: transparent;
    color: var(--text-link);
    font-size: 0.75rem;
    text-align: left;
    cursor: pointer;
  }
  .link-button:hover {
    text-decoration: underline;
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .share {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .profile {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-weight: 600;
  }
  .layers {
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--text-faint);
    font-family: var(--font-mono);
    font-size: 0.625rem;
  }
  .layers .idle {
    text-decoration: line-through;
  }
</style>
