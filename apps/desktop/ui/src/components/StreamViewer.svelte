<script lang="ts">
  import { app, focusStream, setStreamQuality, stopWatching, streamKey, streamStats } from "../lib/store";
  import type { WatchedStream } from "../lib/store";
  import type { Id, StreamQuality } from "../lib/api";
  import type { VideoStats } from "../lib/webrtc";

  const QUALITIES: StreamQuality[] = ["auto", "720p30", "1080p30"];
  const QUALITY_LABELS: Record<StreamQuality, string> = {
    auto: "Auto",
    "720p30": "720p",
    "1080p30": "1080p",
  };

  let stats = $state<Record<string, VideoStats | null>>({});

  const focused = $derived(
    $app.watching.find((entry) => streamKey(entry.userId, entry.source) === $app.focusedStream) ??
      $app.watching[0] ??
      null,
  );
  const others = $derived($app.watching.filter((entry) => entry !== focused));
  const watchedCount = $derived($app.watching.length);

  function name(userId: Id): string {
    const member = $app.members.find((entry) => entry.id === userId);
    return member?.display_name ?? member?.username ?? `Utilisateur ${userId}`;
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
    attach(stream);
    return {
      update: attach,
      destroy: () => {
        node.srcObject = null;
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

  async function fullscreen(event: MouseEvent): Promise<void> {
    const tile = (event.currentTarget as HTMLElement).closest(".tile");
    const target = tile?.querySelector("video") ?? tile;
    if (target instanceof HTMLElement && typeof target.requestFullscreen === "function") {
      await target.requestFullscreen().catch(() => undefined);
    }
  }

  $effect(() => {
    if (watchedCount === 0) {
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

{#snippet tile(entry: WatchedStream, main: boolean)}
  {@const key = streamKey(entry.userId, entry.source)}
  <article
    class="tile"
    class:main
    data-testid="stream-tile"
    data-user-id={entry.userId}
    data-source={entry.source}
    data-focused={main}
  >
    <video use:play={entry.stream} autoplay muted playsinline data-testid="stream-video"></video>
    <header>
      <span class="badge">EN DIRECT</span>
      <span class="who">{name(entry.userId)} · {entry.source === "screen" ? "écran" : "caméra"}</span>
    </header>
    <p class="stats" data-testid="stream-stats">{describe(stats[key] ?? null)}</p>
    <div class="actions">
      {#if !main}
        <button type="button" data-testid="stream-focus" onclick={() => focusStream(entry.userId, entry.source)}>
          Afficher en grand
        </button>
      {/if}
      <select
        data-testid="stream-quality"
        aria-label="Qualité de réception"
        value={entry.quality}
        onchange={(event) => pickQuality(entry, event)}
      >
        {#each QUALITIES as quality (quality)}
          <option value={quality}>{QUALITY_LABELS[quality]}</option>
        {/each}
      </select>
      <button type="button" data-testid="stream-fullscreen" onclick={(event) => void fullscreen(event)}>
        Plein écran
      </button>
      <button
        type="button"
        class="stop"
        data-testid="stream-stop"
        onclick={() => stopWatching(entry.userId, entry.source)}
      >
        Arrêter de regarder
      </button>
    </div>
  </article>
{/snippet}

{#if $app.watching.length > 0}
  <section class="viewer" data-testid="stream-viewer" aria-label="Streams regardés">
    {#if focused}
      {@render tile(focused, true)}
    {/if}
    {#if others.length > 0}
      <div class="thumbs">
        {#each others as entry (streamKey(entry.userId, entry.source))}
          {@render tile(entry, false)}
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .viewer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 60vh;
    padding: 8px 12px;
    overflow: auto;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-deep);
  }
  .thumbs {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 8px;
  }
  .tile {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  video {
    width: 100%;
    max-height: 40vh;
    border-radius: 6px;
    background: var(--media-bg);
    object-fit: contain;
  }
  .tile:not(.main) video {
    max-height: 120px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.75rem;
  }
  .badge {
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.625rem;
    font-weight: 700;
  }
  .stats {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  button,
  select {
    padding: 3px 8px;
    border: 0;
    border-radius: 4px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    cursor: pointer;
  }
  button.stop {
    background: var(--danger);
  }
</style>
