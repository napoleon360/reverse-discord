<script lang="ts">
  import { dismissable } from "../lib/dismiss";
  import { screenPicker, whiteboardPanel } from "../lib/panels";
  import { openWatch, watchEvent, watchPanelOpen } from "../lib/watchTogether";
  import { DESKTOP } from "../lib/platform";
  import { keyLabel } from "../lib/pushToTalk";
  import {
    app,
    disconnectVoice,
    dmTitle,
    endCamera,
    endScreenShare,
    startCamera,
    toggleDeafen,
    toggleMute,
    voiceInput,
  } from "../lib/store";
  import { onStage, openStage, stageOpen, voiceJoining } from "../lib/voiceDock";
  import { canPrioritySpeak, togglePrioritySpeaking } from "../lib/voicePriority";
  import type { QualityLevel } from "../lib/webrtc";
  import Icon from "./Icon.svelte";
  import VoiceParticipants from "./VoiceParticipants.svelte";

  type Props = { onvoicesettings?: () => void; roster?: boolean; compact?: boolean };

  type Tone = "ok" | "pending" | "bad";

  const QUALITY_LABELS: Record<QualityLevel, string> = {
    good: "bonne",
    fair: "moyenne",
    poor: "mauvaise",
  };
  const RELAY_HINT = "La connexion directe a échoué : le son passe par le serveur";

  const loadDetails = () => import("./VoiceDetails.svelte");
  const loadSounds = () => import("./Soundboard.svelte");
  const loadReplay = () => import("./ReplayPanel.svelte");
  const loadWatch = () => import("./WatchTogether.svelte");

  let { onvoicesettings, roster = false, compact = false }: Props = $props();

  let panelOpen = $state(false);
  let soundsOpen = $state(false);
  let replayOpen = $state(false);
  let switching = $state(false);
  let screenVideo = $state<HTMLVideoElement | undefined>(undefined);
  let cameraVideo = $state<HTMLVideoElement | undefined>(undefined);
  let panelToggle = $state<HTMLButtonElement | null>(null);

  const connected = $derived($app.voice.connected);
  const transport = $derived($app.voice.transport);
  const allowed = $derived($app.voice.canStream);
  const videoReady = $derived(connected && $app.voice.videoReady);
  const quality = $derived($app.voice.quality);
  const input = $derived(voiceInput($app));
  const pttKey = $derived(keyLabel($app.settings.ui.ptt_key));
  const pttHeld = $derived($app.voice.pttHeld);
  const sending = $derived($app.voice.sending);
  const pttBlocked = $derived($app.voice.muted || $app.voice.deafened || $app.voice.serverMuted);
  const prioritized = $derived($app.user !== null && $app.voiceStates[$app.user.id]?.priority === true);
  const mayPrioritize = $derived(prioritized || canPrioritySpeak($app));
  const screenStream = $derived($app.localVideo.screen);
  const cameraStream = $derived($app.localVideo.camera);
  const staged = $derived(onStage($app) && $stageOpen);
  const replayHolders = $derived(
    connected
      ? Object.values($app.voiceStates).filter(
          (presence) => presence.channelId === $app.voice.channelId && presence.allowReplay === true,
        ).length
      : 0,
  );
  const shownChannelId = $derived(
    connected ? $app.voice.channelId : ($voiceJoining ?? $app.voiceChannelId),
  );
  const call = $derived($app.dms.find((entry) => entry.id === shownChannelId) ?? null);
  const watching = $derived(connected && $watchEvent?.state != null);

  function toggleWatch(): void {
    if ($watchPanelOpen) {
      watchPanelOpen.set(false);
    } else {
      openWatch();
    }
  }

  function openBoard(): void {
    const channelId = $app.voice.channelId;
    if (!connected || channelId === null) {
      return;
    }
    whiteboardPanel.set({
      channelId,
      dmId: call === null ? null : channelId,
      guildId: call === null ? $app.voice.guildId : null,
      title: place.channel ?? "Tableau blanc",
    });
  }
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
  const detailsLabel = $derived(
    quality
      ? `Détails de la voix, réseau ${QUALITY_LABELS[quality.level]}${quality.rttMs === null ? "" : `, ping ${Math.round(quality.rttMs)} ms`}`
      : "Détails de la voix",
  );

  function share(): void {
    screenPicker.set(DESKTOP ? "native" : "web");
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
</script>

{#snippet shareButton(pill: boolean)}
  {#if $app.screenSharing}
    <button
      type="button"
      class={pill ? "pill live" : "icon-button live"}
      aria-pressed={pill ? true : undefined}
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
      class={pill ? "pill" : "icon-button tonal"}
      aria-pressed={pill ? false : undefined}
      title={streamBlocker ?? "Partager l'écran"}
      data-testid="share-start"
      disabled={!connected || !allowed || !videoReady || $screenPicker !== null}
      onclick={share}
    >
      <Icon name="screen-share" size={18} />
      <span class="sr-only">Partager l'écran</span>
    </button>
  {/if}
{/snippet}

{#snippet cameraButton(pill: boolean)}
  <button
    type="button"
    class={pill ? "pill" : "icon-button"}
    class:tonal={!pill && !$app.cameraOn}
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
{/snippet}

{#snippet soundButton(pill: boolean)}
  <button
    type="button"
    class={pill ? "pill" : "icon-button"}
    class:tonal={!pill && !soundsOpen}
    class:live={soundsOpen}
    title="Soundboard"
    data-testid="soundboard-toggle"
    aria-pressed={pill ? soundsOpen : undefined}
    aria-expanded={soundsOpen}
    disabled={!connected}
    onclick={() => (soundsOpen = !soundsOpen)}
  >
    <Icon name="music" size={18} />
    <span class="sr-only">{soundsOpen ? "Fermer le soundboard" : "Soundboard"}</span>
  </button>
{/snippet}

{#snippet sounds()}
  {#await loadSounds() then loaded}
    {@const Soundboard = loaded.default}
    <Soundboard guildId={$app.voice.guildId} />
  {/await}
{/snippet}

<section
  class="voice"
  class:compact
  aria-label={call === null ? "Salon vocal en cours" : "Appel en cours"}
  data-testid={compact ? "call-controls" : "voice-dock"}
>
  {#if connected && $app.whisper.targets.length > 0}
    {#await import("./WhisperBanner.svelte") then loaded}
      {@const WhisperBanner = loaded.default}
      <WhisperBanner />
    {/await}
  {/if}
  {#if compact}

    <div class="controls">
      <button
        type="button"
        class="icon-button tonal"
        class:warn={$app.voice.muted}
        class:server-cut={$app.voice.serverMuted}
        data-testid="dock-mic"
        aria-pressed={$app.voice.muted}
        title={$app.voice.muted ? "Réactiver le micro" : "Couper le micro"}
        disabled={!connected || !$app.voice.microphone || $app.voice.serverMuted}
        onclick={toggleMute}
      >
        <Icon name={$app.voice.muted || $app.voice.serverMuted ? "mic-off" : "mic"} size={18} />
        <span class="sr-only">{$app.voice.muted ? "Réactiver le micro" : "Couper le micro"}</span>
      </button>
      <button
        type="button"
        class="icon-button tonal"
        class:warn={$app.voice.deafened}
        class:server-cut={$app.voice.serverDeafened}
        data-testid="dock-deafen"
        aria-pressed={$app.voice.deafened}
        title={$app.voice.deafened ? "Réactiver le son" : "Sourdine"}
        disabled={!connected}
        onclick={toggleDeafen}
      >
        <Icon name={$app.voice.deafened || $app.voice.serverDeafened ? "headphones-off" : "headphones"} size={18} />
        <span class="sr-only">{$app.voice.deafened ? "Réactiver le son" : "Sourdine"}</span>
      </button>
      {#if mayPrioritize}
        <button
          type="button"
          class="icon-button tonal"
          class:priority={prioritized}
          aria-pressed={prioritized}
          title={prioritized ? "Couper la voix prioritaire" : "Voix prioritaire : baisser les autres quand vous parlez"}
          data-testid="dock-priority-compact"
          disabled={!connected}
          onclick={() => void togglePrioritySpeaking()}
        >
          <Icon name="megaphone" size={18} />
          <span class="sr-only">Voix prioritaire</span>
        </button>
      {/if}
      {@render shareButton(false)}
      {@render cameraButton(false)}
      {@render soundButton(false)}
      <button
        type="button"
        class="icon-button tonal"
        class:priority={$watchPanelOpen}
        aria-pressed={$watchPanelOpen}
        title="Watch Together"
        data-testid="watch-toggle-compact"
        disabled={!connected}
        onclick={toggleWatch}
      >
        <Icon name="play" size={18} />
        <span class="sr-only">Watch Together</span>
      </button>
      <button
        type="button"
        class="icon-button danger"
        title={call === null ? "Quitter le salon vocal" : "Quitter l'appel"}
        data-testid="call-hangup"
        onclick={disconnectVoice}
      >
        <Icon name="phone-off" size={18} />
        <span class="sr-only">{call === null ? "Quitter" : "Quitter l'appel"}</span>
      </button>
    </div>
    {#if soundsOpen && connected}
      {@render sounds()}
    {/if}
  {:else}
    <div class="summary">
      <span class="beacon {status.tone}" aria-hidden="true">
        <Icon name="signal" size={16} />
      </span>
      <button
        type="button"
        class="where"
        title="Ouvrir la scène"
        data-testid="voice-place"
        disabled={!connected}
        onclick={openStage}
      >
        <span class="state {status.tone}" data-testid="voice-status">{status.label}</span>
        <span class="place">
          {place.channel ?? (call === null ? "Salon vocal" : "Appel")}{place.guild ? ` / ${place.guild}` : ""}
        </span>
      </button>
      {#if mayPrioritize}
        <button
          type="button"
          class="icon-button"
          class:priority={prioritized}
          aria-pressed={prioritized}
          title={prioritized ? "Couper la voix prioritaire" : "Voix prioritaire : baisser les autres quand vous parlez"}
          data-testid="dock-priority"
          disabled={!connected}
          onclick={() => void togglePrioritySpeaking()}
        >
          <Icon name="megaphone" size={18} />
          <span class="sr-only">Voix prioritaire</span>
        </button>
      {/if}
      <button
        type="button"
        class="icon-button details {quality?.level ?? 'unknown'}"
        aria-expanded={panelOpen && connected}
        aria-controls="voice-panel"
        aria-label={detailsLabel}
        title="Isolation vocale et détails de la connexion"
        data-testid="voice-details-toggle"
        disabled={!connected}
        bind:this={panelToggle}
        onclick={() => (panelOpen = !panelOpen)}
      >
        <Icon name="waveform" size={18} />
      </button>
      <button
        type="button"
        class="icon-button danger hangup"
        title={call === null ? "Quitter le salon vocal" : "Quitter l'appel"}
        data-testid="voice-hangup"
        onclick={disconnectVoice}
      >
        <Icon name="phone-off" size={18} />
        <span class="sr-only">{call === null ? "Quitter le salon vocal" : "Quitter l'appel"}</span>
      </button>
    </div>

    {#if connected && transport === "relay"}
      <p class="note relay" title={RELAY_HINT} data-testid="voice-relay">
        <Icon name="server" size={14} />
        <span>Relais serveur</span>
      </p>
    {/if}
    {#if replayHolders > 0}
      <button
        type="button"
        class="note replay"
        title="Au moins un participant garde les 30 dernières secondes de la voix de ceux qui l'ont accepté, sur son appareil"
        data-testid="replay-badge"
        data-holders={replayHolders}
        onclick={() => (replayOpen = true)}
      >
        <Icon name="replay" size={14} />
        <span>Replay actif</span>
      </button>
    {/if}
    {#if watching}
      <button
        type="button"
        class="note replay"
        title="Une vidéo YouTube est regardée ensemble dans ce salon"
        data-testid="watch-badge"
        onclick={openWatch}
      >
        <Icon name="play" size={14} />
        <span>Watch Together en cours</span>
      </button>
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
    {#if connected && input.pushToTalk && $app.voice.microphone}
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
    {#if connected && input.gate && $app.voice.microphone}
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

    <div class="pills" role="group" aria-label="Actions de l'appel" data-testid="voice-pills">
      {@render cameraButton(true)}
      {@render shareButton(true)}
      <button
        type="button"
        class="pill"
        class:live={staged}
        aria-pressed={staged}
        title={staged ? "Replier la scène" : "Ouvrir la scène"}
        data-testid="stage-toggle"
        disabled={!connected}
        onclick={openStage}
      >
        <Icon name="layout" size={18} />
        <span class="sr-only">{staged ? "Replier la scène" : "Ouvrir la scène"}</span>
      </button>
      {@render soundButton(true)}
      <button
        type="button"
        class="pill"
        class:live={replayOpen}
        aria-pressed={replayOpen}
        title="Replay vocal des 30 dernières secondes"
        data-testid="replay-toggle"
        disabled={!connected}
        onclick={() => (replayOpen = !replayOpen)}
      >
        <Icon name="replay" size={18} />
        <span class="sr-only">Replay vocal</span>
      </button>
      <button
        type="button"
        class="pill"
        class:live={$watchPanelOpen}
        aria-pressed={$watchPanelOpen}
        title="Watch Together : regarder YouTube ensemble"
        data-testid="watch-toggle"
        disabled={!connected}
        onclick={toggleWatch}
      >
        <Icon name="play" size={18} />
        <span class="sr-only">Watch Together</span>
      </button>
      <button
        type="button"
        class="pill"
        title="Tableau blanc collaboratif du salon"
        data-testid="dock-whiteboard"
        disabled={!connected}
        onclick={openBoard}
      >
        <Icon name="pencil" size={18} />
        <span class="sr-only">Tableau blanc</span>
      </button>
    </div>
    {#if $watchPanelOpen}
      {#await loadWatch() then loaded}
        {@const WatchTogether = loaded.default}
        <WatchTogether />
      {/await}
    {/if}
    {#if replayOpen && connected && $app.voice.channelId !== null}
      {#await loadReplay() then loaded}
        {@const ReplayPanel = loaded.default}
        <ReplayPanel channelId={$app.voice.channelId} onclose={() => (replayOpen = false)} />
      {/await}
    {/if}

    {#if soundsOpen && connected}
      {@render sounds()}
    {/if}

    {#if $app.screenSharing || $app.cameraOn}
      <div class="previews">
        {#if $app.screenSharing}
          <figure class="preview">
            <span class="frame">
              <video bind:this={screenVideo} data-testid="local-screen" autoplay muted playsinline></video>
              <span class="ui-badge live">EN DIRECT</span>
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
      {#if panelOpen && connected}
        {#await loadDetails() then loaded}
          {@const VoiceDetails = loaded.default}
          <VoiceDetails {onvoicesettings} />
        {/await}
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
    border-radius: var(--radius-md);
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
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    padding: 2px 4px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    text-align: left;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .where:hover:not(:disabled) {
    background-color: var(--bg-hover);
  }
  .where:disabled {
    cursor: default;
  }
  .state,
  .place {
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
  .details,
  .hangup {
    flex: none;
    width: 30px;
    height: 30px;
  }
  .details.good {
    color: var(--text-success);
  }
  .details.fair {
    color: var(--text-warning);
  }
  .details.poor {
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
  .note.replay {
    border: 0;
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
    cursor: pointer;
  }
  .note.alert {
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
  }
  .icon-button.server-cut {
    background-color: var(--bg-danger-soft);
    color: var(--danger);
  }
  .icon-button.priority {
    background-color: var(--accent);
    color: var(--text-on-accent);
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
  .pills {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
  }
  .pill {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 2.125rem;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-pill);
    background-color: var(--bg-hover);
    color: var(--text-normal);
    cursor: pointer;
    transition:
      background-color var(--transition),
      border-color var(--transition),
      color var(--transition);
  }
  .pill:hover:not(:disabled) {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .pill.live {
    border-color: var(--emerald);
    background-color: var(--bg-success-soft);
    color: var(--text-success);
  }
  .pill:disabled {
    opacity: 0.45;
    cursor: default;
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
  @keyframes beacon {
    0% {
      box-shadow: 0 0 0 0 var(--glow-emerald);
    }
    70%,
    100% {
      box-shadow: 0 0 0 6px transparent;
    }
  }
  @media (max-width: 767px) {
    .pill,
    .details,
    .hangup {
      height: 44px;
    }
    .details,
    .hangup {
      width: 44px;
    }
  }
</style>
