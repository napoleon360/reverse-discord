<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Id } from "../lib/api";
  import { streamTitle } from "../lib/cinema";
  import { openContextMenu } from "../lib/contextMenu";
  import { displayName } from "../lib/format";
  import { app, findUser, streamKey } from "../lib/store";
  import { focusStream } from "../lib/voiceSession";
  import { gridColumns, mainKey, stageSlots } from "../lib/stageGrid";
  import { pipKey } from "../lib/streamPip";
  import { relayedVideo, stageLayout } from "../lib/stageActions";
  import Icon from "./Icon.svelte";

  type Props = { videos: Map<string, HTMLVideoElement>; onfullscreen: () => void; overlay?: Snippet };

  let { videos, onfullscreen, overlay }: Props = $props();

  const RELAY_NOTE = "Ce flux passe par le serveur : une seule qualité est disponible";

  const entries = $derived(new Map($app.watching.map((entry) => [streamKey(entry.userId, entry.source), entry])));
  const keys = $derived([...entries.keys()]);
  const grid = $derived($stageLayout === "grid" && keys.length > 1);
  const slots = $derived(stageSlots(keys, $app.focusedStream, grid ? "grid" : "focus"));
  const focused = $derived(mainKey(keys, $app.focusedStream));
  const columns = $derived(grid ? gridColumns(keys.length) : 1);

  function name(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function menu(event: MouseEvent, userId: Id): void {
    const channelId = $app.voice.channelId;
    if (channelId !== null) {
      openContextMenu(event, { kind: "voice-member", userId, channelId });
    }
  }

  function play(node: HTMLVideoElement, entry: { key: string; stream: MediaStream | null }) {
    let current = entry;
    const attach = (next: { key: string; stream: MediaStream | null }): void => {
      if (videos.get(current.key) === node && current.key !== next.key) {
        videos.delete(current.key);
      }
      current = next;
      videos.set(next.key, node);
      if (node.srcObject !== next.stream) {
        node.srcObject = next.stream;
      }
      if (next.stream !== null) {
        void node.play().catch(() => undefined);
      }
    };
    attach(entry);
    node.addEventListener("dblclick", onfullscreen);
    return {
      update: attach,
      destroy: () => {
        node.removeEventListener("dblclick", onfullscreen);
        if (videos.get(current.key) === node) {
          videos.delete(current.key);
        }
        node.srcObject = null;
      },
    };
  }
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
    {#if grid}
      {@render overlay?.()}
    {/if}
    {#each slots as slot (slot.key)}
      {@const entry = entries.get(slot.key)}
      {#if entry}
        {@const relayed = relayedVideo($app.voice, entry.userId)}
        <article
          class="tile"
          class:main={slot.main}
          class:selected={grid && focused === slot.key}
          data-testid="stream-tile"
          data-user-id={entry.userId}
          data-source={entry.source}
          data-focused={slot.main || (grid && focused === slot.key)}
          data-pip={$pipKey === slot.key ? "true" : "false"}
          data-route={relayed ? "relay" : "direct"}
          data-held={entry.held ? "true" : "false"}
          oncontextmenu={(event) => menu(event, entry.userId)}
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
            {#if !slot.main}
              <button
                type="button"
                class="expand"
                data-testid="stream-focus"
                aria-pressed={grid ? focused === slot.key : undefined}
                onclick={() => focusStream(entry.userId, entry.source)}
              >
                <span class="sr-only">Mettre en avant : {streamTitle(entry.source, name(entry.userId))}</span>
              </button>
            {/if}
            {#if slot.main && !grid}
              {@render overlay?.()}
            {/if}
            {#if !slot.main || grid}
              <span class="caption">
                <span class="ui-badge live">EN DIRECT</span>
                <span class="who">{streamTitle(entry.source, name(entry.userId))}</span>
                {#if relayed}
                  <span class="relay" title={RELAY_NOTE}>Relais</span>
                {/if}
              </span>
            {/if}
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
    grid-template-columns: repeat(auto-fill, minmax(132px, 176px));
    justify-content: center;
    gap: 8px;
    min-height: 0;
  }
  .tiles.grid {
    position: relative;
    grid-template-columns: repeat(var(--stage-columns), minmax(0, 1fr));
    justify-content: stretch;
    padding: 56px 0 64px;
  }
  .tile {
    position: relative;
    min-width: 0;
    overflow: hidden;
    border: 1px solid var(--rcord-stage-border);
    border-radius: 10px;
    background-color: var(--rcord-surface-stage);
    transition:
      border-color var(--rcord-transition),
      box-shadow var(--rcord-transition);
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
    border-color: transparent;
    border-radius: var(--rcord-radius-lg);
    box-shadow: var(--rcord-stage-shadow);
  }
  .tile:not(.main):hover,
  .tile.selected {
    border-color: var(--rcord-brand);
  }
  .tiles.grid .tile {
    width: auto;
  }
  .tiles.grid .frame {
    max-height: calc(var(--stage-cap) / 2);
    margin-inline: auto;
  }
  video {
    display: block;
    width: 100%;
    height: 100%;
    background-color: var(--rcord-media-bg);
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
    cursor: pointer;
  }
  .expand:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -3px;
  }
  .caption {
    position: absolute;
    bottom: 6px;
    left: 6px;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: calc(100% - 12px);
    padding: 3px 8px 3px 3px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-stage-scrim);
    pointer-events: none;
  }
  .caption .ui-badge.live {
    background-color: var(--rcord-stage-live);
    color: var(--rcord-stage-live-text);
  }
  .who {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-sm);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .relay {
    flex: none;
    padding: 1px 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-stage-control-hover);
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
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
    background-color: var(--rcord-stage-scrim);
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-md);
    font-weight: 600;
    text-align: center;
  }
  .away {
    pointer-events: none;
  }
  @media (max-width: 767px) {
    .tiles,
    .tiles.grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .tile.main {
      grid-column: 1 / -1;
    }
  }
</style>
