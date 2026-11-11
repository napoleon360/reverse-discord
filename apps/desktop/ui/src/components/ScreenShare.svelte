<script lang="ts">
  import { onDestroy } from "svelte";
  import { setScreenSharing } from "../lib/store";
  import { startScreenShare, stopStream } from "../lib/webrtc";

  let stream = $state<MediaStream | null>(null);
  let video = $state<HTMLVideoElement | undefined>(undefined);
  let failure = $state<string | null>(null);
  let starting = $state(false);

  function stop(): void {
    stopStream(stream);
    stream = null;
    setScreenSharing(false);
  }

  async function start(): Promise<void> {
    if (starting || stream !== null) {
      return;
    }
    starting = true;
    failure = null;
    try {
      const captured = await startScreenShare();
      for (const track of captured.getVideoTracks()) {
        track.addEventListener("ended", stop, { once: true });
      }
      stream = captured;
      setScreenSharing(true);
    } catch (error) {
      failure = error instanceof Error ? error.message : "Partage d'écran refusé";
    } finally {
      starting = false;
    }
  }

  $effect(() => {
    if (video) {
      video.srcObject = stream;
    }
  });

  onDestroy(stop);
</script>

<section class="share">
  <h3>Partage d'écran</h3>
  {#if stream}
    <p class="live"><span class="badge">LIVE</span> Partage en cours</p>
    <video bind:this={video} autoplay muted playsinline></video>
    <button type="button" class="stop" onclick={stop}>Arrêter le partage</button>
  {:else}
    <button type="button" disabled={starting} onclick={() => void start()}>
      {starting ? "Sélection…" : "Partager l'écran (720p, 30 i/s)"}
    </button>
  {/if}
  {#if failure}
    <p class="error" role="alert">{failure}</p>
  {/if}
</section>

<style>
  .share {
    padding: 12px;
    border-top: 1px solid #2b2d31;
  }
  h3 {
    margin: 0 0 8px;
    color: #949ba4;
    font-size: 11px;
    text-transform: uppercase;
  }
  video {
    display: block;
    width: 100%;
    margin-bottom: 8px;
    border-radius: 6px;
    background: #000;
  }
  button {
    width: 100%;
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: #4e5058;
    color: #fff;
    cursor: pointer;
  }
  button.stop {
    background: #da373c;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .error {
    margin: 8px 0 0;
    color: #f23f43;
    font-size: 12px;
  }
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 8px;
    font-size: 12px;
  }
  .badge {
    padding: 1px 5px;
    border-radius: 4px;
    background: #f23f43;
    color: #fff;
    font-size: 10px;
    font-weight: 700;
  }
</style>
