<script lang="ts">
  import { dismissable } from "../lib/dismiss";
  import { keyLabel } from "../lib/pushToTalk";
  import {
    app,
    broadcastStats,
    changeShareProfile,
    disconnectVoice,
    dmTitle,
    endCamera,
    endScreenShare,
    startCamera,
    startScreenShare,
    toggleDeafen,
    toggleMute,
  } from "../lib/store";
  import { relayedBroadcast, voiceJoining } from "../lib/voiceDock";
  import { SHARE_PROFILES, profileCeilingKbps, profileFrameRate } from "../lib/webrtc";
  import type { LayerStats, PeerStatus, QualityLevel, ShareProfile, VoiceTransport } from "../lib/webrtc";
  import AudioDevices from "./AudioDevices.svelte";
  import Icon from "./Icon.svelte";
  import Soundboard from "./Soundboard.svelte";
  import VoiceParticipants from "./VoiceParticipants.svelte";

  type Props = { onvoicesettings?: () => void; roster?: boolean; compact?: boolean };

  type Tone = "ok" | "pending" | "bad";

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
  function profileLabel(profile: ShareProfile): string {
    const height = profile.slice(0, profile.indexOf("p"));
    const mbps = profileCeilingKbps(profile) / 1000;
    return `${height}p · ${profileFrameRate(profile)} i/s (jusqu'à ${mbps.toLocaleString("fr-FR")} Mbit/s)`;
  }

  function captureLabel(profile: ShareProfile): string {
    return `Capture en ${profile.slice(0, profile.indexOf("p"))}p · ${profileFrameRate(profile)} i/s`;
  }
  const RELAY_HINT = "La connexion directe a échoué : le son passe par le serveur";
  const ROUTE_LABELS: Record<VoiceTransport, string> = {
    pending: "recherche d'un chemin…",
    direct: "liaison directe",
    relay: "relais du serveur",
  };
  const SINGLE_LAYER_HINT =
    "Votre vidéo passe par le serveur : une seule qualité est envoyée (720p au plus pour l'écran, 15 i/s).";

  let { onvoicesettings, roster = false, compact = false }: Props = $props();

  let panelOpen = $state(false);
  let devicesOpen = $state(false);
  let soundsOpen = $state(false);
  let starting = $state(false);
  let switching = $state(false);
  let layers = $state<LayerStats[]>([]);
  let screenVideo = $state<HTMLVideoElement | undefined>(undefined);
  let cameraVideo = $state<HTMLVideoElement | undefined>(undefined);
  let panelToggle = $state<HTMLButtonElement | null>(null);

  const connected = $derived($app.voice.connected);
  const transport = $derived($app.voice.transport);
  const allowed = $derived($app.voice.canStream);
  const videoReady = $derived(connected && $app.voice.videoReady);
  const singleLayer = $derived(relayedBroadcast($app.voice));
  const relayedCount = $derived(connected ? $app.voice.relayPeers.length : 0);
  const sampling = $derived(!compact && $app.screenSharing && videoReady);
  const quality = $derived($app.voice.quality);
  const pushToTalk = $derived($app.settings.ui.ptt_enabled);
  const pttKey = $derived(keyLabel($app.settings.ui.ptt_key));
  const pttHeld = $derived($app.voice.pttHeld);
  const sending = $derived($app.voice.sending);
  const pttBlocked = $derived($app.voice.muted || $app.voice.deafened || $app.voice.serverMuted);
  const screenStream = $derived($app.localVideo.screen);
  const cameraStream = $derived($app.localVideo.camera);
  const modeLabel = $derived(
    $app.voice.mode === "sfu" ? "relais SFU chiffré (DTLS-SRTP)" : "pair-à-pair",
  );
  const shownChannelId = $derived(
    connected ? $app.voice.channelId : ($voiceJoining ?? $app.voiceChannelId),
  );
  const call = $derived($app.dms.find((entry) => entry.id === shownChannelId) ?? null);
  const place = $derived.by((): { channel: string | null; guild: string | null } => {
    const id = shownChannelId;
    if (call !== null) {
      return { channel: dmTitle($app, call), guild: "Appel privé" };
    }
    const local = $app.channels.find((entry) => entry.id === id);
    const indexed = $app.channelIndex.find((entry) => entry.id === id);
    const guildId = $app.voice.guildId ?? local?.guild_id ?? indexed?.guild_id ?? null;
    return {
      channel: local?.name ?? indexed?.name ?? null,
      guild: $app.guilds.find((entry) => entry.id === guildId)?.name ?? null,
    };
  });
  const status = $derived.by((): { label: string; tone: Tone } => {
    if (!connected || transport === "pending") {
      return { label: "Connexion…", tone: "pending" };
    }
    if (transport !== "relay" && $app.voice.mode === "sfu") {
      if ($app.voice.link === "failed") {
        return { label: "Liaison interrompue", tone: "bad" };
      }
      if ($app.voice.link === "connecting") {
        return { label: "Connexion…", tone: "pending" };
      }
    }
    return { label: "Voix connectée", tone: "ok" };
  });
  const streamBlocker = $derived(
    !allowed
      ? "Vous n'avez pas la permission de diffuser de la vidéo dans ce salon."
      : !videoReady
        ? "La vidéo n'est pas disponible sur cette connexion pour l'instant."
        : null,
  );

  function formatMs(value: number | null): string {
    return value === null ? "—" : `${Math.round(value)} ms`;
  }

  function formatPercent(value: number | null): string {
    return value === null ? "—" : `${value.toFixed(1)} %`;
  }

  async function share(): Promise<void> {
    if (starting) {
      return;
    }
    starting = true;
    await startScreenShare($app.shareProfile);
    starting = false;
  }

  async function toggleCamera(): Promise<void> {
    if (switching) {
      return;
    }
    switching = true;
    if ($app.cameraOn) {
      await endCamera(true);
    } else {
      await startCamera();
    }
    switching = false;
  }

  function pickProfile(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value as ShareProfile;
    void changeShareProfile(SHARE_PROFILES.includes(value) ? value : "720p30");
  }

  function describeLayer(layer: LayerStats): string {
    const size = layer.width !== null && layer.height !== null ? `${layer.width}×${layer.height}` : "—";
    const fps = layer.fps === null ? "—" : `${Math.round(layer.fps)} i/s`;
    const kbps = layer.kbps === null ? "—" : `${layer.kbps} kbit/s`;
    return `${layer.rid ?? "flux unique"} : ${size} · ${fps} · ${kbps}`;
  }

  function closePanel(): void {
    panelOpen = false;
    panelToggle?.focus();
  }

  $effect(() => {
    if (screenVideo && screenVideo.srcObject !== screenStream) {
      screenVideo.srcObject = screenStream;
    }
  });

  $effect(() => {
    if (cameraVideo && cameraVideo.srcObject !== cameraStream) {
      cameraVideo.srcObject = cameraStream;
    }
  });

  $effect(() => {
    if (!sampling) {
      layers = [];
      return;
    }
    const timer = setInterval(() => {
      void broadcastStats("screen").then((value) => (layers = value));
    }, 1000);
    return () => clearInterval(timer);
  });
</script>

<section
  class="voice"
  class:compact
  aria-label={call === null ? "Salon vocal en cours" : "Appel en cours"}
  data-testid={compact ? "call-controls" : undefined}
>
  {#if !compact}
  <div class="summary">
    <span class="beacon {status.tone}" aria-hidden="true">
      <Icon name="radio" size={18} />
    </span>
    <div class="where">
      <p class="state {status.tone}">{status.label}</p>
      <p class="place" title={place.guild ?? undefined}>
        {place.channel ?? (call === null ? "Salon vocal" : "Appel")}{place.guild ? ` · ${place.guild}` : ""}
      </p>
    </div>
    <button
      type="button"
      class="icon-button gauge"
      aria-expanded={panelOpen && connected}
      aria-controls="voice-panel"
      aria-label={quality
        ? `Détails de la voix, réseau ${QUALITY_LABELS[quality.level]}, ping ${formatMs(quality.rttMs)}`
        : "Détails de la voix"}
      title="Détails de la connexion"
      disabled={!connected}
      bind:this={panelToggle}
      onclick={() => (panelOpen = !panelOpen)}
    >
      <span class="bars {quality?.level ?? 'unknown'}"><Icon name="signal" size={16} /></span>
      {#if quality && quality.rttMs !== null}
        <span class="ping">{formatMs(quality.rttMs)}</span>
      {/if}
      <Icon name={panelOpen && connected ? "chevron-up" : "chevron-down"} size={14} />
    </button>
  </div>

  {#if connected && transport === "relay"}
    <p class="note relay" title={RELAY_HINT} data-testid="voice-relay">
      <Icon name="server" size={14} />
      <span>Relais serveur</span>
    </p>
  {/if}
  {#if connected && !$app.voice.microphone}
    <p class="hint">Aucun microphone disponible : écoute seule.</p>
  {/if}
  {#if $app.voice.serverMuted}
    <p class="note alert" data-testid="self-server-mute">Rendu muet par un modérateur</p>
  {/if}
  {#if $app.voice.serverDeafened}
    <p class="note alert" data-testid="self-server-deaf">Mis en sourdine par un modérateur</p>
  {/if}
  {#if connected && pushToTalk && $app.voice.microphone}
    <div class="ptt" class:held={pttHeld && !pttBlocked} data-testid="ptt-indicator" data-held={pttHeld}>
      <span class="ptt-dot" aria-hidden="true"></span>
      <span>
        {#if pttBlocked}
          Appuyer pour parler : micro coupé
        {:else if pttHeld}
          Micro ouvert : vous pouvez parler
        {:else}
          Appuyez sur {pttKey} pour parler
        {/if}
      </span>
    </div>
  {/if}
  {#if connected && !pushToTalk && $app.voice.microphone}
    <div
      class="ptt"
      class:held={sending && !pttBlocked}
      data-testid="vad-indicator"
      data-sending={sending}
      title="Détection de la voix : le micro n'émet que lorsque vous parlez"
    >
      <span class="ptt-dot" aria-hidden="true"></span>
      <span>
        {#if pttBlocked}
          Détection de la voix : micro coupé
        {:else if sending}
          Voix détectée : émission en cours
        {:else}
          Détection de la voix : en attente
        {/if}
      </span>
    </div>
  {/if}
  {/if}

  <div class="controls">
    <button
      type="button"
      class="icon-button tonal"
      class:warn={$app.voice.muted}
      aria-pressed={$app.voice.muted}
      title={$app.voice.muted ? "Réactiver le micro" : "Couper le micro"}
      disabled={!connected || !$app.voice.microphone || $app.voice.serverMuted}
      onclick={toggleMute}
    >
      <Icon name={$app.voice.muted ? "mic-off" : "mic"} size={18} />
      <span class="sr-only">{$app.voice.muted ? "Réactiver le micro" : "Couper le micro"}</span>
    </button>
    <button
      type="button"
      class="icon-button tonal"
      class:warn={$app.voice.deafened}
      aria-pressed={$app.voice.deafened}
      title={$app.voice.deafened ? "Réactiver le son" : "Sourdine"}
      disabled={!connected}
      onclick={toggleDeafen}
    >
      <Icon name={$app.voice.deafened ? "headphones-off" : "headphones"} size={18} />
      <span class="sr-only">{$app.voice.deafened ? "Réactiver le son" : "Sourdine"}</span>
    </button>
    {#if $app.screenSharing}
      <button
        type="button"
        class="icon-button live"
        title="Arrêter le partage"
        data-testid="share-stop"
        onclick={() => void endScreenShare(true)}
      >
        <Icon name="screen-share" size={18} />
        <span class="sr-only">Arrêter le partage</span>
      </button>
    {:else}
      <button
        type="button"
        class="icon-button tonal"
        title={streamBlocker ?? "Partager l'écran"}
        data-testid="share-start"
        disabled={!connected || !allowed || !videoReady || starting}
        onclick={() => void share()}
      >
        <Icon name="screen-share" size={18} />
        <span class="sr-only">Partager l'écran</span>
      </button>
    {/if}
    <button
      type="button"
      class="icon-button"
      class:tonal={!$app.cameraOn}
      class:live={$app.cameraOn}
      title={$app.cameraOn ? "Couper la caméra" : (streamBlocker ?? "Activer la caméra")}
      data-testid="camera-toggle"
      aria-pressed={$app.cameraOn}
      disabled={!connected || ((!allowed || !videoReady) && !$app.cameraOn) || switching}
      onclick={() => void toggleCamera()}
    >
      <Icon name="camera" size={18} />
      <span class="sr-only">{$app.cameraOn ? "Couper la caméra" : "Activer la caméra"}</span>
    </button>
    <button
      type="button"
      class="icon-button"
      class:tonal={!soundsOpen}
      class:live={soundsOpen}
      title="Soundboard"
      data-testid="soundboard-toggle"
      aria-expanded={soundsOpen}
      disabled={!connected}
      onclick={() => (soundsOpen = !soundsOpen)}
    >
      <Icon name="music" size={18} />
      <span class="sr-only">{soundsOpen ? "Fermer le soundboard" : "Soundboard"}</span>
    </button>
    {#if !compact}
      <button
        type="button"
        class="icon-button tonal"
        title="Réglages audio"
        aria-expanded={devicesOpen}
        onclick={() => (devicesOpen = !devicesOpen)}
      >
        <Icon name="sliders" size={18} />
        <span class="sr-only">{devicesOpen ? "Masquer les réglages audio" : "Réglages audio"}</span>
      </button>
    {/if}
    <button
      type="button"
      class="icon-button danger"
      title={call === null ? "Quitter le salon vocal" : "Quitter l'appel"}
      data-testid={compact ? "call-hangup" : undefined}
      onclick={disconnectVoice}
    >
      <Icon name="phone-off" size={18} />
      <span class="sr-only">{call === null ? "Quitter" : "Quitter l'appel"}</span>
    </button>
  </div>

  {#if soundsOpen && connected}
    <Soundboard guildId={$app.voice.guildId} />
  {/if}

  {#if !compact}

  {#if $app.screenSharing || $app.cameraOn}
    <div class="previews">
      {#if $app.screenSharing}
        <figure class="preview">
          <span class="frame">
            <video bind:this={screenVideo} data-testid="local-screen" autoplay muted playsinline></video>
            <span class="ui-badge live">LIVE</span>
          </span>
          <figcaption data-testid="local-screen-audio" data-audio={$app.screenAudio}>
            Votre écran{$app.screenAudio ? " · avec le son" : ""}
          </figcaption>
        </figure>
      {/if}
      {#if $app.cameraOn}
        <figure class="preview">
          <span class="frame">
            <video bind:this={cameraVideo} data-testid="local-camera" autoplay muted playsinline></video>
          </span>
          <figcaption>Votre caméra</figcaption>
        </figure>
      {/if}
    </div>
  {/if}

  {#if devicesOpen}
    <AudioDevices />
  {/if}

  {#if roster && connected && $app.voice.channelId !== null}
    <div class="roster">
      <p class="ui-label">Dans le salon</p>
      <VoiceParticipants channelId={$app.voice.channelId} />
    </div>
  {/if}

  <div
    class="panel"
    id="voice-panel"
    hidden={!panelOpen || !connected}
    use:dismissable={{ active: panelOpen && connected, onclose: closePanel, anchors: () => [panelToggle] }}
  >
    {#if connected}
      <p class="row">
        <span class="key">Transport</span>
        <span class="value" data-testid="voice-mode">
          {modeLabel}{$app.voice.mode === "sfu" && $app.voice.link
            ? ` · ${LINK_LABELS[$app.voice.link]}`
            : ""}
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
            ping {formatMs(quality.rttMs)} · perte {formatPercent(quality.lossPercent)} · gigue {formatMs(
              quality.jitterMs,
            )}
          </span>
        {:else}
          <span class="metrics">Mesure du réseau…</span>
        {/if}
      </div>
      <button type="button" class="link-button" data-testid="open-voice-settings" onclick={() => onvoicesettings?.()}>
        Mode d'entrée : {pushToTalk ? "appuyer pour parler" : "détection de la voix"}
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
          <select class="ui-field" data-testid="share-profile" value={$app.shareProfile} onchange={pickProfile}>
            {#each SHARE_PROFILES as profile (profile)}
              <option value={profile}>{singleLayer ? captureLabel(profile) : profileLabel(profile)}</option>
            {/each}
          </select>
        </label>
        {#if layers.length > 0}
          <ul class="layers" data-testid="share-layers">
            {#each layers as layer (layer.rid ?? "unique")}
              <li data-rid={layer.rid ?? ""} class:idle={!layer.active}>{describeLayer(layer)}</li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </div>
  {/if}
</section>

<style>
  .voice {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 10px;
  }
  .voice.compact {
    padding: 0;
  }
  .summary {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .beacon {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background-color: var(--bg-success-soft);
    color: var(--text-success);
  }
  .beacon.ok {
    animation: beacon 2.4s var(--ease) infinite;
  }
  .beacon.pending {
    background-color: var(--bg-warning-soft);
    color: var(--text-warning);
  }
  .beacon.bad {
    background-color: var(--bg-danger-soft);
    color: var(--text-danger);
  }
  .where {
    flex: 1;
    min-width: 0;
  }
  .state,
  .place {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state {
    color: var(--text-success);
    font-size: 0.8125rem;
    font-weight: 700;
    line-height: 1.3;
  }
  .state.pending {
    color: var(--text-warning);
  }
  .state.bad {
    color: var(--text-danger);
  }
  .place {
    color: var(--text-faint);
    font-size: 0.6875rem;
    line-height: 1.35;
  }
  .gauge {
    gap: 4px;
    width: auto;
    padding: 0 6px;
    font-size: 0.6875rem;
    font-weight: 600;
  }
  .bars {
    display: flex;
    color: var(--text-faint);
  }
  .bars.good {
    color: var(--text-success);
  }
  .bars.fair {
    color: var(--text-warning);
  }
  .bars.poor {
    color: var(--text-danger);
  }
  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 4px 8px;
    border-radius: var(--radius-sm);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .note.relay {
    background-color: var(--bg-warning-soft);
    color: var(--text-warning);
  }
  .note.alert {
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .ptt {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-sm);
    color: var(--text-muted);
    font-size: 0.75rem;
    transition:
      border-color var(--transition),
      color var(--transition);
  }
  .ptt.held {
    border-color: var(--emerald);
    color: var(--text-strong);
  }
  .ptt-dot {
    flex: none;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background-color: var(--status-offline);
    transition:
      background-color var(--transition),
      box-shadow var(--transition);
  }
  .ptt.held .ptt-dot {
    background-color: var(--emerald);
    box-shadow: 0 0 0 3px var(--glow-emerald);
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .controls .icon-button {
    flex: 1;
    height: 2.125rem;
  }
  .previews {
    display: flex;
    gap: 6px;
  }
  .preview {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    margin: 0;
  }
  .frame {
    position: relative;
    display: block;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--media-bg);
    aspect-ratio: 16 / 9;
  }
  .frame video {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .frame .ui-badge {
    position: absolute;
    top: 4px;
    left: 4px;
  }
  figcaption {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .roster {
    max-height: 9rem;
    overflow-y: auto;
  }
  .roster :global(.participants) {
    padding-left: 0;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
    font-size: 0.75rem;
  }
  .panel[hidden] {
    display: none;
  }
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
  @keyframes beacon {
    0% {
      box-shadow: 0 0 0 0 var(--glow-emerald);
    }
    70%,
    100% {
      box-shadow: 0 0 0 6px transparent;
    }
  }
</style>
