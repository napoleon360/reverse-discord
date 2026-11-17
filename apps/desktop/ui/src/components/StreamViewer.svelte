<script lang="ts">
  import type { Id, StreamQuality, VideoSource } from "../lib/api";
  import { accentColor, avatarSource, compareIds, displayName, initials } from "../lib/format";
  import {
    app,
    dmTitle,
    endCamera,
    endScreenShare,
    findUser,
    focusStream,
    inDmCall,
    ringDmCall,
    setStreamQuality,
    setStreamVolumeOf,
    stopWatching,
    streamKey,
    streamStats,
  } from "../lib/store";
  import type { VoicePresence, WatchedStream } from "../lib/store";
  import {
    relayedVideo,
    showStream,
    stageLayout,
    stageOffers,
    stageOpen,
    toggleStage,
  } from "../lib/voiceDock";
  import type { StageOffer } from "../lib/voiceDock";
  import type { VideoStats } from "../lib/webrtc";
  import Icon from "./Icon.svelte";
  import VoiceDock from "./VoiceDock.svelte";

  type Props = { call?: Id | null };

  type Seat = { userId: Id; presence: VoicePresence; speaking: boolean };

  let { call = null }: Props = $props();

  const QUALITIES: StreamQuality[] = ["auto", "720p60", "1440p60"];
  const QUALITY_LABELS: Record<StreamQuality, string> = {
    auto: "Auto",
    "720p30": "720p",
    "720p60": "720p",
    "1080p30": "Pleine qualité",
    "1080p60": "Pleine qualité",
    "1440p60": "Pleine qualité",
  };
  const SOURCE_LABELS: Record<VideoSource, string> = { screen: "écran", camera: "caméra" };
  const RELAY_NOTE = "Ce flux passe par le serveur : une seule qualité est disponible";
  const CONTROLS_IDLE_MS = 3000;
  const TOUCH_QUERY = "(hover: none)";

  let stats = $state<Record<string, VideoStats | null>>({});
  let idleTiles = $state<Record<string, boolean>>({});

  const inCall = $derived(call !== null && inDmCall($app, call));
  const shown = $derived(
    inCall || (call === null && !($app.voice.connected && $app.voice.guildId === null)),
  );
  const watchedCount = $derived(shown ? $app.watching.length : 0);
  const focusedKey = $derived.by((): string | null => {
    const keys = $app.watching.map((entry) => streamKey(entry.userId, entry.source));
    if ($app.focusedStream !== null && keys.includes($app.focusedStream)) {
      return $app.focusedStream;
    }
    return keys[0] ?? null;
  });
  const offers = $derived(shown ? stageOffers($app) : []);
  const pending = $derived(offers.filter((offer) => !offer.watched));
  const broadcasting = $derived(
    shown && $app.voice.connected && ($app.screenSharing || $app.cameraOn),
  );
  const visible = $derived(inCall || watchedCount > 0 || pending.length > 0 || broadcasting);
  const grid = $derived($stageLayout === "grid" && watchedCount > 1);
  const seats = $derived.by((): Seat[] => {
    if (!inCall || call === null) {
      return [];
    }
    return Object.entries($app.voiceStates)
      .filter(([, presence]) => presence.channelId === call)
      .map(([userId, presence]) => ({
        userId,
        presence,
        speaking: $app.speaking[userId] === true && !presence.muted && !presence.serverMuted,
      }))
      .sort((left, right) => compareIds(left.userId, right.userId));
  });
  const alone = $derived(inCall && seats.length <= 1);
  const selfId = $derived($app.user?.id ?? null);
  const place = $derived.by((): string | null => {
    const id = $app.voice.channelId;
    if (call !== null) {
      const conversation = $app.dms.find((entry) => entry.id === call);
      return conversation === undefined ? null : dmTitle($app, conversation);
    }
    return (
      $app.channels.find((entry) => entry.id === id)?.name ??
      $app.channelIndex.find((entry) => entry.id === id)?.name ??
      null
    );
  });
  const summary = $derived.by((): string => {
    if (inCall && watchedCount === 0 && pending.length === 0) {
      return `${seats.length} participant${seats.length > 1 ? "s" : ""}`;
    }
    if (watchedCount > 0) {
      return `${watchedCount} flux regardé${watchedCount > 1 ? "s" : ""}`;
    }
    if (pending.length > 0) {
      return `${pending.length} diffusion${pending.length > 1 ? "s" : ""} en direct`;
    }
    return "Votre diffusion";
  });

  function name(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function picture(userId: Id): string | null {
    return avatarSource(findUser($app, userId)?.avatar_url);
  }

  let ringing = $state(false);

  async function ringAgain(): Promise<void> {
    if (call === null || ringing) {
      return;
    }
    ringing = true;
    await ringDmCall(call);
    ringing = false;
  }

  function invitation(offer: StageOffer): string {
    return offer.source === "screen" ? "partage son écran" : "a allumé sa caméra";
  }

  function play(node: HTMLVideoElement, stream: MediaStream | null) {
    const attach = (next: MediaStream | null): void => {
      if (node.srcObject !== next) {
        node.srcObject = next;
      }
      if (next !== null) {
        void node.play().catch(() => undefined);
      }
    };
    const enlarge = (): void => {
      void node.requestFullscreen().catch(() => undefined);
    };
    attach(stream);
    node.addEventListener("dblclick", enlarge);
    return {
      update: attach,
      destroy: () => {
        node.removeEventListener("dblclick", enlarge);
        node.srcObject = null;
      },
    };
  }

  function markIdle(key: string, value: boolean): void {
    if ((idleTiles[key] ?? false) !== value) {
      idleTiles = { ...idleTiles, [key]: value };
    }
  }

  function idleControls(node: HTMLElement, key: string) {
    const touch = window.matchMedia(TOUCH_QUERY);
    let timer: ReturnType<typeof setTimeout> | null = null;
    const halt = (): void => {
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
      }
    };
    const wake = (): void => {
      halt();
      markIdle(key, false);
      if (touch.matches) {
        timer = setTimeout(() => {
          timer = null;
          markIdle(key, true);
        }, CONTROLS_IDLE_MS);
      }
    };
    const events = ["pointerdown", "focusin", "keydown"] as const;
    for (const name of events) {
      node.addEventListener(name, wake);
    }
    touch.addEventListener("change", wake);
    wake();
    return {
      destroy: () => {
        halt();
        for (const name of events) {
          node.removeEventListener(name, wake);
        }
        touch.removeEventListener("change", wake);
      },
    };
  }

  function describe(stat: VideoStats | null): string {
    if (stat === null || stat.width === null || stat.height === null) {
      return "Connexion au flux…";
    }
    const fps = stat.fps === null ? "—" : `${Math.round(stat.fps)} i/s`;
    const kbps = stat.kbps === null ? "—" : `${stat.kbps} kbit/s`;
    return `${stat.width}×${stat.height} · ${fps} · ${kbps}`;
  }

  function pickQuality(entry: WatchedStream, event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value as StreamQuality;
    setStreamQuality(entry.userId, entry.source, QUALITIES.includes(value) ? value : "auto");
  }

  function streamVolume(userId: Id): number {
    return $app.streamVolumes[userId] ?? 100;
  }

  function pickVolume(entry: WatchedStream, event: Event): void {
    setStreamVolumeOf(entry.userId, Number((event.currentTarget as HTMLInputElement).value));
  }

  function enlarge(entry: WatchedStream): void {
    focusStream(entry.userId, entry.source);
    stageLayout.set("focus");
  }

  async function fullscreen(event: MouseEvent): Promise<void> {
    const tile = (event.currentTarget as HTMLElement).closest(".tile");
    const target = tile?.querySelector("video") ?? null;
    if (target !== null && typeof target.requestFullscreen === "function") {
      await target.requestFullscreen().catch(() => undefined);
    }
  }

  $effect(() => {
    if (watchedCount === 0 || !$stageOpen) {
      stats = {};
      return;
    }
    const timer = setInterval(() => {
      for (const entry of $app.watching) {
        const key = streamKey(entry.userId, entry.source);
        void streamStats(entry.userId, entry.source).then((value) => {
          stats = { ...stats, [key]: value };
        });
      }
    }, 1000);
    return () => clearInterval(timer);
  });
</script>

{#snippet face(userId: Id)}
  {@const portrait = picture(userId)}
  <span
    class="face"
    aria-hidden="true"
    style:background={portrait === null ? accentColor(userId) : undefined}
  >
    {#if portrait}
      <img src={portrait} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(name(userId))}
    {/if}
  </span>
{/snippet}

{#snippet offerCard(offer: StageOffer)}
  <li class="offer">
    {@render face(offer.userId)}
    <span class="offer-text">
      <span class="offer-title">
        <strong>{name(offer.userId)}</strong>
        {invitation(offer)}
      </span>
      <span class="offer-note">
        <span class="ui-badge live">LIVE</span>
        <span>Rien ne s'affiche avant votre clic</span>
      </span>
    </span>
    <button
      type="button"
      class="button-primary watch"
      data-testid="stage-watch"
      data-user-id={offer.userId}
      data-source={offer.source}
      aria-label={`Regarder ${offer.source === "screen" ? "l'écran" : "la caméra"} de ${name(offer.userId)}`}
      onclick={() => showStream(offer.userId, offer.source)}
    >
      <Icon name="play" size={16} />
      <span>Regarder</span>
    </button>
  </li>
{/snippet}

{#if visible && $stageOpen}
  <section
    class="viewer"
    class:grid
    class:call={inCall}
    data-testid={inCall ? "call-stage" : "stream-viewer"}
    aria-label={inCall ? "Appel en cours" : "Scène de diffusion"}
  >
    <header class="stage-bar">
      <p class="stage-title">
        <Icon name={inCall ? "phone" : "screen"} size={16} />
        <strong>{inCall ? "Appel" : "Scène"}</strong>
        {#if place}
          <span class="stage-place">{place}</span>
        {/if}
      </p>
      <p class="stage-count" data-testid="stage-count">{summary}</p>
      <div class="stage-tools">
        {#if watchedCount > 1}
          <div class="segment" role="group" aria-label="Disposition de la scène">
            <button
              type="button"
              class="stage-button"
              aria-pressed={!grid}
              aria-label="Un flux en grand, les autres en vignettes"
              title="Un flux en grand"
              data-testid="stage-layout-focus"
              onclick={() => stageLayout.set("focus")}
            >
              <Icon name="layout" size={16} />
            </button>
            <button
              type="button"
              class="stage-button"
              aria-pressed={grid}
              aria-label="Tous les flux en grille"
              title="Grille"
              data-testid="stage-layout-grid"
              onclick={() => stageLayout.set("grid")}
            >
              <Icon name="grid" size={16} />
            </button>
          </div>
        {/if}
        <button
          type="button"
          class="stage-button"
          aria-label="Replier la scène"
          title="Replier la scène"
          data-testid="stage-collapse"
          onclick={toggleStage}
        >
          <Icon name="chevron-up" size={16} />
        </button>
      </div>
    </header>

    {#if inCall}
      <ul class="seats" data-testid="call-participants" aria-label="Participants de l'appel">
        {#each seats as seat (seat.userId)}
          {@const portrait = picture(seat.userId)}
          {@const badge = $app.soundboard.badges[seat.userId] ?? null}
          <li
            class="seat"
            class:speaking={seat.speaking}
            data-testid="call-participant"
            data-user-id={seat.userId}
            data-speaking={seat.speaking ? "true" : "false"}
          >
            <span class="seat-avatar">
              <span
                class="seat-face"
                class:speaking={seat.speaking}
                aria-hidden="true"
                style:background={portrait === null ? accentColor(seat.userId) : undefined}
              >
                {#if portrait}
                  <img src={portrait} alt="" loading="lazy" referrerpolicy="no-referrer" />
                {:else}
                  {initials(name(seat.userId))}
                {/if}
              </span>
              {#if badge !== null}
                <span class="sound-badge" data-testid="sound-badge" title={`Joue ${badge.name}`}>
                  {badge.emoji ?? "🔊"}
                </span>
              {/if}
            </span>
            <span class="seat-name">
              {name(seat.userId)}{seat.userId === selfId ? " (vous)" : ""}
            </span>
            <span class="seat-flags">
              {#if seat.presence.muted || seat.presence.serverMuted}
                <Icon name="mic-off" size={14} />
                <span class="sr-only">micro coupé</span>
              {/if}
              {#if seat.presence.deafened || seat.presence.serverDeafened}
                <Icon name="headphones-off" size={14} />
                <span class="sr-only">en sourdine</span>
              {/if}
              {#if seat.presence.streaming}
                <span class="ui-badge live">LIVE</span>
              {/if}
              {#if seat.presence.video}
                <span class="ui-badge accent">CAM</span>
              {/if}
              {#if seat.speaking}
                <span class="sr-only">parle</span>
              {/if}
              {#if badge !== null}
                <span class="sr-only">joue {badge.name}</span>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
      {#if alone}
        <p class="waiting" role="status" data-testid="call-waiting">
          <span>En attente des autres participants…</span>
          <button
            type="button"
            class="button-quiet"
            data-testid="call-ring-again"
            disabled={ringing}
            onclick={() => void ringAgain()}
          >
            <Icon name="phone-incoming" size={14} />
            <span>Faire sonner à nouveau</span>
          </button>
        </p>
      {/if}
    {/if}

    {#if watchedCount > 0}
      <div class="tiles" class:solo={watchedCount === 1}>
        {#each $app.watching as entry (streamKey(entry.userId, entry.source))}
          {@const key = streamKey(entry.userId, entry.source)}
          {@const main = key === focusedKey}
          {@const relayed = relayedVideo($app.voice, entry.userId)}
          <article
            class="tile"
            class:main
            use:idleControls={key}
            data-idle={idleTiles[key] === true ? "true" : undefined}
            data-testid="stream-tile"
            data-user-id={entry.userId}
            data-source={entry.source}
            data-focused={main}
            data-route={relayed ? "relay" : "direct"}
            data-held={entry.held ? "true" : "false"}
          >
            <div class="frame">
              <video use:play={entry.stream} autoplay muted playsinline data-testid="stream-video"></video>
              {#if entry.held}
                <p class="held" role="status" data-testid="stream-held">
                  <Icon name="refresh" size={16} />
                  <span>Connexion de {name(entry.userId)} perdue, le flux reprend tout seul…</span>
                </p>
              {/if}
              {#if !main}
                <button type="button" class="expand" data-testid="stream-focus" onclick={() => enlarge(entry)}>
                  <span class="sr-only">Afficher en grand</span>
                </button>
              {/if}
              <header class="caption">
                <span class="ui-badge live">LIVE</span>
                <span class="who">{name(entry.userId)} · {SOURCE_LABELS[entry.source]}</span>
                {#if relayed}
                  <span class="ui-badge relay" title={RELAY_NOTE} data-testid="stream-relayed">Relais</span>
                {/if}
              </header>
            </div>
            <div class="bar">
              <p class="stats" data-testid="stream-stats">{describe(stats[key] ?? null)}</p>
              {#if entry.source === "screen"}
                <label class="volume" title={`Volume du son de l'écran : ${streamVolume(entry.userId)} %`}>
                  <Icon name={streamVolume(entry.userId) === 0 ? "volume-off" : "volume"} size={14} />
                  <span class="sr-only">Volume du son de l'écran de {name(entry.userId)}</span>
                  <input
                    type="range"
                    min="0"
                    max="100"
                    step="5"
                    value={streamVolume(entry.userId)}
                    data-testid="stream-volume"
                    oninput={(event) => pickVolume(entry, event)}
                  />
                </label>
              {/if}
              <select
                class="quality"
                data-testid="stream-quality"
                aria-label="Qualité de réception"
                title={relayed ? RELAY_NOTE : "Qualité de réception"}
                disabled={relayed}
                value={entry.quality}
                onchange={(event) => pickQuality(entry, event)}
              >
                {#each QUALITIES as quality (quality)}
                  <option value={quality}>{QUALITY_LABELS[quality]}</option>
                {/each}
              </select>
              <button
                type="button"
                class="stage-button"
                aria-label="Plein écran"
                title="Plein écran"
                data-testid="stream-fullscreen"
                onclick={(event) => void fullscreen(event)}
              >
                <Icon name="fullscreen" size={16} />
              </button>
              <button
                type="button"
                class="stage-button stop"
                aria-label="Arrêter de regarder"
                title="Arrêter de regarder"
                data-testid="stream-stop"
                onclick={() => stopWatching(entry.userId, entry.source)}
              >
                <Icon name="close" size={16} />
              </button>
            </div>
          </article>
        {/each}
      </div>
    {/if}

    {#if pending.length > 0 || broadcasting}
      <ul class="offers" class:hero={watchedCount === 0} data-testid="stage-offers">
        {#each pending as offer (streamKey(offer.userId, offer.source))}
          {@render offerCard(offer)}
        {/each}
        {#if $app.voice.connected && $app.screenSharing}
          <li class="offer own">
            <span class="face glyph" aria-hidden="true"><Icon name="screen-share" size={18} /></span>
            <span class="offer-text">
              <span class="offer-title"><strong>Vous</strong> partagez votre écran</span>
              <span class="offer-note"><span>L'aperçu est dans le dock vocal</span></span>
            </span>
            <button type="button" class="button-quiet" onclick={() => void endScreenShare(true)}>Arrêter</button>
          </li>
        {/if}
        {#if $app.voice.connected && $app.cameraOn}
          <li class="offer own">
            <span class="face glyph" aria-hidden="true"><Icon name="camera" size={18} /></span>
            <span class="offer-text">
              <span class="offer-title"><strong>Votre caméra</strong> est allumée</span>
              <span class="offer-note"><span>L'aperçu est dans le dock vocal</span></span>
            </span>
            <button type="button" class="button-quiet" onclick={() => void endCamera(true)}>Couper</button>
          </li>
        {/if}
      </ul>
    {/if}

    {#if inCall}
      <div class="call-controls">
        <VoiceDock compact />
      </div>
    {/if}
  </section>
{:else if visible}
  <button type="button" class="stage-strip" data-testid="stage-expand" onclick={toggleStage}>
    <Icon name={inCall ? "phone" : "screen"} size={16} />
    <span>{inCall ? "Afficher l'appel" : "Afficher la scène"} · {summary}</span>
    <Icon name="chevron-down" size={16} />
  </button>
{/if}

<style>
  .viewer {
    --stage-cap: min(44vh, calc(100vh - 26rem));
    display: flex;
    flex: none;
    flex-direction: column;
    min-height: 0;
    max-height: 74vh;
    margin: 8px 12px 0;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-stage);
    color: var(--stage-text);
    color-scheme: dark;
    box-shadow: var(--shadow-md);
  }
  .stage-bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    min-height: 40px;
    padding: 0 12px;
  }
  .stage-title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 0;
    color: var(--stage-text);
    font-size: 0.8125rem;
  }
  .stage-place {
    overflow: hidden;
    color: var(--stage-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stage-count {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--stage-text-muted);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stage-tools,
  .segment {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }
  .segment {
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-md);
    background-color: var(--stage-control);
  }
  .stage-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: var(--stage-control);
    color: var(--stage-text);
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition),
      transform var(--transition);
  }
  .segment .stage-button {
    background-color: transparent;
    color: var(--stage-text-muted);
  }
  .stage-button:hover {
    background-color: var(--stage-control-hover);
    color: var(--stage-text);
  }
  .stage-button:active {
    transform: scale(0.94);
  }
  .segment .stage-button[aria-pressed="true"] {
    background-color: var(--stage-control-hover);
    color: var(--stage-text);
  }
  .stage-button.stop:hover {
    background-color: var(--danger);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 168px));
    justify-content: center;
    gap: 8px;
    min-height: 0;
    padding: 0 12px 12px;
    overflow-y: auto;
  }
  .tile {
    position: relative;
    min-width: 0;
    overflow: hidden;
    border: 1px solid var(--stage-border);
    border-radius: 10px;
    background-color: var(--surface-stage);
    transition:
      border-color var(--transition),
      box-shadow var(--transition);
  }
  .frame {
    position: relative;
    aspect-ratio: 16 / 9;
  }
  .tile.main {
    grid-row: 1;
    grid-column: 1 / -1;
    justify-self: center;
    width: min(100%, calc(var(--stage-cap) * 16 / 9));
    box-shadow: var(--stage-shadow);
  }
  .tile:not(.main):hover {
    border-color: var(--brand);
  }
  .viewer.grid .tiles {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .viewer.grid .tile.main {
    grid-row: auto;
    grid-column: auto;
    justify-self: stretch;
    width: auto;
    border-color: var(--brand);
    box-shadow: none;
  }
  video {
    display: block;
    width: 100%;
    height: 100%;
    background-color: var(--media-bg);
    object-fit: contain;
  }
  .expand {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: inherit;
    background-color: transparent;
    cursor: zoom-in;
  }
  .expand:focus-visible {
    outline-offset: -3px;
  }
  .caption {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: calc(100% - 16px);
    padding: 3px 8px 3px 3px;
    border-radius: var(--radius-pill);
    background-color: var(--stage-scrim);
    pointer-events: none;
  }
  .who {
    min-width: 0;
    overflow: hidden;
    color: var(--stage-text);
    font-size: 0.75rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ui-badge.relay {
    background-color: var(--stage-control-hover);
    color: var(--stage-text);
  }
  .bar {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    padding: 22px 10px 8px;
    background-color: transparent;
    background-image: var(--stage-bar-gradient);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--transition);
  }
  .bar > select,
  .bar > button {
    pointer-events: auto;
  }
  .tile:hover .bar,
  .tile:focus-within .bar {
    opacity: 1;
  }
  .stats {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--stage-text);
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tile:not(.main) .stats {
    position: absolute;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
  }
  .viewer.grid .tile:not(.main) .stats {
    position: static;
    width: auto;
    height: auto;
    clip-path: none;
  }
  .quality {
    flex: none;
    height: 1.75rem;
    padding: 0 6px;
    border: 1px solid var(--stage-border);
    border-radius: var(--radius-sm);
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .quality:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .offers {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding: 0 12px 12px;
    list-style: none;
  }
  .offers.hero {
    justify-content: center;
    padding: 6px 12px 16px;
  }
  .offer {
    display: flex;
    flex: 1 1 280px;
    align-items: center;
    gap: 10px;
    min-width: 0;
    max-width: 460px;
    padding: 8px 10px;
    border: 1px solid var(--stage-border);
    border-radius: var(--radius-lg);
    background-color: var(--stage-surface);
  }
  .face {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
    box-shadow:
      0 0 0 2px var(--stage-surface),
      0 0 0 4px var(--coral);
  }
  .face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .face.glyph {
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
    box-shadow: none;
  }
  .offer-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .offer-title {
    overflow: hidden;
    color: var(--stage-text);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .offer-note {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--stage-text-muted);
    font-size: 0.6875rem;
  }
  .offer-note > span:last-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .offer .button-quiet {
    flex: none;
    border-color: var(--stage-border);
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
  }
  .offer .button-quiet:hover:not(:disabled) {
    border-color: var(--stage-border);
    background-color: var(--stage-control-hover);
    color: var(--stage-text);
  }
  .watch {
    flex: none;
  }
  .seats {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    justify-content: center;
    gap: 14px;
    margin: 0;
    padding: 8px 12px 12px;
    list-style: none;
  }
  .seat {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    width: 6.5rem;
    min-width: 0;
  }
  .seat-avatar {
    position: relative;
    display: flex;
  }
  .sound-badge {
    position: absolute;
    right: -4px;
    bottom: -4px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    border: 2px solid var(--stage-surface);
    border-radius: 50%;
    background-color: var(--bg-floating);
    font-size: 0.875rem;
    animation: sound-pop 0.9s var(--ease) infinite alternate;
  }
  .held {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin: 0;
    padding: 12px;
    background-color: var(--stage-scrim);
    color: var(--stage-text);
    font-size: 0.8125rem;
    font-weight: 600;
    text-align: center;
  }
  .volume {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--stage-text);
  }
  .volume input {
    width: 5rem;
    accent-color: var(--emerald);
  }
  @keyframes sound-pop {
    from {
      transform: scale(1);
    }
    to {
      transform: scale(1.18);
    }
  }
  .seat-face {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 4rem;
    height: 4rem;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 1.125rem;
    font-weight: 700;
    box-shadow: 0 0 0 3px transparent;
    transition: box-shadow var(--transition);
  }
  .seat-face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .seat-face.speaking {
    box-shadow:
      0 0 0 3px var(--surface-stage),
      0 0 0 6px var(--emerald);
    animation: speak 1.4s var(--ease) infinite;
  }
  .seat-name {
    max-width: 100%;
    overflow: hidden;
    color: var(--stage-text);
    font-size: 0.8125rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .seat-flags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 1rem;
    color: var(--stage-text-muted);
  }
  .waiting {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 10px;
    margin: 0;
    padding: 0 12px 10px;
    color: var(--stage-text-muted);
    font-size: 0.8125rem;
  }
  .waiting .button-quiet {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-color: var(--stage-border);
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
  }
  .call-controls {
    display: flex;
    flex: none;
    justify-content: center;
    padding: 8px 12px 12px;
    border-top: 1px solid var(--stage-border);
  }
  @keyframes speak {
    0%,
    100% {
      box-shadow:
        0 0 0 3px var(--surface-stage),
        0 0 0 6px var(--emerald);
    }
    50% {
      box-shadow:
        0 0 0 3px var(--surface-stage),
        0 0 0 4px var(--emerald);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .seat-face.speaking,
    .sound-badge {
      animation: none;
    }
  }
  .stage-strip {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 2rem;
    margin: 8px 12px 0;
    padding: 4px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-stage);
    color: var(--stage-text);
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .stage-strip:hover {
    background-color: var(--stage-surface);
  }
  @media (hover: none) {
    .bar {
      opacity: 1;
    }
    .tile:not(.main) .bar {
      position: static;
      padding: 4px;
      background-image: none;
    }
    .tile[data-idle="true"] .bar {
      opacity: 0;
    }
    .tile[data-idle="true"] .bar > select,
    .tile[data-idle="true"] .bar > button {
      pointer-events: none;
    }
  }
  @media (max-width: 767px) {
    .viewer {
      --stage-cap: 46vh;
    }
    .stage-button,
    .quality {
      width: 44px;
      height: 44px;
    }
    .quality {
      width: auto;
    }
    .tiles,
    .viewer.grid .tiles {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .viewer.grid .tile.main {
      grid-column: 1 / -1;
    }
    .bar {
      gap: 4px;
    }
    .offer {
      flex-wrap: wrap;
    }
    .offer-title,
    .offer-note > span:last-child {
      white-space: normal;
    }
    .stage-strip {
      min-height: 44px;
      margin: 6px 8px 0;
    }
    .viewer {
      margin: 6px 8px 0;
    }
  }
</style>
