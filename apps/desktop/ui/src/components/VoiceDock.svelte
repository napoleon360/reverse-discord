<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { derived } from "svelte/store";
  import type { Id } from "../lib/api";
  import { clipStatus } from "../lib/clipState";
  import { onDispatch, screenPicker } from "../lib/panels";
  import { activityLauncher, channelActivities } from "../lib/activityState";
  import { openWatch, watchEvent, watchPanelOpen } from "../lib/watchTogether";
  import { DESKTOP } from "../lib/platform";
  import { verifyWanted } from "../lib/sealView";
  import { app, dmTitle, toggleDeafen, toggleMute, voiceInput } from "../lib/store";
  import { endCamera, endScreenShare, startCamera } from "../lib/voiceSession";
  import { disconnectVoice } from "../lib/sharedActions";
  import { expandStage, onStage, stageOpen, voiceJoining } from "../lib/voiceDock";
  import { openStage } from "../lib/stageActions";
  import { nextPopover, pingTooltip, placeLabel, pushPing, signalOf, voiceStatus } from "../lib/voicePopover";
  import type { OpenPopover, PingSample, VoicePopover as PopoverState } from "../lib/voicePopover";
  import { tooltip } from "../lib/tooltip";
  import { canPrioritySpeak, togglePrioritySpeaking } from "../lib/prioritySpeaker";
  import type { QualityLevel } from "../lib/webrtc";
  import Icon from "./Icon.svelte";
  import VoicePopover from "./VoicePopover.svelte";

  type Props = { onvoicesettings?: () => void; roster?: boolean; compact?: boolean };

  const TONE_COLORS = { ok: "green", pending: "yellow", bad: "red" } as const;

  const QUALITY_LABELS: Record<QualityLevel, string> = {
    good: "bonne",
    fair: "moyenne",
    poor: "mauvaise",
  };

  const loadDetails = (_turn = 0) => import("./VoiceDetails.svelte");
  const loadAudio = (_turn = 0) => import("./VoiceAudioMenu.svelte");
  const loadCamera = (_turn = 0) => import("./VoiceCameraMenu.svelte");
  const loadShare = (_turn = 0) => import("./VoiceShareMenu.svelte");
  const loadActivities = (_turn = 0) => import("./VoiceActivities.svelte");
  const loadSounds = (_turn = 0) => import("./Soundboard.svelte");
  const loadWatch = () => import("./WatchTogether.svelte");
  const loadWhisper = () => import("./WhisperBanner.svelte");

  let { onvoicesettings, roster = false, compact = false }: Props = $props();

  let active = $state<PopoverState>("none");
  let proofTurn = $state(0);
  let loadTurn = $state(0);
  let soundsOpen = $state(false);
  let cameraOpen = $state(false);
  let switching = $state(false);
  let everReady = $state(false);
  let history = $state<PingSample[]>([]);
  let historyFor: Id | null = null;
  let dock = $state<HTMLElement | null>(null);
  let connectionTrigger = $state<HTMLButtonElement | null>(null);
  let audioTrigger = $state<HTMLButtonElement | null>(null);
  let cameraTrigger = $state<HTMLButtonElement | null>(null);
  let screenTrigger = $state<HTMLButtonElement | null>(null);
  let activitiesTrigger = $state<HTMLButtonElement | null>(null);
  let soundboardTrigger = $state<HTMLButtonElement | null>(null);

  const connected = $derived($app.voice.connected);
  const transport = $derived($app.voice.transport);
  const allowed = $derived($app.voice.canStream);
  const videoReady = $derived(connected && $app.voice.videoReady);
  const quality = $derived($app.voice.quality);
  const voiceChannelId = $derived($app.voice.channelId);
  const input = $derived(voiceInput($app));
  const prioritized = $derived($app.user !== null && $app.voiceStates[$app.user.id]?.priority === true);
  const mayPrioritize = $derived(prioritized || canPrioritySpeak($app));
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
  const place = $derived.by((): { channel: string | null; guild: string | null } => {
    const id = shownChannelId;
    if (call !== null) {
      return { channel: dmTitle($app, call), guild: null };
    }
    const local = $app.channels.find((entry) => entry.id === id);
    const indexed = $app.channelIndex.find((entry) => entry.id === id);
    const guildId = $app.voice.guildId ?? local?.guild_id ?? indexed?.guild_id ?? null;
    return {
      channel: local?.name ?? indexed?.name ?? null,
      guild: $app.guilds.find((entry) => entry.id === guildId)?.name ?? null,
    };
  });
  const placeText = $derived(placeLabel(place.channel, place.guild, call !== null));
  const status = $derived(
    voiceStatus({
      connected,
      reconnecting: everReady,
      transport,
      mode: $app.voice.mode,
      link: $app.voice.link,
    }),
  );
  const signal = $derived(signalOf(status.tone, quality?.level ?? null));
  const pingText = $derived(pingTooltip(status.tone !== "pending" && connected, transport === "relay", quality?.rttMs ?? null));
  const streamBlocker = $derived(
    !allowed
      ? "Vous n'avez pas la permission de diffuser de la vidéo dans ce salon."
      : !videoReady
        ? "La vidéo n'est pas disponible sur cette connexion pour l'instant."
        : null,
  );
  const connectionLabel = $derived(
    `${status.label}${quality ? `, réseau ${QUALITY_LABELS[quality.level]}` : ""}${quality?.rttMs == null ? "" : `, ping ${Math.round(quality.rttMs)} ms`} : détails de la connexion`,
  );
  const whispering = $derived(connected && $app.whisper.targets.length > 0);
  const broadcasting = $derived($app.screenSharing || $app.cameraOn);
  const audioLit = $derived(input.processing.noiseSuppression || input.processing.advancedNoise || input.processing.aiNoise || prioritized);
  const audioAlert = $derived(
    $app.voice.serverMuted ||
      $app.voice.serverDeafened ||
      (connected && (!$app.voice.microphone || $app.voice.ungated === true)),
  );
  const activityRunning = $derived(voiceChannelId !== null && ($channelActivities[voiceChannelId]?.length ?? 0) > 0);
  const activitiesLit = $derived(watching || replayHolders > 0 || $watchPanelOpen || activityRunning);
  const clipping = $derived(connected && $clipStatus?.phase === "recording");
  const clipTitle = $derived(
    `Tampon de clips actif (${$clipStatus?.seconds ?? 0} dernières secondes, sur cet appareil) : enregistrer un clip`,
  );
  const rosterId = $derived(roster && connected ? voiceChannelId : null);
  const shown = $derived<OpenPopover | null>(
    active === "none" || (active !== "connection" && !connected) ? null : active,
  );
  const shareTitle = $derived(
    $app.screenSharing
      ? "Options du partage d'écran"
      : $app.cameraOn
        ? "Vos diffusions : aperçu de la caméra et partage d'écran"
        : (streamBlocker ?? "Partager l'écran"),
  );

  function popoverId(kind: OpenPopover): string {
    return `voice-popover-${kind}`;
  }

  function triggerOf(kind: OpenPopover | null): HTMLButtonElement | null {
    switch (kind) {
      case "connection":
        return connectionTrigger;
      case "audio":
        return audioTrigger;
      case "camera":
        return cameraTrigger;
      case "screen":
        return screenTrigger;
      case "activities":
        return activitiesTrigger;
      case "soundboard":
        return soundboardTrigger;
      default:
        return null;
    }
  }

  function titleOf(kind: OpenPopover): string {
    switch (kind) {
      case "connection":
        return "Connexion vocale";
      case "audio":
        return "Audio et voix";
      case "camera":
        return "Arrière-plan de la caméra";
      case "screen":
        return $app.screenSharing ? "Partage d'écran" : "Vos diffusions";
      case "activities":
        return "Activités";
      case "soundboard":
        return "Soundboard";
    }
  }

  function toggle(kind: OpenPopover): void {
    proofTurn = 0;
    active = nextPopover(active, kind);
  }

  $effect(() => {
    if ($verifyWanted === (compact ? "stage" : "dock")) {
      untrack(() => {
        proofTurn += 1;
        active = "connection";
      });
      verifyWanted.set(null);
    }
  });

  function close(): void {
    const open = active;
    if (open === "none") {
      return;
    }
    const node = document.getElementById(popoverId(open));
    const focused = document.activeElement;
    active = "none";
    if (node !== null && focused instanceof Node && node.contains(focused)) {
      triggerOf(open)?.focus();
    }
  }

  function hangup(): void {
    active = "none";
    disconnectVoice();
  }

  function pressScreen(): void {
    if (broadcasting) {
      toggle("screen");
      return;
    }
    active = "none";
    screenPicker.set(DESKTOP ? "native" : "web");
  }

  function showCall(): void {
    if ($app.watching.length > 0) {
      void expandStage();
    } else if (onStage($app)) {
      stageOpen.set(true);
    } else {
      openStage();
    }
  }

  async function captureClip(): Promise<void> {
    const clips = await import("../lib/clips/control");
    clips.captureClip();
  }

  function openActivities(): void {
    if (voiceChannelId !== null) {
      activityLauncher.set({
        channelId: voiceChannelId,
        guildId: call === null ? $app.voice.guildId : null,
        title: place.channel ?? "Salon vocal",
        voice: true,
      });
    }
  }

  function toggleWatch(): void {
    if ($watchPanelOpen) {
      watchPanelOpen.set(false);
    } else {
      openWatch();
    }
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

  $effect(() => {
    if ($voiceJoining !== null) {
      everReady = false;
    } else if (status.tone === "ok") {
      everReady = true;
    }
  });

  $effect(() => {
    const sample = quality;
    const channelId = voiceChannelId;
    untrack(() => {
      if (channelId !== null && channelId !== historyFor) {
        historyFor = channelId;
        history = [];
      }
      if (sample !== null) {
        history = pushPing(history, sample.rttMs, Date.now());
      }
    });
  });

  $effect(() => {
    if (!DESKTOP || !connected) {
      return;
    }
    let stop: (() => void) | null = null;
    let cancelled = false;
    void Promise.all([import("../lib/osDucking"), import("@tauri-apps/api/core")])
      .then(([ducking, core]) => {
        if (cancelled) {
          return;
        }
        const source = derived(app, (state) => ({
          connected: state.voice.connected,
          channelId: state.voice.channelId,
          self: state.user?.id ?? null,
          sending: state.voice.sending,
          deafened: state.voice.deafened || state.voice.serverDeafened,
          speaking: state.speaking,
          states: state.voiceStates,
        }));
        stop = ducking.holdOsDucking(source, (command, args) => core.invoke(command, args));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      stop?.();
    };
  });

  onMount(() =>
    onDispatch((event, payload) => {
      if (event === "VOICE_STATE_UPDATE" && payload.user_id === $app.user?.id && payload.channel_id == null) {
        active = "none";
      }
    }),
  );
</script>

{#snippet bars()}
  <svg class="bars" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
    <rect x="1.5" y="9.5" width="3" height="5" rx="1" class:lit={signal.bars >= 1} />
    <rect x="6.5" y="5.5" width="3" height="9" rx="1" class:lit={signal.bars >= 2} />
    <rect x="11.5" y="1.5" width="3" height="13" rx="1" class:lit={signal.bars >= 3} />
  </svg>
{/snippet}

{#snippet shareButton()}
  {#if $app.screenSharing}
    <button
      type="button"
      class="icon-button live"
      title="Arrêter le partage"
      data-testid="share-stop"
      onclick={() => void endScreenShare(true)}
    >
      <Icon name="screen-share" size={18} duo />
      <span class="sr-only">Arrêter le partage</span>
    </button>
  {:else}
    <button
      type="button"
      class="icon-button tonal"
      title={streamBlocker ?? "Partager l'écran"}
      data-testid="share-start"
      disabled={!connected || !allowed || !videoReady || $screenPicker !== null}
      onclick={() => screenPicker.set(DESKTOP ? "native" : "web")}
    >
      <Icon name="screen-share" size={18} />
      <span class="sr-only">Partager l'écran</span>
    </button>
  {/if}
{/snippet}

{#if compact}
  <section class="voice compact" aria-label={call === null ? "Commandes du salon vocal" : "Commandes de l'appel"} data-testid="call-controls">
    {#if whispering}
      {#await loadWhisper() then loaded}
        {@const WhisperBanner = loaded.default}
        <WhisperBanner />
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
    {/if}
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
          <Icon name="megaphone" size={18} duo={prioritized} />
          <span class="sr-only">Voix prioritaire</span>
        </button>
      {/if}
      {@render shareButton()}
      {#if clipping}
        <button type="button" class="icon-button live" title={clipTitle} data-testid="clip-indicator-compact" onclick={() => void captureClip()}>
          <Icon name="clip" size={18} />
          <span class="sr-only">{clipTitle}</span>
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
        <Icon name="camera" size={18} duo={$app.cameraOn} />
        <span class="sr-only">{$app.cameraOn ? "Couper la caméra" : "Activer la caméra"}</span>
      </button>
      <button
        type="button"
        class="icon-button"
        class:tonal={!cameraOpen}
        class:live={cameraOpen}
        title="Arrière-plan de la caméra"
        data-testid="camera-menu-toggle"
        aria-expanded={cameraOpen}
        disabled={!connected}
        onclick={() => (cameraOpen = !cameraOpen)}
      >
        <Icon name="image" size={18} />
        <span class="sr-only">Arrière-plan de la caméra</span>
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
        <Icon name="play" size={18} duo={$watchPanelOpen} />
        <span class="sr-only">Watch Together</span>
      </button>
      <button
        type="button"
        class="icon-button tonal"
        class:priority={activityRunning}
        title={activityRunning ? "Activité en cours dans ce salon" : "Lancer une activité"}
        aria-haspopup="dialog"
        data-testid="activity-launcher-compact"
        disabled={!connected}
        onclick={openActivities}
      >
        <Icon name="gamepad" size={18} />
        <span class="sr-only">Activités</span>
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
    {#if cameraOpen && connected}
      <div class="inline-menu" role="group" aria-label="Arrière-plan de la caméra" data-testid="camera-menu-inline">
        {#await loadCamera() then loaded}
          {@const VoiceCameraMenu = loaded.default}
          <VoiceCameraMenu {onvoicesettings} />
        {:catch}
          <span class="sr-only">Module indisponible hors ligne.</span>
        {/await}
      </div>
    {/if}
    {#if soundsOpen && connected}
      {#await loadSounds() then loaded}
        {@const Soundboard = loaded.default}
        <Soundboard guildId={$app.voice.guildId} />
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
    {/if}
  </section>
{:else}
  <section
    class="voice"
    aria-label={call === null ? "Salon vocal en cours" : "Appel en cours"}
    data-testid="voice-dock"
    data-status={status.tone}
    bind:this={dock}
  >
    <div class="head">
      <div class="where">
        <button
          type="button"
          class="status {signal.tone}"
          data-testid="voice-connection-toggle"
          data-bars={signal.bars}
          data-color={TONE_COLORS[signal.tone]}
          aria-haspopup="dialog"
          aria-expanded={active === "connection"}
          aria-controls={popoverId("connection")}
          aria-label={connectionLabel}
          bind:this={connectionTrigger}
          onclick={() => toggle("connection")}
        >
          <span class="signal" use:tooltip={pingText} data-testid="voice-ping-anchor" data-ping={pingText}>
            {@render bars()}
          </span>
          <span class="state" data-testid="voice-status">{status.label}</span>
        </button>
        {#if whispering}
          {#await loadWhisper() then loaded}
            {@const WhisperBanner = loaded.default}
            <WhisperBanner />
          {:catch}
            <span class="sr-only">Module indisponible hors ligne.</span>
          {/await}
        {:else}
          <button
            type="button"
            class="place"
            title={placeText}
            data-testid="voice-place"
            disabled={!connected}
            onclick={showCall}
          >
            {placeText}
          </button>
        {/if}
      </div>
      <div class="tools">
        {#if clipping}
          <button
            type="button"
            class="square clipping"
            title={clipTitle}
            data-testid="clip-indicator"
            onclick={() => void captureClip()}
          >
            <Icon name="clip" size={18} />
            <span class="badge rec" aria-hidden="true"></span>
            <span class="sr-only">{clipTitle}</span>
          </button>
        {/if}
        <button
          type="button"
          class="square"
          class:open={active === "audio"}
          data-testid="voice-audio-toggle"
          data-lit={audioLit}
          aria-haspopup="dialog"
          aria-expanded={active === "audio"}
          aria-controls={popoverId("audio")}
          title="Options audio et suppression du bruit"
          disabled={!connected}
          bind:this={audioTrigger}
          onclick={() => toggle("audio")}
        >
          <Icon name="waveform" size={18} />
          {#if audioAlert}
            <span class="badge alert" aria-hidden="true"></span>
          {:else if audioLit}
            <span class="badge" aria-hidden="true"></span>
          {/if}
          <span class="sr-only">Options audio{audioAlert ? " : attention requise" : ""}</span>
        </button>
        <button
          type="button"
          class="square hangup"
          title="Se déconnecter"
          data-testid="voice-hangup"
          onclick={hangup}
        >
          <Icon name="phone-off" size={18} />
          <span class="sr-only">Se déconnecter</span>
        </button>
      </div>
    </div>

    <div class="grid" role="group" aria-label="Actions de l'appel" data-testid="voice-pills">
      <div class="split">
        <button
          type="button"
          class="tile"
          class:on={$app.cameraOn}
          title={$app.cameraOn ? "Couper la caméra" : (streamBlocker ?? "Activer la caméra")}
          data-testid="camera-toggle"
          aria-pressed={$app.cameraOn}
          disabled={!connected || ((!allowed || !videoReady) && !$app.cameraOn) || switching}
          onclick={() => void toggleCamera()}
        >
          <Icon name="camera" size={18} duo={$app.cameraOn} />
          <span class="sr-only">{$app.cameraOn ? "Couper la caméra" : "Activer la caméra"}</span>
        </button>
        <button
          type="button"
          class="tile chevron"
          class:open={active === "camera"}
          title="Arrière-plan de la caméra"
          data-testid="camera-menu-toggle"
          aria-haspopup="dialog"
          aria-expanded={active === "camera"}
          aria-controls={popoverId("camera")}
          disabled={!connected}
          bind:this={cameraTrigger}
          onclick={() => toggle("camera")}
        >
          <Icon name="chevron-down" size={14} />
          <span class="sr-only">Arrière-plan de la caméra</span>
        </button>
      </div>
      <button
        type="button"
        class="tile"
        class:on={$app.screenSharing}
        class:open={active === "screen"}
        title={shareTitle}
        data-testid={$app.screenSharing ? "share-menu-toggle" : "share-start"}
        aria-haspopup="dialog"
        aria-expanded={broadcasting ? active === "screen" : $screenPicker !== null}
        aria-controls={broadcasting ? popoverId("screen") : undefined}
        disabled={!connected || (!broadcasting && (!allowed || !videoReady || $screenPicker !== null))}
        bind:this={screenTrigger}
        onclick={pressScreen}
      >
        <Icon name="screen-share" size={18} duo={$app.screenSharing} />
        <span class="sr-only">{$app.screenSharing ? "Options du partage d'écran" : "Partager l'écran"}</span>
      </button>
      <button
        type="button"
        class="tile"
        class:open={active === "activities"}
        title="Activités : Watch Together, tableau blanc, clips et replay"
        data-testid="voice-activities-toggle"
        data-lit={activitiesLit}
        aria-haspopup="dialog"
        aria-expanded={active === "activities"}
        aria-controls={popoverId("activities")}
        disabled={!connected}
        bind:this={activitiesTrigger}
        onclick={() => toggle("activities")}
      >
        <Icon name="rocket" size={18} duo={activitiesLit} />
        {#if activitiesLit}
          <span class="badge" aria-hidden="true"></span>
        {/if}
        <span class="sr-only">Activités</span>
      </button>
      <button
        type="button"
        class="tile"
        class:open={active === "soundboard"}
        title="Soundboard"
        data-testid="soundboard-toggle"
        aria-haspopup="dialog"
        aria-expanded={active === "soundboard"}
        aria-controls={popoverId("soundboard")}
        disabled={!connected}
        bind:this={soundboardTrigger}
        onclick={() => toggle("soundboard")}
      >
        <Icon name="soundboard" size={18} />
        <span class="sr-only">Soundboard</span>
      </button>
    </div>
  </section>

  {#snippet unloaded()}
    <div class="unloaded" role="alert" data-testid="voice-panel-failure">
      <p>Ce panneau n'a pas pu être chargé : vérifiez la connexion au serveur, puis réessayez.</p>
      <button type="button" class="button-quiet ui-compact" data-testid="load-retry" onclick={() => (loadTurn += 1)}>Réessayer</button>
    </div>
  {/snippet}

  {#if shown !== null}
    <VoicePopover
      kind={shown}
      id={popoverId(shown)}
      title={titleOf(shown)}
      anchor={() => dock}
      trigger={() => triggerOf(shown)}
      onclose={close}
    >
      {#if shown === "connection"}
        {#await loadDetails(loadTurn) then loaded}
          {@const VoiceDetails = loaded.default}
          <VoiceDetails
            {history}
            {status}
            place={placeText}
            {rosterId}
            {proofTurn}
            onvoicesettings={() => {
              active = "none";
              onvoicesettings?.();
            }}
          />
        {:catch}
          {@render unloaded()}
        {/await}
      {:else if shown === "audio"}
        {#await loadAudio(loadTurn) then loaded}
          {@const VoiceAudioMenu = loaded.default}
          <VoiceAudioMenu
            channelId={voiceChannelId}
            {mayPrioritize}
            {prioritized}
            onvoicesettings={() => {
              active = "none";
              onvoicesettings?.();
            }}
          />
        {:catch}
          {@render unloaded()}
        {/await}
      {:else if shown === "camera"}
        {#await loadCamera(loadTurn) then loaded}
          {@const VoiceCameraMenu = loaded.default}
          <VoiceCameraMenu
            onvoicesettings={() => {
              active = "none";
              onvoicesettings?.();
            }}
          />
        {:catch}
          {@render unloaded()}
        {/await}
      {:else if shown === "screen"}
        {#await loadShare(loadTurn) then loaded}
          {@const VoiceShareMenu = loaded.default}
          <VoiceShareMenu blocker={streamBlocker} onlaunch={() => (active = "none")} />
        {:catch}
          {@render unloaded()}
        {/await}
      {:else if shown === "activities" && voiceChannelId !== null}
        {#await loadActivities(loadTurn) then loaded}
          {@const VoiceActivities = loaded.default}
          <VoiceActivities
            channelId={voiceChannelId}
            guildId={call === null ? $app.voice.guildId : null}
            boardTitle={place.channel ?? "Tableau blanc"}
            {staged}
            {replayHolders}
            {watching}
            onlaunch={() => (active = "none")}
          />
        {:catch}
          {@render unloaded()}
        {/await}
      {:else if shown === "soundboard"}
        <div class="sounds">
          {#await loadSounds(loadTurn) then loaded}
            {@const Soundboard = loaded.default}
            <Soundboard guildId={$app.voice.guildId} />
          {:catch}
            {@render unloaded()}
          {/await}
        </div>
      {/if}
    </VoicePopover>
  {/if}

  {#if $watchPanelOpen}
    {#await loadWatch() then loaded}
      {@const WatchTogether = loaded.default}
      <WatchTogether />
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/if}
{/if}

<style>
  .unloaded {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--rcord-space-2);
    padding: var(--rcord-space-3);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .unloaded p {
    margin: 0;
  }
  .voice {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 8px;
    box-sizing: content-box;
    min-width: 0;
    height: 76px;
    padding: 8px 10px;
    overflow: hidden;
  }
  .voice.compact {
    height: auto;
    padding: 0;
    overflow: visible;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    min-width: 0;
  }
  .where {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
  }
  .status,
  .place {
    display: flex;
    align-items: center;
    align-self: flex-start;
    max-width: 100%;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border: 0;
    background-color: transparent;
    text-align: left;
    cursor: pointer;
  }
  .status {
    gap: 6px;
    height: 20px;
    color: var(--rcord-text-success);
  }
  .status.pending {
    color: var(--rcord-text-warning);
  }
  .status.bad {
    color: var(--rcord-text-danger);
  }
  .status:hover .state,
  .status[aria-expanded="true"] .state {
    text-decoration: underline;
  }
  .state {
    overflow: hidden;
    font-size: var(--rcord-font-size-md);
    font-weight: 700;
    line-height: 20px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .signal {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    margin: 0 -2px;
    border-radius: var(--rcord-radius-xs);
  }
  .status:hover .signal {
    background-color: var(--rcord-state-hover);
  }
  .bars {
    display: block;
    flex: none;
  }
  .bars rect {
    fill: currentColor;
    opacity: 0.28;
    transition: opacity var(--rcord-transition);
  }
  .bars rect.lit {
    opacity: 1;
  }
  .place {
    display: block;
    height: 16px;
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    line-height: 16px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .place:hover:not(:disabled) {
    color: var(--rcord-text-strong);
    text-decoration: underline;
  }
  .place:disabled {
    cursor: default;
  }
  .tools {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 4px;
  }
  .square,
  .tile {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    min-width: 0;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .square {
    width: 32px;
    background-color: transparent;
    color: var(--rcord-text-muted);
  }
  .square:hover:not(:disabled),
  .square.open {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .square.clipping {
    color: var(--rcord-text-strong);
  }
  .square.hangup:hover:not(:disabled) {
    background-color: var(--rcord-bg-danger-tint);
    color: var(--rcord-text-danger);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
  }
  .tile {
    width: 100%;
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-normal);
  }
  .inline-menu {
    display: grid;
    gap: 8px;
    padding: 8px;
  }
  .split {
    display: flex;
    gap: 2px;
    min-width: 0;
  }
  .split .tile:first-child {
    flex: 1 1 auto;
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }
  .split .chevron {
    flex: 0 0 20px;
    width: 20px;
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
  }
  @media (max-width: 767px) {
    .split .chevron {
      flex-basis: 44px;
      width: 44px;
    }
  }
  .tile:hover:not(:disabled),
  .tile.open {
    background-color: var(--rcord-state-active);
    color: var(--rcord-text-strong);
  }
  .tile.on,
  .tile.on:hover:not(:disabled) {
    background-color: var(--rcord-success);
    color: var(--rcord-text-on-accent);
  }
  .square:disabled,
  .tile:disabled {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: default;
  }
  .square:focus-visible,
  .tile:focus-visible,
  .status:focus-visible,
  .place:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  .badge {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background-color: var(--rcord-status-online);
    box-shadow: 0 0 0 2px var(--rcord-surface-raised);
    pointer-events: none;
  }
  .badge.rec {
    background-color: var(--rcord-status-dnd);
  }
  .badge.alert {
    background-color: var(--rcord-status-dnd);
  }
  .sounds :global(.soundboard) {
    padding-top: 0;
    border-top: 0;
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
  .icon-button.server-cut {
    background-color: var(--bg-danger-soft);
    color: var(--danger);
  }
  .icon-button.priority {
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  @media (max-width: 767px) {
    .voice {
      height: 96px;
    }
    .head {
      height: 44px;
    }
    .status,
    .place {
      min-width: 0;
      min-height: 0;
    }
    .status {
      height: 22px;
    }
    .place {
      height: 22px;
      line-height: 22px;
    }
    .square,
    .tile {
      height: 44px;
    }
    .square {
      width: 44px;
    }
  }
</style>
