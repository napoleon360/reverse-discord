<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { displayName } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import { PLAYER_ALLOW, PLAYER_REFERRER, PLAYER_SANDBOX } from "../lib/embedView";
  import { FullscreenSwitch } from "../lib/fullscreen";
  import { idleChrome } from "../lib/idleChrome";
  import type { FullscreenMode } from "../lib/fullscreen";
  import { sendWatch, watchClock, watchError, watchEvent, watchPanelOpen } from "../lib/watchTogether";
  import {
    PLAYER_ORIGIN,
    PLAYER_STATE,
    WATCH_CAPTIONS_KEY,
    WATCH_VOLUME_KEY,
    canControl,
    captionCommands,
    expectedPosition,
    formatClock,
    isHost,
    listeningMessage,
    playerCommand,
    playerSrc,
    readCaptionTracks,
    readCaptions,
    readPlayerMessage,
    readVolume,
    syncStep,
  } from "../lib/watchSync";
  import { portal } from "../lib/portal";
  import Icon from "./Icon.svelte";

  const SYNC_EVERY_MS = 500;
  const BLOCKED_AFTER_MS = 4000;
  const SETTLE_MS = 1200;
  const HANDSHAKE_EVERY_MS = 250;
  const HANDSHAKE_TRIES = 40;

  let frame = $state<HTMLIFrameElement | undefined>(undefined);
  let src = $state<string | null>(null);
  let loadedEntry: number | null = null;
  let playerReady = $state(false);
  let playerTime = $state(0);
  let playerState = $state<number>(PLAYER_STATE.unstarted);
  let playerDuration = $state<number | null>(null);
  let playerTitle = $state<string | null>(null);
  let volume = $state(readVolume(localStorage.getItem(WATCH_VOLUME_KEY)));
  let muted = $state(false);
  let urlDraft = $state("");
  let sharedDraft = $state(false);
  let busy = $state(false);
  let root = $state<HTMLElement | undefined>(undefined);
  let screenMode = $state<FullscreenMode>("off");
  let captions = $state(readCaptions(localStorage.getItem(WATCH_CAPTIONS_KEY)));
  let tracks = $state<"unknown" | "available" | "none">("unknown");
  const screen = new FullscreenSwitch((mode) => {
    screenMode = mode;
  });
  let clockNow = $state(Date.now());
  let lastCommandAt = 0;
  let reportedEnd: number | null = null;
  let reportedTitle: number | null = null;
  let reportedDuration: number | null = null;
  let handshake: ReturnType<typeof setInterval> | null = null;
  let ticker: ReturnType<typeof setInterval> | null = null;
  let syncs = $state(0);
  let autoMuted = $state(false);
  let stalledSince: number | null = null;

  const selfId = $derived($app.user?.id ?? null);
  const session = $derived($watchEvent?.state ?? null);
  const current = $derived(session?.current ?? null);
  const controller = $derived(canControl(session, selfId));
  const host = $derived(isHost(session, selfId));
  const hostName = $derived(session === null ? "" : displayName(findUser($app, session.host_id), session.host_id));
  const shownTitle = $derived(current === null ? null : (current.title ?? playerTitle ?? current.video_id));
  const target = $derived(session === null ? 0 : expectedPosition(session, watchClock.now(clockNow)));
  const duration = $derived(session?.duration_secs ?? playerDuration);
  const full = $derived(screenMode !== "off");
  const captionHint = $derived(
    tracks === "none"
      ? "Cette vidéo ne propose pas de piste de sous-titres : des sous-titres incrustés dans l'image ne peuvent pas être masqués."
      : captions
        ? "Masquer les sous-titres (pour vous seulement)"
        : "Afficher les sous-titres (pour vous seulement)",
  );
  const captionLabel = $derived(tracks === "none" ? "Sous-titres CC : aucune piste pour cette vidéo" : "Sous-titres CC, pour vous seulement");

  function post(func: string, args: unknown[] = []): void {
    frame?.contentWindow?.postMessage(playerCommand(func, args), PLAYER_ORIGIN);
  }

  function applyVolume(): void {
    post("setVolume", [volume]);
    post(muted || autoMuted || volume === 0 ? "mute" : "unMute");
  }

  function applyCaptions(): void {
    for (const [func, args] of captionCommands(captions)) {
      post(func, args);
    }
  }

  function toggleCaptions(): void {
    captions = !captions;
    localStorage.setItem(WATCH_CAPTIONS_KEY, captions ? "on" : "off");
    applyCaptions();
  }

  function toggleFullscreen(): void {
    if (root !== undefined) {
      void screen.toggle(root);
    }
  }

  function onKey(event: KeyboardEvent): void {
    screen.escape(event);
  }

  function onFullscreenChange(): void {
    screen.sync();
  }

  function restoreSound(): void {
    autoMuted = false;
    applyVolume();
    post("playVideo");
  }

  function stopHandshake(): void {
    if (handshake !== null) {
      clearInterval(handshake);
      handshake = null;
    }
  }

  function startHandshake(): void {
    stopHandshake();
    let tries = 0;
    handshake = setInterval(() => {
      tries += 1;
      if (playerReady || tries > HANDSHAKE_TRIES) {
        stopHandshake();
        return;
      }
      frame?.contentWindow?.postMessage(listeningMessage(), PLAYER_ORIGIN);
    }, HANDSHAKE_EVERY_MS);
  }

  function onPlayerMessage(event: MessageEvent): void {
    if (event.origin !== PLAYER_ORIGIN || frame === undefined || event.source !== frame.contentWindow) {
      return;
    }
    const found = readCaptionTracks(event.data);
    if (found === true) {
      tracks = "available";
    } else if (found === false && tracks === "unknown") {
      tracks = "none";
    }
    const info = readPlayerMessage(event.data);
    if (info === null) {
      return;
    }
    if (info.ready && !playerReady) {
      playerReady = true;
      stopHandshake();
      applyVolume();
      applyCaptions();
    }
    if (info.time !== null) {
      playerTime = info.time;
    }
    if (info.state !== null) {
      playerState = info.state;
    }
    if (info.duration !== null && info.duration > 0) {
      playerDuration = info.duration;
    }
    if (info.title !== null) {
      playerTitle = info.title;
    }
  }

  function reload(entryId: number | null, videoId: string | null, start: number): void {
    loadedEntry = entryId;
    playerReady = false;
    playerTime = start;
    playerState = PLAYER_STATE.unstarted;
    playerDuration = null;
    playerTitle = null;
    tracks = "unknown";
    src = videoId === null ? null : playerSrc(videoId, window.location.origin, start, captions);
  }

  function reportProgress(): void {
    if (session === null || current === null || !playerReady) {
      return;
    }
    const entry = current.entry_id;
    if (playerState === PLAYER_STATE.ended && reportedEnd !== entry) {
      reportedEnd = entry;
      void sendWatch({ action: "ended", entry_id: entry });
      return;
    }
    if (!controller) {
      return;
    }
    if (current.title === null && playerTitle !== null && reportedTitle !== entry) {
      reportedTitle = entry;
      void sendWatch({ action: "title", entry_id: entry, title: playerTitle });
    }
    if (session.duration_secs === null && playerDuration !== null && session.playing && reportedDuration !== entry) {
      reportedDuration = entry;
      void sendWatch({
        action: "play",
        entry_id: entry,
        position_secs: expectedPosition(session, watchClock.now(Date.now())),
        duration_secs: playerDuration,
      });
    }
  }

  function synchronize(): void {
    clockNow = Date.now();
    if (session === null || current === null || !playerReady || Date.now() - lastCommandAt < SETTLE_MS) {
      reportProgress();
      return;
    }
    if (playerState === PLAYER_STATE.buffering) {
      reportProgress();
      return;
    }
    const playing = playerState === PLAYER_STATE.playing;
    if (session.playing && !playing) {
      stalledSince ??= Date.now();
      if (!autoMuted && Date.now() - stalledSince > BLOCKED_AFTER_MS) {
        autoMuted = true;
        applyVolume();
      }
    } else {
      stalledSince = null;
    }
    const local = { time: playerTime, playing, ready: playerState !== PLAYER_STATE.ended };
    const step = syncStep(session, local, watchClock.now(Date.now()));
    if (step.seek !== null) {
      post("seekTo", [step.seek, true]);
      playerTime = step.seek;
      lastCommandAt = Date.now();
      syncs += 1;
    }
    if (step.play !== null) {
      post(step.play ? "playVideo" : "pauseVideo");
      lastCommandAt = Date.now();
    }
    reportProgress();
  }

  async function command(task: () => Promise<boolean>): Promise<void> {
    busy = true;
    try {
      await task();
    } finally {
      busy = false;
    }
  }

  function start(): void {
    const url = urlDraft.trim();
    void command(async () => {
      const done = await sendWatch({ action: "start", url: url === "" ? undefined : url, shared_control: sharedDraft });
      if (done) {
        urlDraft = "";
      }
      return done;
    });
  }

  function enqueue(): void {
    const url = urlDraft.trim();
    if (url === "") {
      return;
    }
    void command(async () => {
      const done = await sendWatch({ action: "enqueue", url });
      if (done) {
        urlDraft = "";
      }
      return done;
    });
  }

  function togglePlay(): void {
    if (session === null || current === null) {
      return;
    }
    const position = expectedPosition(session, watchClock.now(Date.now()));
    void command(() =>
      sendWatch(
        session.playing
          ? { action: "pause", entry_id: current.entry_id, position_secs: position }
          : { action: "play", entry_id: current.entry_id, position_secs: position, duration_secs: playerDuration },
      ),
    );
  }

  function seekTo(position: number): void {
    if (current === null) {
      return;
    }
    const bounded = Math.max(0, duration === null ? position : Math.min(position, duration));
    void command(() => sendWatch({ action: "seek", entry_id: current.entry_id, position_secs: bounded }));
  }

  function changeVolume(event: Event): void {
    volume = readVolume((event.currentTarget as HTMLInputElement).value);
    localStorage.setItem(WATCH_VOLUME_KEY, String(volume));
    applyVolume();
  }

  $effect(() => {
    const entry = current?.entry_id ?? null;
    if (entry === loadedEntry) {
      return;
    }
    const startAt = session === null ? 0 : expectedPosition(session, watchClock.now(Date.now()));
    reload(entry, current?.video_id ?? null, startAt);
  });

  $effect(() => {
    if (src !== null && frame !== undefined) {
      startHandshake();
    }
  });

  onMount(() => {
    window.addEventListener("message", onPlayerMessage);
    window.addEventListener("keydown", onKey);
    document.addEventListener("fullscreenchange", onFullscreenChange);
    ticker = setInterval(synchronize, SYNC_EVERY_MS);
  });

  onDestroy(() => {
    window.removeEventListener("message", onPlayerMessage);
    window.removeEventListener("keydown", onKey);
    document.removeEventListener("fullscreenchange", onFullscreenChange);
    void screen.exit();
    stopHandshake();
    if (ticker !== null) {
      clearInterval(ticker);
    }
  });
</script>

<section
  use:portal
  bind:this={root}
  class="watch ui-glass"
  class:fullscreen={full}
  class:windowed={screenMode === "window"}
  use:idleChrome={{ active: full }}
  aria-label="Watch Together"
  data-fullscreen={screenMode}
  data-captions={captions ? "on" : "off"}
  data-testid="watch-panel"
  data-revision={session?.revision ?? 0}
  data-target={target.toFixed(2)}
  data-player-time={playerTime.toFixed(2)}
  data-syncs={syncs}
  data-volume={volume}
>
  <header data-fullscreen-bar={full ? "" : undefined}>
    <Icon name="play" size={16} />
    <h3>{full && shownTitle !== null ? shownTitle : "Watch Together"}</h3>
    {#if session !== null}
      <span class="muted" data-testid="watch-host">Hôte : {hostName}{session.shared_control ? " · contrôle partagé" : ""}</span>
    {/if}
    <button
      type="button"
      class="icon-button"
      title={full ? "Quitter le plein écran (Échap)" : "Plein écran"}
      aria-label={full ? "Quitter le plein écran" : "Afficher le lecteur en plein écran"}
      aria-pressed={full}
      data-testid="watch-fullscreen"
      onclick={toggleFullscreen}
    >
      <Icon name={full ? "fullscreen-exit" : "fullscreen"} size={14} />
    </button>
    <button type="button" class="icon-button" title="Fermer" aria-label="Fermer Watch Together" data-testid="watch-close" onclick={() => watchPanelOpen.set(false)}>
      <Icon name="close" size={14} />
    </button>
  </header>

  {#if session === null}
    <div class="empty">
      <p class="muted">Regardez une vidéo YouTube en même temps que tout le salon, chacun avec son propre volume.</p>
      <form class="row" onsubmit={(event) => { event.preventDefault(); start(); }}>
        <input type="url" bind:value={urlDraft} placeholder="Lien YouTube" aria-label="Lien de la vidéo YouTube" data-testid="watch-url" />
        <button type="submit" class="button-primary" disabled={busy || urlDraft.trim() === ""} data-testid="watch-start">Lancer</button>
      </form>
      <label class="check">
        <input type="checkbox" bind:checked={sharedDraft} />
        <span>Contrôle partagé : tout le salon peut mettre en pause et avancer</span>
      </label>
    </div>
  {:else}
    {#if current !== null && src !== null}
      <div class="player">
        {#key current.entry_id}
          <iframe
            bind:this={frame}
            title={`Lecteur Watch Together : ${shownTitle}`}
            src={src}
            allow={PLAYER_ALLOW}
            referrerpolicy={PLAYER_REFERRER}
            sandbox={PLAYER_SANDBOX}
            data-testid="watch-player"
            onload={startHandshake}
          ></iframe>
        {/key}
        <div class="shield" aria-hidden="true"></div>
      </div>
      <p class="title" data-testid="watch-title">{shownTitle}</p>
      {#if autoMuted}
        <button type="button" class="button-primary" data-testid="watch-unmute" onclick={restoreSound}>
          <Icon name="volume" size={14} />
          <span>Le navigateur a bloqué le son : cliquer pour l'activer</span>
        </button>
      {/if}
      {#if captions && tracks === "none"}
        <p class="muted side" role="status" data-testid="watch-captions-none">
          Aucune piste de sous-titres pour cette vidéo : des sous-titres incrustés dans l'image ne peuvent pas être masqués.
        </p>
      {/if}
    {:else}
      <p class="muted">La file est vide : ajoutez une vidéo pour reprendre.</p>
    {/if}

    <div class="dock" data-fullscreen-bar={full ? "" : undefined}>
    {#if current !== null && src !== null}
      <div class="controls">
        <button type="button" class="icon-button" disabled={!controller || busy} title={session.playing ? "Pause" : "Lecture"} aria-label={session.playing ? "Mettre en pause pour tout le salon" : "Reprendre pour tout le salon"} data-testid="watch-playpause" onclick={togglePlay}>
          <Icon name={session.playing ? "pause" : "play"} size={16} />
        </button>
        <button type="button" class="icon-button" disabled={!controller || busy} title="Reculer de 10 s" aria-label="Reculer de 10 secondes" onclick={() => seekTo(target - 10)}>
          <Icon name="arrow-left" size={16} />
        </button>
        <button type="button" class="icon-button" disabled={!controller || busy} title="Avancer de 10 s" aria-label="Avancer de 10 secondes" data-testid="watch-forward" onclick={() => seekTo(target + 10)}>
          <Icon name="arrow-right" size={16} />
        </button>
        <span class="clock" data-testid="watch-clock">{formatClock(target)}{duration !== null ? ` / ${formatClock(duration)}` : ""}</span>
        <input
          class="seek rcord-range"
          type="range"
          min="0"
          max={Math.max(Math.floor(duration ?? Math.max(target, 1)), 1)}
          step="1"
          value={Math.floor(target)}
          disabled={!controller || duration === null}
          aria-label="Position de la vidéo"
          onchange={(event) => seekTo(Number((event.currentTarget as HTMLInputElement).value))}
        />
        <button type="button" class="icon-button" disabled={!controller || busy} title="Vidéo suivante" aria-label="Passer à la vidéo suivante" data-testid="watch-skip" onclick={() => current !== null && void command(() => sendWatch({ action: "skip", entry_id: current.entry_id }))}>
          <Icon name="chevron-right" size={16} />
        </button>
        <button
          type="button"
          class="icon-button cc"
          class:none={tracks === "none"}
          aria-pressed={captions}
          title={captionHint}
          aria-label={captionLabel}
          data-testid="watch-captions"
          data-tracks={tracks}
          onclick={toggleCaptions}
        >
          <Icon name="captions" size={16} />
          <span class="cc-text" aria-hidden="true">CC</span>
        </button>
      </div>
    {/if}

    <div class="controls">
      <button type="button" class="icon-button" title={muted ? "Rétablir le son" : "Couper le son"} aria-label={muted ? "Rétablir le son du lecteur" : "Couper le son du lecteur"} aria-pressed={muted} onclick={() => { muted = !muted; applyVolume(); }}>
        <Icon name={muted || volume === 0 ? "volume-off" : "volume"} size={16} />
      </button>
      <input class="volume rcord-range" type="range" min="0" max="100" step="1" value={volume} aria-label="Volume local du lecteur" data-testid="watch-volume" oninput={changeVolume} />
      <span class="muted">Volume local : {volume} %</span>
      {#if host}
        <label class="check">
          <input
            type="checkbox"
            checked={session.shared_control}
            data-testid="watch-shared"
            onchange={(event) => void command(() => sendWatch({ action: "set_shared", shared_control: (event.currentTarget as HTMLInputElement).checked }))}
          />
          <span>Contrôle partagé</span>
        </label>
        <button type="button" class="button-quiet danger" disabled={busy} data-testid="watch-stop" onclick={() => void command(() => sendWatch({ action: "stop" }))}>Arrêter</button>
      {/if}
    </div>
    </div>

    <form class="row side" onsubmit={(event) => { event.preventDefault(); enqueue(); }}>
      <input type="url" bind:value={urlDraft} placeholder="Ajouter un lien YouTube à la file" aria-label="Ajouter une vidéo à la file" data-testid="watch-enqueue-url" />
      <button type="submit" class="button-quiet" disabled={busy || urlDraft.trim() === ""} data-testid="watch-enqueue">Ajouter</button>
    </form>
    {#if session.queue.length > 0}
      <ol class="queue side" data-testid="watch-queue">
        {#each session.queue as video (video.entry_id)}
          <li>
            <span class="queued">{video.title ?? video.video_id}</span>
            <span class="muted">{displayName(findUser($app, video.added_by), video.added_by)}</span>
            {#if controller || video.added_by === selfId}
              <button type="button" class="icon-button" title="Retirer" aria-label={`Retirer ${video.title ?? video.video_id} de la file`} onclick={() => void command(() => sendWatch({ action: "remove", entry_id: video.entry_id }))}>
                <Icon name="close" size={12} />
              </button>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}
  {/if}

  {#if $watchError}
    <p class="error" role="alert" data-testid="watch-error">{$watchError}</p>
  {/if}
</section>

<style>
  .watch {
    position: fixed;
    right: 24px;
    bottom: 96px;
    z-index: var(--z-pip);
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(440px, calc(100vw - 32px));
    max-height: calc(100vh - 120px);
    overflow: auto;
    padding: 12px;
    border-radius: var(--radius-lg, 14px);
    box-shadow: var(--shadow-lg, 0 18px 48px rgba(0, 0, 0, 0.45));
  }
  .watch.fullscreen {
    inset: 0;
    align-items: center;
    justify-content: center;
    width: 100vw;
    height: 100dvh;
    max-height: none;
    padding: 0;
    overflow: hidden;
    border-radius: 0;
    background-color: var(--rcord-surface-stage);
    box-shadow: none;
  }
  .watch.windowed {
    z-index: var(--z-fullscreen);
  }
  .watch.fullscreen .player {
    width: min(100vw, calc(100dvh * 16 / 9));
    max-height: 100dvh;
    border-radius: 0;
  }
  .watch.fullscreen header,
  .watch.fullscreen .dock {
    position: absolute;
    right: 12px;
    left: 12px;
    z-index: 2;
    max-width: 960px;
    margin: 0 auto;
    padding: 8px 12px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-glass);
    color: var(--rcord-text-normal);
    box-shadow: var(--rcord-shadow-lg);
  }
  .watch.fullscreen header {
    top: 12px;
  }
  .watch.fullscreen .dock {
    bottom: 16px;
  }
  .watch.fullscreen .title,
  .watch.fullscreen .side,
  .watch.fullscreen .error {
    display: none;
  }
  .dock {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .cc {
    gap: 2px;
    width: auto;
    padding: 0 6px;
  }
  .cc-text {
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: 0.04em;
  }
  .cc[aria-pressed="true"] {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-accent);
  }
  .cc.none {
    color: var(--rcord-text-faint);
  }
  header,
  .controls,
  .row,
  .check,
  .queue li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  header h3 {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    font-size: 0.95rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muted {
    color: var(--text-muted);
    font-size: 0.8rem;
  }
  .player {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--radius-md, 10px);
    background-color: var(--rcord-surface-stage);
  }
  .player iframe {
    width: 100%;
    height: 100%;
    border: 0;
  }
  .shield {
    position: absolute;
    inset: 0;
  }
  .title {
    margin: 0;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .clock {
    font-variant-numeric: tabular-nums;
    font-size: 0.8rem;
  }
  .seek {
    flex: 1;
  }
  .volume {
    width: 120px;
  }
  .row input {
    flex: 1;
    min-width: 0;
  }
  .queue {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding-left: 18px;
  }
  .queued {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .error {
    margin: 0;
    color: var(--rcord-text-danger);
  }
  .danger {
    color: var(--rcord-text-danger);
  }
</style>
