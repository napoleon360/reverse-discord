<script lang="ts">
  import type { Id } from "../lib/api";
  import { STRIP_STORAGE_KEY, readStripOpen, writeStripOpen } from "../lib/cinema";
  import { openContextMenu } from "../lib/contextMenu";
  import { accentColor, avatarPicture, compareIds, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app, findUser, hearsSpeech, inLocalSet } from "../lib/store";
  import type { VoicePresence } from "../lib/store";
  import { scrollFocus } from "../lib/scrollFocus";
  import { showStream } from "../lib/stageActions";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id | null };

  type Seat = {
    userId: Id;
    presence: VoicePresence;
    speaking: boolean;
    camera: MediaStream | null;
    watchingScreen: boolean;
  };

  let { channelId }: Props = $props();

  let open = $state(readStripOpen(() => window.localStorage.getItem(STRIP_STORAGE_KEY)));

  function menu(event: MouseEvent, userId: Id): void {
    if (channelId !== null) {
      openContextMenu(event, { kind: "voice-member", userId, channelId });
    }
  }

  const selfId = $derived($app.user?.id ?? null);
  const seats = $derived.by((): Seat[] => {
    if (channelId === null) {
      return [];
    }
    return Object.entries($app.voiceStates)
      .filter(([, presence]) => presence.channelId === channelId)
      .map(([userId, presence]) => {
        const watchedCamera = $app.watching.find((entry) => entry.userId === userId && entry.source === "camera");
        const ownCamera = userId === selfId && $app.cameraOn ? $app.localVideo.camera : null;
        return {
          userId,
          presence,
          speaking: hearsSpeech($app, userId) && !presence.muted && !presence.serverMuted,
          camera: ownCamera ?? watchedCamera?.stream ?? null,
          watchingScreen: $app.watching.some((entry) => entry.userId === userId && entry.source === "screen"),
        };
      })
      .sort((left, right) => compareIds(left.userId, right.userId));
  });

  function name(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function toggle(): void {
    open = !open;
    writeStripOpen((value) => window.localStorage.setItem(STRIP_STORAGE_KEY, value), open);
  }

  function attach(node: HTMLVideoElement, stream: MediaStream) {
    const assign = (next: MediaStream): void => {
      if (node.srcObject !== next) {
        node.srcObject = next;
      }
      void node.play().catch(() => undefined);
    };
    assign(stream);
    return {
      update: assign,
      destroy: () => {
        node.srcObject = null;
      },
    };
  }
</script>

<div class="participants" class:open data-testid="stage-participants" data-open={open ? "true" : "false"}>
  <button
    type="button"
    class="strip-toggle"
    aria-expanded={open}
    aria-controls="stage-participant-strip"
    data-testid="stage-participants-toggle"
    onclick={toggle}
  >
    <Icon name="users" size={16} />
    <span>{open ? "Masquer les participants" : "Afficher les participants"}</span>
    <span class="count" aria-label={`${seats.length} participant${seats.length > 1 ? "s" : ""}`}>{seats.length}</span>
    <Icon name={open ? "chevron-down" : "chevron-up"} size={16} />
  </button>
  {#if open}
    <div class="strip-scroll" use:scrollFocus={"Défilement des participants"}>
      <ul id="stage-participant-strip" class="strip" data-testid="stage-participant-list" aria-label="Participants du vocal">
        {#each seats as seat (seat.userId)}
          {@const portrait = avatarPicture(findUser($app, seat.userId)?.avatar_url, { motion: $motion, hovering: seat.speaking })}
          <li
            class="seat"
            class:speaking={seat.speaking}
            data-testid="stage-participant"
            data-user-id={seat.userId}
            data-speaking={seat.speaking ? "true" : "false"}
            data-camera={seat.camera !== null ? "true" : "false"}
            oncontextmenu={(event) => menu(event, seat.userId)}
          >
            <div class="vignette">
              {#if seat.camera !== null}
                <video use:attach={seat.camera} autoplay muted playsinline data-testid="stage-participant-video"></video>
              {:else}
                <span
                  class="face"
                  aria-hidden="true"
                  style:background={portrait === null ? accentColor(seat.userId) : undefined}
                >
                  {#if portrait}
                    <img src={portrait} alt="" loading="lazy" referrerpolicy="no-referrer" />
                  {:else}
                    {initials(name(seat.userId))}
                  {/if}
                </span>
              {/if}
              <span class="flags">
                {#if seat.presence.muted || seat.presence.serverMuted}
                  <span class="flag" data-testid="stage-participant-muted"><Icon name="mic-off" size={12} /></span>
                  <span class="sr-only">micro coupé</span>
                {/if}
                {#if seat.presence.deafened || seat.presence.serverDeafened}
                  <span class="flag" data-testid="stage-participant-deafened"><Icon name="headphones-off" size={12} /></span>
                  <span class="sr-only">en sourdine</span>
                {/if}
              </span>
              {#if seat.presence.streaming}
                <span class="ui-badge live corner">LIVE</span>
              {/if}
            </div>
            <span class="seat-name">
              {name(seat.userId)}{seat.userId === selfId ? " (vous)" : ""}
              {#if seat.speaking}
                <span class="sr-only">, parle</span>
              {/if}
            </span>
            {#if seat.userId !== selfId && ((seat.presence.streaming && !seat.watchingScreen) || (seat.presence.video && seat.camera === null))}
              <span class="watch-row">
                {#if seat.presence.streaming && !seat.watchingScreen}
                  <button
                    type="button"
                    class="watch"
                    data-testid="stage-participant-watch-screen"
                    aria-label={`Regarder l'écran de ${name(seat.userId)}`}
                    onclick={() => showStream(seat.userId, "screen")}
                  >
                    <Icon name="screen" size={12} />
                  </button>
                {/if}
                {#if seat.presence.video && seat.camera === null && !inLocalSet($app, "videoBlocked", seat.userId)}
                  <button
                    type="button"
                    class="watch"
                    data-testid="stage-participant-watch-camera"
                    aria-label={`Regarder la caméra de ${name(seat.userId)}`}
                    onclick={() => showStream(seat.userId, "camera")}
                  >
                    <Icon name="camera" size={12} />
                  </button>
                {/if}
              </span>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  {/if}
</div>

<style>
  .participants {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 6px 12px 10px;
  }
  .strip-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 1.875rem;
    padding: 0 12px;
    border: 1px solid var(--rcord-stage-border);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-stage-control);
    color: var(--rcord-stage-text);
    font: inherit;
    font-size: var(--rcord-font-size-md);
    font-weight: 600;
    cursor: pointer;
    transition: background-color var(--rcord-transition);
  }
  .strip-toggle:hover {
    background-color: var(--rcord-stage-control-hover);
  }
  .count {
    min-width: 1.25rem;
    padding: 0 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-stage-control-solid);
    font-size: var(--rcord-font-size-sm);
    text-align: center;
  }
  .strip-scroll {
    max-width: 100%;
    overflow-x: auto;
  }
  .strip {
    display: flex;
    flex-wrap: nowrap;
    justify-content: center;
    gap: 10px;
    box-sizing: border-box;
    width: max-content;
    min-width: 100%;
    margin: 0;
    padding: 2px 2px 4px;
    list-style: none;
  }
  .seat {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 7.5rem;
    min-width: 0;
  }
  .vignette {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-stage-surface);
    box-shadow: 0 0 0 2px transparent;
    transition: box-shadow var(--rcord-transition);
  }
  .seat.speaking .vignette {
    box-shadow: 0 0 0 2px var(--rcord-stage-speaking);
  }
  .vignette video {
    width: 100%;
    height: 100%;
    background-color: var(--rcord-media-bg);
    object-fit: cover;
  }
  .face {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.5rem;
    height: 2.5rem;
    overflow: hidden;
    border-radius: 50%;
    color: var(--rcord-text-on-accent);
    font-size: var(--rcord-font-size-md);
    font-weight: 700;
    box-shadow: 0 0 0 2px transparent;
    transition: box-shadow var(--rcord-transition);
  }
  .seat.speaking .face {
    box-shadow:
      0 0 0 2px var(--rcord-stage-surface),
      0 0 0 4px var(--rcord-stage-speaking);
  }
  .face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .flags {
    position: absolute;
    right: 4px;
    bottom: 4px;
    display: flex;
    gap: 3px;
  }
  .flag {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.25rem;
    height: 1.25rem;
    border-radius: 50%;
    background-color: var(--rcord-stage-scrim);
    color: var(--rcord-stage-text);
  }
  .corner {
    position: absolute;
    top: 4px;
    left: 4px;
    background-color: var(--rcord-stage-live);
    color: var(--rcord-stage-live-text);
  }
  .seat-name {
    max-width: 100%;
    overflow: hidden;
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-sm);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .watch-row {
    display: flex;
    gap: 4px;
  }
  .watch {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.5rem;
    padding: 0;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-stage-control);
    color: var(--rcord-stage-text);
    cursor: pointer;
  }
  .watch:hover {
    background-color: var(--rcord-stage-control-hover);
  }
  @media (prefers-reduced-motion: reduce) {
    .vignette,
    .face {
      transition: none;
    }
  }
  @media (max-width: 767px) {
    .strip-toggle,
    .watch {
      min-height: 44px;
    }
    .watch {
      width: 44px;
    }
    .strip {
      justify-content: flex-start;
    }
  }
</style>
