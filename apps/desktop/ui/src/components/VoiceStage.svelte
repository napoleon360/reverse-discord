<script lang="ts">
  import type { Id, StreamQuality, VideoSource } from "../lib/api";
  import { displayName } from "../lib/format";
  import {
    app,
    findUser,
    focusStream,
    setStreamQuality,
    setStreamVolumeOf,
    setUserVolume,
    STREAM_VOLUME_MAX,
    stopWatching,
    streamKey,
    streamStats,
    VOLUME_PERCENT_MAX,
  } from "../lib/store";
  import type { WatchedStream } from "../lib/store";
  import { relayedVideo, stageLayout, stageOpen } from "../lib/voiceDock";
  import { gridColumns, mainKey, stageSlots, toggledVolume } from "../lib/stageGrid";
  import { closePip, openPip, pipKey, pipSupported, refreshPip } from "../lib/streamPip";
  import type { PipControls, PipTarget } from "../lib/streamPip";
  import type { VideoStats } from "../lib/webrtc";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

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
  const videos = new Map<string, HTMLVideoElement>();
  const remembered = new Map<string, number>();
  const canPip = pipSupported();

  const entries = $derived(new Map($app.watching.map((entry) => [streamKey(entry.userId, entry.source), entry])));
  const keys = $derived([...entries.keys()]);
  const grid = $derived($stageLayout === "grid" && keys.length > 1);
  const slots = $derived(stageSlots(keys, $app.focusedStream, grid ? "grid" : "focus"));
  const pinned = $derived(grid ? null : mainKey(keys, $app.focusedStream));
  const columns = $derived(grid ? gridColumns(keys.length) : 1);

  function name(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function play(node: HTMLVideoElement, entry: { key: string; stream: MediaStream | null }) {
    const attach = (next: { key: string; stream: MediaStream | null }): void => {
      videos.set(next.key, node);
      if (node.srcObject !== next.stream) {
        node.srcObject = next.stream;
      }
      if (next.stream !== null) {
        void node.play().catch(() => undefined);
      }
    };
    const enlarge = (): void => {
      void node.requestFullscreen().catch(() => undefined);
    };
    attach(entry);
    node.addEventListener("dblclick", enlarge);
    return {
      update: attach,
      destroy: () => {
        node.removeEventListener("dblclick", enlarge);
        if (videos.get(entry.key) === node) {
          videos.delete(entry.key);
        }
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

  function pickQuality(entry: WatchedStream, value: StreamQuality): void {
    setStreamQuality(entry.userId, entry.source, QUALITIES.includes(value) ? value : "auto");
  }

  function volumeOf(entry: WatchedStream): number {
    return entry.source === "screen" ? ($app.streamVolumes[entry.userId] ?? 100) : ($app.userVolumes[entry.userId] ?? 100);
  }

  function volumeMax(entry: WatchedStream): number {
    return entry.source === "screen" ? STREAM_VOLUME_MAX : VOLUME_PERCENT_MAX;
  }

  function setVolume(entry: WatchedStream, percent: number): void {
    if (entry.source === "screen") {
      setStreamVolumeOf(entry.userId, percent);
    } else {
      setUserVolume(entry.userId, percent);
    }
  }

  function volumeLabel(entry: WatchedStream): string {
    return entry.source === "screen" ? `Volume du son de l'écran de ${name(entry.userId)}` : `Volume de ${name(entry.userId)}`;
  }

  function pin(entry: WatchedStream): void {
    focusStream(entry.userId, entry.source);
    stageLayout.set("focus");
  }

  function unpin(): void {
    stageLayout.set("grid");
  }

  async function fullscreen(key: string): Promise<void> {
    const target = videos.get(key) ?? null;
    if (target !== null && typeof target.requestFullscreen === "function") {
      await target.requestFullscreen().catch(() => undefined);
    }
  }

  function pipTarget(key: string, entry: WatchedStream): PipTarget | null {
    if (entry.stream === null) {
      return null;
    }
    return {
      key,
      title: `${name(entry.userId)} · ${SOURCE_LABELS[entry.source]}`,
      stream: entry.stream,
      video: videos.get(key) ?? null,
      muted: volumeOf(entry) === 0,
    };
  }

  function pipControls(key: string): PipControls {
    return {
      toggleMute: () => {
        const entry = entries.get(key);
        if (entry === undefined) {
          return true;
        }
        const { next, remember } = toggledVolume(volumeOf(entry), remembered.get(key));
        if (remember === undefined) {
          remembered.delete(key);
        } else {
          remembered.set(key, remember);
        }
        setVolume(entry, next);
        return next === 0;
      },
      returnToApp: () => {
        const entry = entries.get(key);
        if (entry !== undefined) {
          focusStream(entry.userId, entry.source);
        }
        stageOpen.set(true);
      },
    };
  }

  async function togglePip(key: string, entry: WatchedStream): Promise<void> {
    if ($pipKey === key) {
      closePip();
      return;
    }
    const target = pipTarget(key, entry);
    if (target !== null) {
      await openPip(target, pipControls(key));
    }
  }

  $effect(() => {
    const current = $pipKey;
    if (current === null) {
      return;
    }
    const entry = entries.get(current);
    if (entry === undefined || entry.stream === null) {
      closePip();
      return;
    }
    const target = pipTarget(current, entry);
    if (target !== null) {
      refreshPip(target, pipControls(current));
    }
  });

  $effect(() => {
    if (keys.length === 0 || !$stageOpen) {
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

{#if keys.length > 0}
  <div
    class="tiles"
    class:solo={keys.length === 1}
    class:grid
    style:--stage-columns={columns}
    data-testid="voice-stage"
    data-layout={grid ? "grid" : "focus"}
    data-count={keys.length}
  >
    {#each slots as slot (slot.key)}
      {@const entry = entries.get(slot.key)}
      {#if entry}
        {@const relayed = relayedVideo($app.voice, entry.userId)}
        {@const volume = volumeOf(entry)}
        <article
          class="tile"
          class:main={slot.main}
          use:idleControls={slot.key}
          data-idle={idleTiles[slot.key] === true ? "true" : undefined}
          data-testid="stream-tile"
          data-user-id={entry.userId}
          data-source={entry.source}
          data-focused={slot.main}
          data-pinned={pinned === slot.key ? "true" : "false"}
          data-pip={$pipKey === slot.key ? "true" : "false"}
          data-route={relayed ? "relay" : "direct"}
          data-held={entry.held ? "true" : "false"}
        >
          <div class="frame">
            <video use:play={{ key: slot.key, stream: entry.stream }} autoplay muted playsinline data-testid="stream-video"></video>
            {#if entry.held}
              <p class="held" role="status" data-testid="stream-held">
                <Icon name="refresh" size={16} />
                <span>Connexion de {name(entry.userId)} perdue, le flux reprend tout seul…</span>
              </p>
            {/if}
            {#if $pipKey === slot.key}
              <p class="away" data-testid="stream-in-pip">
                <Icon name="pip" size={16} />
                <span>Affiché en incrustation</span>
              </p>
            {/if}
            {#if !slot.main && !grid}
              <button type="button" class="expand" data-testid="stream-focus" onclick={() => pin(entry)}>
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
            <p class="stats" data-testid="stream-stats">{describe(stats[slot.key] ?? null)}</p>
            <label class="volume" title={`${volumeLabel(entry)} : ${volume} %`}>
              <Icon name={volume === 0 ? "volume-off" : "volume"} size={14} />
              <span class="sr-only">{volumeLabel(entry)}</span>
              <input
                type="range"
                min="0"
                max={volumeMax(entry)}
                step="5"
                value={volume}
                data-testid="stream-volume"
                oninput={(event) => setVolume(entry, Number((event.currentTarget as HTMLInputElement).value))}
              />
            </label>
            <span class="quality" title={relayed ? RELAY_NOTE : "Qualité de réception"}>
              <RcordSelect
                testid="stream-quality"
                label="Qualité de réception"
                compact
                block={false}
                disabled={relayed}
                value={entry.quality}
                options={QUALITIES.map((quality) => ({ value: quality, label: QUALITY_LABELS[quality] }))}
                onchange={(value) => pickQuality(entry, value)}
              />
            </span>
            {#if keys.length > 1}
              {#if pinned === slot.key}
                <button
                  type="button"
                  class="stage-button"
                  aria-label="Revenir à la grille partagée"
                  title="Revenir à la grille"
                  data-testid="stream-unpin"
                  onclick={unpin}
                >
                  <Icon name="grid" size={16} />
                </button>
              {:else}
                <button
                  type="button"
                  class="stage-button"
                  aria-label={`Épingler le flux de ${name(entry.userId)} en grand`}
                  title="Épingler en grand"
                  data-testid="stream-pin"
                  onclick={() => pin(entry)}
                >
                  <Icon name="pin" size={16} />
                </button>
              {/if}
            {/if}
            {#if canPip}
              <button
                type="button"
                class="stage-button"
                aria-label={$pipKey === slot.key ? "Fermer l'incrustation" : "Incrustation (image dans l'image)"}
                aria-pressed={$pipKey === slot.key}
                title="Image dans l'image"
                data-testid="stream-pip"
                onclick={() => void togglePip(slot.key, entry)}
              >
                <Icon name="pip" size={16} />
              </button>
            {/if}
            <button
              type="button"
              class="stage-button"
              aria-label="Plein écran"
              title="Plein écran"
              data-testid="stream-fullscreen"
              onclick={() => void fullscreen(slot.key)}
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
      {/if}
    {/each}
  </div>
{/if}

<style>
  .tiles {
    --stage-columns: 1;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 168px));
    justify-content: center;
    gap: 8px;
    min-height: 0;
    padding: 0 12px 12px;
    overflow-y: auto;
  }
  .tiles.grid {
    grid-template-columns: repeat(var(--stage-columns), minmax(0, 1fr));
    justify-content: stretch;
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
  .tiles.grid .tile {
    width: auto;
  }
  .tiles.grid .frame {
    max-height: calc(var(--stage-cap) / 2);
    margin-inline: auto;
    aspect-ratio: 16 / 9;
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
  .held,
  .away {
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
  .away {
    pointer-events: none;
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
  .bar > .quality,
  .bar > .volume,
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
  .tiles.grid .tile .stats {
    position: static;
    width: auto;
    height: auto;
    clip-path: none;
  }
  .quality {
    display: inline-flex;
    flex: none;
    max-width: 9rem;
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
  .stage-button:hover {
    background-color: var(--stage-control-hover);
  }
  .stage-button:active {
    transform: scale(0.94);
  }
  .stage-button[aria-pressed="true"] {
    background-color: var(--brand);
  }
  .stage-button.stop:hover {
    background-color: var(--danger);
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
    .tile[data-idle="true"] .bar > .quality,
    .tile[data-idle="true"] .bar > .volume,
    .tile[data-idle="true"] .bar > button {
      pointer-events: none;
    }
  }
  @media (max-width: 767px) {
    .stage-button,
    .quality {
      width: 44px;
      height: 44px;
    }
    .quality {
      width: auto;
    }
    .tiles,
    .tiles.grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .tile.main {
      grid-column: 1 / -1;
    }
    .bar {
      gap: 4px;
      flex-wrap: wrap;
    }
  }
</style>
