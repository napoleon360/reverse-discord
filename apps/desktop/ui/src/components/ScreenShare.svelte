<script lang="ts">
  import {
    app,
    broadcastStats,
    changeShareProfile,
    endCamera,
    endScreenShare,
    startCamera,
    startScreenShare,
  } from "../lib/store";
  import type { LayerStats, ShareProfile } from "../lib/webrtc";

  const PROFILE_LABELS: Record<ShareProfile, string> = {
    "720p30": "720p · 30 i/s",
    "1080p30": "1080p · 30 i/s (jusqu'à 6 Mbit/s)",
  };
  const PROFILES: ShareProfile[] = ["720p30", "1080p30"];

  let starting = $state(false);
  let switching = $state(false);
  let screenVideo = $state<HTMLVideoElement | undefined>(undefined);
  let cameraVideo = $state<HTMLVideoElement | undefined>(undefined);
  let layers = $state<LayerStats[]>([]);

  const connected = $derived($app.voice.connected);
  const allowed = $derived($app.voice.canStream);
  const relayed = $derived($app.voice.connected && $app.voice.mode === "sfu");
  const sampling = $derived($app.screenSharing && relayed);

  async function share(): Promise<void> {
    if (starting) {
      return;
    }
    starting = true;
    await startScreenShare($app.shareProfile);
    starting = false;
  }

  async function toggleCamera(): Promise<void> {
    if (switching) {
      return;
    }
    switching = true;
    if ($app.cameraOn) {
      await endCamera(true);
    } else {
      await startCamera();
    }
    switching = false;
  }

  function pickProfile(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value as ShareProfile;
    void changeShareProfile(PROFILES.includes(value) ? value : "720p30");
  }

  function describeLayer(layer: LayerStats): string {
    const size = layer.width !== null && layer.height !== null ? `${layer.width}×${layer.height}` : "—";
    const fps = layer.fps === null ? "—" : `${Math.round(layer.fps)} i/s`;
    const kbps = layer.kbps === null ? "—" : `${layer.kbps} kbit/s`;
    return `${layer.rid ?? "unique"} : ${size} · ${fps} · ${kbps}`;
  }

  const screenStream = $derived($app.localVideo.screen);
  const cameraStream = $derived($app.localVideo.camera);

  $effect(() => {
    if (screenVideo && screenVideo.srcObject !== screenStream) {
      screenVideo.srcObject = screenStream;
    }
  });

  $effect(() => {
    if (cameraVideo && cameraVideo.srcObject !== cameraStream) {
      cameraVideo.srcObject = cameraStream;
    }
  });

  $effect(() => {
    if (!sampling) {
      layers = [];
      return;
    }
    const timer = setInterval(() => {
      void broadcastStats("screen").then((value) => (layers = value));
    }, 1000);
    return () => clearInterval(timer);
  });
</script>

<section class="share" data-testid="share-panel">
  <h3>Partage d'écran et caméra</h3>
  {#if !connected}
    <p class="hint">Rejoignez un salon vocal pour partager votre écran ou votre caméra.</p>
  {:else if !allowed}
    <p class="hint" data-testid="share-forbidden">
      Vous n'avez pas la permission de diffuser de la vidéo dans ce salon.
    </p>
  {:else if !relayed}
    <p class="hint">Salon en pair-à-pair : la vidéo n'est transmise que par le relais SFU.</p>
  {/if}
  <label class="profile">
    Qualité d'envoi
    <select data-testid="share-profile" value={$app.shareProfile} onchange={pickProfile}>
      {#each PROFILES as profile (profile)}
        <option value={profile}>{PROFILE_LABELS[profile]}</option>
      {/each}
    </select>
  </label>
  {#if $app.screenSharing}
    <p class="live"><span class="badge">EN DIRECT</span> Partage en cours</p>
    <video bind:this={screenVideo} data-testid="local-screen" autoplay muted playsinline></video>
    {#if layers.length > 0}
      <ul class="layers" data-testid="share-layers">
        {#each layers as layer (layer.rid ?? "unique")}
          <li data-rid={layer.rid ?? ""} class:idle={!layer.active}>{describeLayer(layer)}</li>
        {/each}
      </ul>
    {/if}
    <button type="button" class="stop" data-testid="share-stop" onclick={() => void endScreenShare(true)}>
      Arrêter le partage
    </button>
  {:else}
    <button
      type="button"
      data-testid="share-start"
      disabled={!connected || !allowed || !relayed || starting}
      onclick={() => void share()}
    >
      {starting ? "Sélection…" : "Partager l'écran"}
    </button>
  {/if}
  {#if $app.cameraOn}
    <video bind:this={cameraVideo} class="camera" data-testid="local-camera" autoplay muted playsinline></video>
  {/if}
  <button
    type="button"
    class:stop={$app.cameraOn}
    data-testid="camera-toggle"
    aria-pressed={$app.cameraOn}
    disabled={!connected || ((!allowed || !relayed) && !$app.cameraOn) || switching}
    onclick={() => void toggleCamera()}
  >
    {$app.cameraOn ? "Couper la caméra" : "Activer la caméra"}
  </button>
</section>

<style>
  .share {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border-top: 1px solid var(--border-faint);
  }
  h3 {
    margin: 0 0 2px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    text-transform: uppercase;
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .profile {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  select {
    padding: 4px;
    border: 0;
    border-radius: 4px;
    background: var(--bg-input);
    color: inherit;
  }
  video {
    display: block;
    width: 100%;
    border-radius: 6px;
    background: var(--media-bg);
  }
  video.camera {
    max-height: 140px;
    object-fit: cover;
  }
  .layers {
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .layers .idle {
    opacity: 0.5;
  }
  button {
    width: 100%;
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  button.stop {
    background: var(--danger);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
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
</style>
