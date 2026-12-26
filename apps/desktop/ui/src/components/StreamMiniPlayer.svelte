<script lang="ts">
  import type { Id } from "../lib/api";
  import { streamTitle } from "../lib/cinema";
  import { displayName } from "../lib/format";
  import { app, findUser, streamKey } from "../lib/store";
  import { stopWatching } from "../lib/voiceSession";
  import { enableStreamSound, setStreamVolumeOf } from "../lib/voiceActions";
  import { mainKey, toggledVolume } from "../lib/stageGrid";
  import { expandStage } from "../lib/voiceDock";
  import Icon from "./Icon.svelte";

  const remembered = new Map<Id, number>();

  const keys = $derived($app.watching.map((entry) => streamKey(entry.userId, entry.source)));
  const shownKey = $derived(mainKey(keys, $app.focusedStream));
  const entry = $derived($app.watching.find((candidate) => streamKey(candidate.userId, candidate.source) === shownKey));
  const title = $derived(entry === undefined ? "" : streamTitle(entry.source, displayName(findUser($app, entry.userId), entry.userId)));
  const volume = $derived(entry === undefined ? 100 : ($app.streamVolumes[entry.userId] ?? 100));
  const extra = $derived(Math.max(keys.length - 1, 0));

  function play(node: HTMLVideoElement, stream: MediaStream | null) {
    const attach = (next: MediaStream | null): void => {
      if (node.srcObject !== next) {
        node.srcObject = next;
      }
      if (next !== null) {
        void node.play().catch(() => undefined);
      }
    };
    attach(stream);
    return {
      update: attach,
      destroy: () => {
        node.srcObject = null;
      },
    };
  }

  function toggleMute(): void {
    if (entry === undefined || entry.source !== "screen") {
      return;
    }
    const { next, remember } = toggledVolume(volume, remembered.get(entry.userId));
    if (remember === undefined) {
      remembered.delete(entry.userId);
    } else {
      remembered.set(entry.userId, remember);
    }
    setStreamVolumeOf(entry.userId, next);
  }

  function close(): void {
    if (entry !== undefined) {
      stopWatching(entry.userId, entry.source);
    }
  }
</script>

{#if entry !== undefined}
  <section class="mini" aria-label={`Lecteur réduit : ${title}`} data-testid="stream-mini" data-user-id={entry.userId} data-source={entry.source}>
    <div class="frame">
      <video use:play={entry.stream} autoplay muted playsinline data-testid="stream-mini-video"></video>
      <button
        type="button"
        class="hit"
        tabindex="-1"
        aria-label="Revenir à la vue complète"
        onclick={() => void expandStage()}
      ></button>
      <span class="live" aria-hidden="true">EN DIRECT</span>
      {#if extra > 0}
        <span class="extra" data-testid="stream-mini-extra">+{extra}</span>
      {/if}
      <div class="overlay">
        <p class="title" data-testid="stream-mini-title">{title}</p>
        <div class="actions">
          <button
            type="button"
            class="mini-button"
            aria-label="Revenir à la vue complète"
            title="Revenir à la vue complète"
            data-testid="stream-mini-expand"
            onclick={() => void expandStage()}
          >
            <Icon name="fullscreen" size={16} />
          </button>
          {#if entry.source === "screen" && $app.streamSoundBlocked}
            <button
              type="button"
              class="mini-button unblock"
              aria-label="Activer le son du stream"
              title="Activer le son du stream"
              data-testid="stream-mini-unblock"
              onclick={() => void enableStreamSound()}
            >
              <Icon name="volume-off" size={16} />
            </button>
          {/if}
          {#if entry.source === "screen"}
            <button
              type="button"
              class="mini-button"
              aria-label={volume === 0 ? "Rétablir le son du stream" : "Couper le son du stream"}
              aria-pressed={volume === 0}
              title={volume === 0 ? "Rétablir le son" : "Couper le son"}
              data-testid="stream-mini-mute"
              onclick={toggleMute}
            >
              <Icon name={volume === 0 ? "volume-off" : "volume"} size={16} />
            </button>
          {/if}
          <button
            type="button"
            class="mini-button close"
            aria-label={`Fermer le lecteur et arrêter de regarder : ${title}`}
            title="Fermer"
            data-testid="stream-mini-close"
            onclick={close}
          >
            <Icon name="close" size={16} />
          </button>
        </div>
      </div>
    </div>
  </section>
{/if}

<style>
  .mini {
    flex: none;
    padding: 8px 8px 0;
  }
  .frame {
    position: relative;
    overflow: hidden;
    aspect-ratio: 16 / 9;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-media-bg);
    box-shadow: var(--rcord-stage-shadow);
  }
  video {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background-color: transparent;
    cursor: pointer;
  }
  .live,
  .extra {
    position: absolute;
    top: 6px;
    z-index: 2;
    padding: 1px 6px;
    border-radius: var(--rcord-radius-sm);
    font-size: var(--rcord-font-size-2xs);
    font-weight: 800;
    letter-spacing: var(--rcord-letter-spacing-caps);
    pointer-events: none;
  }
  .live {
    left: 6px;
    background-color: var(--rcord-stage-live);
    color: var(--rcord-stage-live-text);
  }
  .extra {
    right: 6px;
    background-color: var(--rcord-stage-scrim);
    color: var(--rcord-stage-text);
  }
  .overlay {
    position: absolute;
    inset: 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 6px;
    background-color: var(--rcord-stage-scrim);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--rcord-transition);
  }
  .frame:hover .overlay,
  .frame:focus-within .overlay {
    opacity: 1;
  }
  .frame:hover .actions,
  .frame:focus-within .actions {
    pointer-events: auto;
  }
  .title {
    margin: 0;
    padding-left: 72px;
    overflow: hidden;
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-sm);
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .actions {
    display: flex;
    justify-content: center;
    gap: 8px;
  }
  .mini-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background-color: var(--rcord-stage-pill);
    color: var(--rcord-stage-text);
    cursor: pointer;
    transition: background-color var(--rcord-transition);
  }
  .mini-button.unblock {
    background-color: var(--rcord-accent);
    color: var(--rcord-text-on-accent);
  }
  .mini-button:hover {
    background-color: var(--rcord-stage-control-solid);
  }
  .mini-button.close:hover {
    background-color: var(--rcord-stage-leave);
    color: var(--rcord-stage-leave-text);
  }
  @media (hover: none) {
    .overlay {
      opacity: 1;
      background-color: transparent;
      background-image: var(--rcord-stage-bar-gradient);
    }
    .actions {
      pointer-events: auto;
    }
    .mini-button {
      width: 44px;
      height: 44px;
    }
  }
</style>
