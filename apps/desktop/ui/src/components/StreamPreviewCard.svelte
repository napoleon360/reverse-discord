<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import type { Id } from "../lib/api";
  import { callSealed } from "../lib/callSeal";
  import { portal } from "../lib/portal";
  import { app } from "../lib/store";
  import { loadStreamPreview } from "../lib/streamPreview";
  import { PREVIEW_MAX_HEIGHT, PREVIEW_MAX_WIDTH, PREVIEW_PERIOD_MS, previewAge } from "../lib/voicePro";

  type Props = { channelId: Id; userId: Id; name: string; anchor: HTMLElement };

  const GAP = 10;
  const MARGIN = 8;
  const CARD_HEIGHT = PREVIEW_MAX_HEIGHT + 40;

  let { channelId, userId, name, anchor }: Props = $props();

  let url = $state<string | null>(null);
  let capturedAt = $state<number | null>(null);
  let loading = $state(true);
  let missing = $state(false);
  let left = $state(0);
  let top = $state(0);
  let timer: ReturnType<typeof setInterval> | null = null;
  let closed = false;

  const target = untrack(() => ({ channelId, userId, anchor }));
  const sealed = $derived(callSealed($app, channelId) || ($app.voice.encrypted === true && $app.voice.channelId === channelId));

  function place(): void {
    const box = target.anchor.getBoundingClientRect();
    const width = PREVIEW_MAX_WIDTH + 16;
    left = Math.min(box.right + GAP, window.innerWidth - width - MARGIN);
    top = Math.max(MARGIN, Math.min(box.top - CARD_HEIGHT / 2, window.innerHeight - CARD_HEIGHT - MARGIN));
  }

  async function refresh(): Promise<void> {
    if (sealed) {
      loading = false;
      return;
    }
    const loaded = await loadStreamPreview(target.channelId, target.userId);
    if (closed) {
      if (loaded !== null) {
        URL.revokeObjectURL(loaded.url);
      }
      return;
    }
    loading = false;
    if (loaded === null) {
      missing = url === null;
      return;
    }
    if (url !== null) {
      URL.revokeObjectURL(url);
    }
    url = loaded.url;
    capturedAt = loaded.capturedAt;
    missing = false;
  }

  onMount(() => {
    place();
    void refresh();
    timer = setInterval(() => void refresh(), PREVIEW_PERIOD_MS);
  });

  onDestroy(() => {
    closed = true;
    if (timer !== null) {
      clearInterval(timer);
    }
    if (url !== null) {
      URL.revokeObjectURL(url);
    }
  });
</script>

<div
  class="ui-card card"
  role="tooltip"
  style:left={`${left}px`}
  style:top={`${top}px`}
  data-testid="stream-preview-card"
  use:portal
>
  <div class="frame" style:width={`${PREVIEW_MAX_WIDTH}px`} style:height={`${PREVIEW_MAX_HEIGHT}px`}>
    {#if sealed}
      <p class="state" data-testid="stream-preview-sealed">Pas d'aperçu : cet appel est chiffré, le serveur ne voit pas cet écran.</p>
    {:else if url !== null}
      <img src={url} alt={`Aperçu de l'écran partagé par ${name}`} data-testid="stream-preview-image" />
      <span class="ui-badge live">LIVE</span>
    {:else if loading}
      <p class="state">Chargement de l'aperçu…</p>
    {:else if missing}
      <p class="state" data-testid="stream-preview-missing">Pas encore d'aperçu pour ce direct.</p>
    {/if}
  </div>
  <p class="caption">
    <strong>{name}</strong>
    <span>{previewAge(capturedAt, Date.now() / 1000)}</span>
  </p>
</div>

<style>
  .card {
    position: fixed;
    z-index: calc(var(--z-popover) + 30);
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    pointer-events: none;
    animation: appear 120ms ease-out;
  }
  .frame {
    position: relative;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .live {
    position: absolute;
    top: 6px;
    left: 6px;
  }
  .state {
    margin: 0;
    padding: 0 12px;
    color: var(--rcord-text-faint);
    text-align: center;
  }
  .caption {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .caption strong {
    overflow: hidden;
    color: var(--rcord-text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .card {
      animation: none;
    }
  }
</style>
