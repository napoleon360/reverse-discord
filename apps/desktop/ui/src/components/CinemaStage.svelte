<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { Id } from "../lib/api";
  import { clipStatus } from "../lib/clipState";
  import { CINEMA_IDLE_MS, IdleTimer, pointerMoved, qualityBadge, streamTitle } from "../lib/cinema";
  import type { Point } from "../lib/cinema";
  import { displayName } from "../lib/format";
  import { FullscreenSwitch } from "../lib/fullscreen";
  import { app, findUser, selectChannel, STREAM_VOLUME_MAX, streamKey } from "../lib/store";
  import { stopWatching } from "../lib/voiceSession";
  import { enableStreamSound, setStreamQuality, setStreamVolumeOf, streamStats } from "../lib/voiceActions";
  import type { WatchedStream } from "../lib/store";
  import { mainKey, toggledVolume } from "../lib/stageGrid";
  import { closePip, openPip, pausePip, pipKey, pipSupported, refreshPip } from "../lib/streamPip";
  import type { PipControls, PipTarget } from "../lib/streamPip";
  import { expandStage, minimizeStage } from "../lib/voiceDock";
  import { relayedVideo, stageLayout } from "../lib/stageActions";
  import { VIEWER_QUALITIES, VIEWER_QUALITY_HINTS, VIEWER_QUALITY_LABELS, rememberQuality, shownQuality, viewerQuality } from "../lib/streamQualityPref";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import StageParticipants from "./StageParticipants.svelte";
  import CallSeal from "./CallSeal.svelte";
  import VoiceDock from "./VoiceDock.svelte";
  import VoiceStage from "./VoiceStage.svelte";

  type Props = { channelId: Id | null; call: boolean };

  type Measure = { width: number | null; height: number | null; fps: number | null; kbps: number | null };

  let { channelId, call }: Props = $props();

  const RELAY_NOTE = "Ce flux passe par le serveur : une seule qualité est disponible";
  const POINTER_FOCUS_MS = 600;

  const videos = new Map<string, HTMLVideoElement>();
  const remembered = new Map<string, number>();
  const canPip = pipSupported();

  let root = $state<HTMLDivElement | null>(null);
  let idle = $state(false);
  let fullscreen = $state(false);
  let windowed = $state(false);
  let measure = $state<Measure | null>(null);
  let lastPoint: Point | null = null;
  let lastPress = Number.NEGATIVE_INFINITY;

  const timer = new IdleTimer(
    CINEMA_IDLE_MS,
    (value) => {
      idle = value;
    },
    undefined,
    () => root === null || root.querySelector('[data-cinema-bar] [aria-expanded="true"]') === null,
  );

  const screen = new FullscreenSwitch((mode) => {
    fullscreen = mode !== "off";
    windowed = mode === "window";
    timer.wake();
  });

  const entries = $derived(new Map($app.watching.map((entry) => [streamKey(entry.userId, entry.source), entry])));
  const keys = $derived([...entries.keys()]);
  const focusedKey = $derived(mainKey(keys, $app.focusedStream));
  const focused = $derived(focusedKey === null ? undefined : entries.get(focusedKey));
  const focusedUser = $derived(focused?.userId ?? null);
  const focusedSource = $derived(focused?.source ?? null);
  const title = $derived(focused === undefined ? "" : streamTitle(focused.source, name(focused.userId)));
  const relayed = $derived(focusedUser !== null && relayedVideo($app.voice, focusedUser));
  const badge = $derived(measure === null ? null : qualityBadge(measure.width, measure.height, measure.fps));
  const badgeDetail = $derived(
    measure === null || measure.width === null || measure.height === null
      ? "Mesure en cours"
      : `${measure.width}×${measure.height}${measure.fps === null ? "" : ` · ${Math.round(measure.fps)} i/s`}${measure.kbps === null ? "" : ` · ${measure.kbps} kbit/s`}`,
  );
  const screenAudio = $derived(focusedSource === "screen");
  const volume = $derived(focusedUser === null ? 100 : ($app.streamVolumes[focusedUser] ?? 100));
  const clipReady = $derived($clipStatus?.phase === "recording" && $clipStatus.owner === focusedUser);
  const clipLabel = $derived(
    clipReady
      ? `Enregistrer un clip des ${$clipStatus?.seconds ?? 0} dernières secondes`
      : focusedUser !== null && $app.voiceStates[focusedUser]?.allowClips !== true
        ? "Clips non autorisés par l'auteur de ce partage"
        : "Aucun tampon de clips sur ce partage",
  );
  const grid = $derived($stageLayout === "grid" && keys.length > 1);
  const chatId = $derived(!call && $app.voice.guildId !== null ? channelId : null);

  function name(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function setVolume(percent: number): void {
    if (focusedUser !== null) {
      setStreamVolumeOf(focusedUser, percent);
    }
  }

  async function captureClip(): Promise<void> {
    const clips = await import("../lib/clips/control");
    clips.captureClip();
  }

  function toggleMute(): void {
    if (focusedUser === null) {
      return;
    }
    const { next, remember } = toggledVolume(volume, remembered.get(focusedUser));
    if (remember === undefined) {
      remembered.delete(focusedUser);
    } else {
      remembered.set(focusedUser, remember);
    }
    setStreamVolumeOf(focusedUser, next);
  }

  function pickQuality(entry: WatchedStream, value: string): void {
    const chosen = viewerQuality(value) ?? "auto";
    setStreamQuality(entry.userId, entry.source, chosen);
    rememberQuality($app.user?.id ?? null, chosen);
  }

  async function toggleFullscreen(): Promise<void> {
    if (root === null) {
      return;
    }
    await screen.toggle(root);
    timer.wake();
  }

  async function minimize(): Promise<void> {
    await screen.exit();
    minimizeStage();
  }

  function leave(): void {
    if (focused !== undefined) {
      stopWatching(focused.userId, focused.source);
    }
  }

  function pipTarget(key: string, entry: WatchedStream): PipTarget | null {
    if (entry.stream === null) {
      return null;
    }
    return {
      key,
      title: streamTitle(entry.source, name(entry.userId)),
      stream: entry.stream,
      video: videos.get(key) ?? null,
      muted: entry.source === "screen" ? ($app.streamVolumes[entry.userId] ?? 100) === 0 : true,
    };
  }

  function pipControls(key: string): PipControls {
    return {
      toggleMute: () => {
        const entry = entries.get(key);
        if (entry === undefined || entry.source !== "screen") {
          return true;
        }
        const current = $app.streamVolumes[entry.userId] ?? 100;
        const { next, remember } = toggledVolume(current, remembered.get(entry.userId));
        if (remember === undefined) {
          remembered.delete(entry.userId);
        } else {
          remembered.set(entry.userId, remember);
        }
        setStreamVolumeOf(entry.userId, next);
        return next === 0;
      },
      returnToApp: () => {
        void expandStage();
      },
    };
  }

  async function togglePip(): Promise<void> {
    if (focusedKey === null || focused === undefined) {
      return;
    }
    if ($pipKey === focusedKey) {
      closePip();
      return;
    }
    const target = pipTarget(focusedKey, focused);
    if (target !== null) {
      await openPip(target, pipControls(focusedKey));
    }
  }

  function moved(event: PointerEvent): void {
    const point = { x: event.clientX, y: event.clientY };
    if (pointerMoved(lastPoint, point)) {
      lastPoint = point;
      timer.wake();
    }
  }

  function pressed(): void {
    lastPress = performance.now();
    timer.hold("keyboard", false);
    timer.wake();
  }

  function focusedIn(event: FocusEvent): void {
    const target = event.target as Element | null;
    if (target === null || performance.now() - lastPress < POINTER_FOCUS_MS || !target.matches(":focus-visible")) {
      return;
    }
    timer.wake();
    if (target.closest("[data-cinema-bar]") !== null) {
      timer.hold("keyboard", true);
    }
  }

  function focusedOut(event: FocusEvent): void {
    const next = event.relatedTarget as Element | null;
    if (next === null || next.closest("[data-cinema-bar]") === null) {
      timer.hold("keyboard", false);
    }
  }

  function keyed(event: KeyboardEvent): void {
    timer.wake();
    if (event.key === "Escape" && fullscreen) {
      event.preventDefault();
      event.stopPropagation();
      void screen.exit();
    }
  }

  function idleWatch(node: HTMLElement) {
    node.addEventListener("pointermove", moved);
    node.addEventListener("pointerdown", pressed);
    node.addEventListener("keydown", keyed);
    node.addEventListener("focusin", focusedIn);
    node.addEventListener("focusout", focusedOut);
    return {
      destroy: () => {
        node.removeEventListener("pointermove", moved);
        node.removeEventListener("pointerdown", pressed);
        node.removeEventListener("keydown", keyed);
        node.removeEventListener("focusin", focusedIn);
        node.removeEventListener("focusout", focusedOut);
      },
    };
  }

  function bar(node: HTMLElement, reason: string) {
    const enter = (): void => timer.hold(reason, true);
    const leaveBar = (): void => timer.hold(reason, false);
    node.dataset.cinemaBar = reason;
    node.addEventListener("pointerenter", enter);
    node.addEventListener("pointerleave", leaveBar);
    return {
      destroy: () => {
        node.removeEventListener("pointerenter", enter);
        node.removeEventListener("pointerleave", leaveBar);
        timer.hold(reason, false);
      },
    };
  }

  $effect(() => {
    const key = focusedKey;
    const userId = focusedUser;
    const source = focusedSource;
    if (key === null || userId === null || source === null) {
      measure = null;
      return;
    }
    let live = true;
    const sample = async (): Promise<void> => {
      const stat = await streamStats(userId, source);
      if (!live) {
        return;
      }
      const video = videos.get(key) ?? null;
      const width = stat?.width ?? (video !== null && video.videoWidth > 0 ? video.videoWidth : null);
      const height = stat?.height ?? (video !== null && video.videoHeight > 0 ? video.videoHeight : null);
      measure = { width, height, fps: stat?.fps ?? null, kbps: stat?.kbps ?? null };
    };
    void sample();
    const interval = setInterval(() => void sample(), 1000);
    return () => {
      live = false;
      clearInterval(interval);
    };
  });

  $effect(() => {
    const current = $pipKey;
    if (current === null) {
      return;
    }
    const entry = entries.get(current);
    if (entry !== undefined && $app.voice.suspended === true) {
      pausePip();
      return;
    }
    if (entry === undefined || entry.stream === null) {
      closePip();
      return;
    }
    const target = pipTarget(current, entry);
    if (target !== null) {
      refreshPip(target, pipControls(current));
    }
  });

  onMount(() => {
    const sync = (): void => {
      screen.sync();
      timer.wake();
    };
    document.addEventListener("fullscreenchange", sync);
    timer.wake();
    return () => {
      document.removeEventListener("fullscreenchange", sync);
      void screen.exit();
    };
  });

  onDestroy(() => {
    timer.dispose();
  });
</script>

{#snippet bars()}
  {#if focused !== undefined}
    {@const entry = focused}
    <header class="cinema-top" use:bar={"top"} data-testid="cinema-top">
      <div class="identity">
        <span class="live" data-testid="cinema-live">EN DIRECT</span>
        <h3 class="stream-title" data-testid="cinema-title">{title}</h3>
        {#if badge !== null}
          <span class="quality" title={badgeDetail} data-testid="cinema-quality">{badge}</span>
        {/if}
        {#if relayed}
          <span class="relay" title={RELAY_NOTE} data-testid="stream-relayed">Relais</span>
        {/if}
      </div>
      <div class="top-tools">
        {#if keys.length > 1}
          <div class="segment" role="group" aria-label="Disposition de la scène">
            <button
              type="button"
              class="cinema-button"
              aria-pressed={!grid}
              aria-label="Un flux en grand, les autres en vignettes"
              title="Un flux en grand"
              data-testid="stage-layout-focus"
              onclick={() => stageLayout.set("focus")}
            >
              <Icon name="layout" size={18} />
            </button>
            <button
              type="button"
              class="cinema-button"
              aria-pressed={grid}
              aria-label="Tous les flux en grille"
              title="Grille"
              data-testid="stage-layout-grid"
              onclick={() => stageLayout.set("grid")}
            >
              <Icon name="grid" size={18} />
            </button>
          </div>
        {/if}
        {#if chatId !== null}
          {@const voiceChatId = chatId}
          <button
            type="button"
            class="cinema-button"
            aria-label="Ouvrir le chat du salon vocal"
            aria-pressed={$app.activeChannelId === voiceChatId}
            title="Chat du salon vocal"
            data-testid="cinema-chat"
            onclick={() => void selectChannel(voiceChatId)}
          >
            <Icon name="message" size={18} />
          </button>
        {/if}
      </div>
    </header>
    <div class="cinema-pill" use:bar={"pill"} data-testid="cinema-controls" role="toolbar" aria-label="Contrôles du stream">
      {#if screenAudio && $app.streamSoundBlocked}
        <button
          type="button"
          class="cinema-button unblock"
          data-testid="stream-sound-unblock"
          onclick={() => void enableStreamSound()}
        >
          <Icon name="volume" size={18} />
          <span>Activer le son du stream</span>
        </button>
        <span class="divider" aria-hidden="true"></span>
      {/if}
      {#if screenAudio}
        <div class="volume" data-testid="cinema-volume">
          <button
            type="button"
            class="cinema-button"
            aria-label={volume === 0 ? "Rétablir le son du stream" : "Couper le son du stream"}
            aria-pressed={volume === 0}
            title={volume === 0 ? "Rétablir le son" : "Couper le son"}
            data-testid="cinema-mute"
            onclick={toggleMute}
          >
            <Icon name={volume === 0 ? "volume-off" : "volume"} size={18} />
          </button>
          <input
            type="range"
            min="0"
            max={STREAM_VOLUME_MAX}
            step="1"
            value={volume}
            aria-label={`Volume du stream : ${volume} %`}
            aria-valuetext={`${volume} %`}
            data-testid="cinema-volume-slider"
            oninput={(event) => setVolume(Number((event.currentTarget as HTMLInputElement).value))}
          />
        </div>
        <span class="divider" aria-hidden="true"></span>
      {/if}
      <span class="quality-pick" title={relayed ? RELAY_NOTE : VIEWER_QUALITY_HINTS[shownQuality(entry.quality)]}>
        <RcordSelect
          testid="stream-quality"
          label="Qualité de réception"
          compact
          block={false}
          disabled={relayed}
          value={shownQuality(entry.quality)}
          options={VIEWER_QUALITIES.map((quality) => ({ value: quality, label: VIEWER_QUALITY_LABELS[quality] }))}
          onchange={(value) => pickQuality(entry, value)}
        />
      </span>
      {#if focusedSource === "screen" && focusedUser !== null && $clipStatus !== null}
        <button
          type="button"
          class="cinema-button"
          aria-label={clipLabel}
          title={clipLabel}
          data-testid="cinema-clip"
          data-ready={clipReady}
          disabled={!clipReady}
          onclick={() => void captureClip()}
        >
          <Icon name="clip" size={18} />
        </button>
      {/if}
      {#if canPip}
        <button
          type="button"
          class="cinema-button"
          aria-label={$pipKey === focusedKey ? "Fermer l'incrustation" : "Incrustation (image dans l'image)"}
          aria-pressed={$pipKey === focusedKey}
          title="Image dans l'image"
          data-testid="stream-pip"
          onclick={() => void togglePip()}
        >
          <Icon name="pip" size={18} />
        </button>
      {/if}
      <button
        type="button"
        class="cinema-button"
        aria-label="Lecteur réduit"
        title="Lecteur réduit"
        data-testid="cinema-mini"
        onclick={() => void minimize()}
      >
        <Icon name="minimize" size={18} />
      </button>
      <button
        type="button"
        class="cinema-button"
        aria-label={fullscreen ? "Quitter le plein écran" : "Plein écran"}
        aria-pressed={fullscreen}
        title={fullscreen ? "Quitter le plein écran (Échap)" : "Plein écran"}
        data-testid="cinema-fullscreen"
        onclick={() => void toggleFullscreen()}
      >
        <Icon name={fullscreen ? "fullscreen-exit" : "fullscreen"} size={18} />
      </button>
      <span class="divider" aria-hidden="true"></span>
      <button
        type="button"
        class="leave"
        aria-label={`Arrêter de regarder : ${title}`}
        title="Arrêter de regarder"
        data-testid="cinema-leave"
        onclick={leave}
      >
        <Icon name="screen-off" size={18} />
        <span class="leave-label">Arrêter de regarder</span>
      </button>
    </div>
  {/if}
{/snippet}

<div
  class="cinema-root"
  class:fullscreen
  class:windowed
  bind:this={root}
  data-testid="cinema"
  data-idle={idle ? "true" : "false"}
  data-fullscreen={fullscreen ? "true" : "false"}
  data-escape-layer={fullscreen ? "" : undefined}
  role="region"
  aria-label={title === "" ? "Stream" : title}
  use:idleWatch
>
  <div class="screen">
    <VoiceStage {videos} onfullscreen={() => void toggleFullscreen()} overlay={bars} />
    {#if $app.voice.suspended === true && !fullscreen}
      <p class="awaited" data-testid="cinema-suspended">
        <strong>{call ? "Appel suspendu" : "Vocal suspendu"}</strong>
        <span>L'image reviendra automatiquement.</span>
      </p>
    {/if}
  </div>
  {#if fullscreen && $app.voice.suspended === true}
    {#await import("./VoicePause.svelte") then loaded}
      <div class="pause"><loaded.default banner /></div>
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/if}
  {#if fullscreen && $app.voice.encrypted}
    {#await import("./CallSealAlert.svelte") then loaded}
      <loaded.default quiet />
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/if}
  {#if clipReady}
    <p class="clip-live" data-testid="stage-clip-indicator">
      <Icon name="clip" size={14} />
      <span>Tampon de clips actif : {$clipStatus?.seconds ?? 0} dernières secondes, sur cet appareil</span>
    </p>
  {/if}
  <StageParticipants {channelId} />
  {#if call}
    <div class="call-controls">
      <CallSeal plain />
      <VoiceDock compact />
    </div>
  {/if}
</div>

<style>
  .pause {
    position: absolute;
    top: 16px;
    left: 50%;
    z-index: 2;
    width: min(420px, calc(100% - 32px));
    transform: translateX(-50%);
  }
  .awaited {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    margin: 0;
    padding: 16px;
    text-align: center;
    pointer-events: none;
  }
  .cinema-root {
    --stage-cap: min(52vh, calc(100vh - 24rem));
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background-color: var(--rcord-surface-stage);
    color: var(--rcord-stage-text);
  }
  .cinema-root.fullscreen {
    --stage-cap: calc(100vh - 10rem);
    justify-content: center;
    width: 100%;
    height: 100%;
  }
  .cinema-root:fullscreen {
    background-color: var(--rcord-surface-stage);
  }
  .cinema-root.windowed {
    position: fixed;
    inset: 0;
    z-index: var(--z-fullscreen);
    overflow: hidden;
  }
  .screen {
    position: relative;
    padding: 10px 12px 4px;
  }
  .cinema-root[data-idle="true"] .screen {
    cursor: none;
  }
  .clip-live {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    margin: 0;
    padding: 2px 12px 6px;
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-xs);
    text-align: center;
  }
  .cinema-top {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    z-index: 3;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px 28px;
    background-image: var(--rcord-stage-top-gradient);
    transition: opacity 220ms var(--rcord-ease);
  }
  .identity {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .live {
    flex: none;
    padding: 2px 8px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-stage-live);
    color: var(--rcord-stage-live-text);
    font-size: var(--rcord-font-size-xs);
    font-weight: 800;
    letter-spacing: var(--rcord-letter-spacing-caps);
  }
  .stream-title {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-lg);
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .quality,
  .relay {
    flex: none;
    padding: 2px 8px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-stage-control-hover);
    color: var(--rcord-stage-text);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
  }
  .relay {
    font-family: inherit;
  }
  .top-tools,
  .segment {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }
  .segment {
    gap: 2px;
    padding: 2px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-stage-control);
  }
  .cinema-pill {
    position: absolute;
    bottom: 12px;
    left: 50%;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 4px;
    width: max-content;
    max-width: calc(100% - 24px);
    padding: 6px 8px;
    border: 1px solid var(--rcord-stage-pill-border);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-stage-pill);
    box-shadow: var(--rcord-stage-shadow);
    transform: translateX(-50%);
    transition: opacity 220ms var(--rcord-ease);
  }
  .cinema-root[data-idle="true"] .cinema-top,
  .cinema-root[data-idle="true"] .cinema-pill {
    opacity: 0;
    pointer-events: none;
  }
  .cinema-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background-color: transparent;
    color: var(--rcord-stage-text);
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      transform var(--rcord-transition);
  }
  .cinema-button:hover {
    background-color: var(--rcord-stage-control-hover);
  }
  .cinema-button:active {
    transform: scale(0.94);
  }
  .cinema-button.unblock {
    gap: 6px;
    width: auto;
    padding: 0 12px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-accent);
    color: var(--rcord-text-on-accent);
    font-size: 0.8125rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .cinema-button.unblock:hover {
    background-color: var(--rcord-accent-end);
  }
  .cinema-button[aria-pressed="true"] {
    background-color: var(--rcord-stage-control-hover);
  }
  .top-tools > .cinema-button {
    background-color: var(--rcord-stage-control);
  }
  .segment .cinema-button {
    width: 2rem;
    height: 2rem;
    border-radius: var(--rcord-radius-sm);
  }
  .volume {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .volume input {
    width: 6.5rem;
    accent-color: var(--rcord-stage-speaking);
  }
  .divider {
    width: 1px;
    height: 1.5rem;
    margin: 0 4px;
    background-color: var(--rcord-stage-pill-border);
  }
  .quality-pick {
    display: inline-flex;
    flex: 0 1 auto;
    min-width: 4.5rem;
    max-width: 9rem;
  }
  .leave {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: 2.25rem;
    padding: 0 14px;
    border: 0;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-stage-leave);
    color: var(--rcord-stage-leave-text);
    font: inherit;
    font-size: var(--rcord-font-size-md);
    font-weight: 700;
    cursor: pointer;
    transition: background-color var(--rcord-transition);
  }
  .leave:hover {
    background-color: var(--rcord-stage-leave-hover);
  }
  .call-controls {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 8px 12px 12px;
    border-top: 1px solid var(--rcord-stage-border);
  }
  .call-controls > :global(*) {
    max-width: 100%;
  }
  @container cinema (max-width: 560px) {
    .leave-label,
    .volume input,
    .divider {
      display: none;
    }
  }
  .screen :global(.tile.main .frame),
  .screen :global(.tiles.grid) {
    container: cinema / inline-size;
  }
  @media (prefers-reduced-motion: reduce) {
    .cinema-top,
    .cinema-pill {
      transition: none;
    }
  }
  @media (hover: none) {
    .volume input {
      display: none;
    }
  }
  @media (max-width: 767px) {
    .cinema-root {
      --stage-cap: 40vh;
    }
    .cinema-button,
    .leave {
      width: 44px;
      height: 44px;
    }
    .leave {
      width: auto;
    }
    .leave-label {
      display: none;
    }
  }
</style>
