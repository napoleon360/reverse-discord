<script lang="ts">
  import { loadActivity, onActivityPrefs, storeActivity } from "../lib/activityPrefs";
  import type { NativeShareStats } from "../lib/desktopCapture";
  import { screenPicker } from "../lib/panels";
  import { DESKTOP } from "../lib/platform";
  import { app, endScreenShare } from "../lib/store";
  import { broadcastStats, nativeCaptureStats } from "../lib/voiceActions";
  import { changeShareProfile } from "../lib/sharedActions";
  import { relayedBroadcast } from "../lib/stageActions";
  import { SHARE_PROFILES } from "../lib/shareProfile";
  import { profileCeilingKbps, profileFrameRate } from "../lib/webrtc";
  import type { LayerStats, ShareProfile } from "../lib/webrtc";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = { blocker: string | null; onlaunch: () => void };

  const SINGLE_LAYER_HINT =
    "Votre vidéo passe par le serveur : une seule qualité est envoyée (720p au plus pour l'écran, 15 i/s).";

  let { blocker, onlaunch }: Props = $props();

  let layers = $state<LayerStats[]>([]);
  let capture = $state<NativeShareStats | null>(null);
  let screenVideo = $state<HTMLVideoElement | undefined>(undefined);
  let cameraVideo = $state<HTMLVideoElement | undefined>(undefined);
  let restarting = $state(false);
  let allowClips = $state(loadActivity().clips.allowMine);

  const sharing = $derived($app.screenSharing);
  const clipsHeld = $derived(
    allowClips &&
      $app.user !== null &&
      $app.voiceStates[$app.user.id]?.allowClips !== true &&
      $app.watching.some((entry) => entry.source === "camera" || $app.voiceStates[entry.userId]?.allowClips !== true),
  );
  const videoReady = $derived($app.voice.videoReady);
  const singleLayer = $derived(relayedBroadcast($app.voice));
  const sampling = $derived(sharing && videoReady);
  const screenStream = $derived($app.localVideo.screen);
  const cameraStream = $derived($app.localVideo.camera);

  $effect(() => onActivityPrefs((next) => (allowClips = next.clips.allowMine)));

  function allow(on: boolean): void {
    const prefs = loadActivity();
    allowClips = storeActivity({ ...prefs, clips: { ...prefs.clips, allowMine: on } }).clips.allowMine;
  }

  function profileLabel(profile: ShareProfile): string {
    const height = profile.slice(0, profile.indexOf("p"));
    const mbps = profileCeilingKbps(profile) / 1000;
    return `${height}p · ${profileFrameRate(profile)} i/s (jusqu'à ${mbps.toLocaleString("fr-FR")} Mbit/s)`;
  }

  function captureLabel(profile: ShareProfile): string {
    return `Capture en ${profile.slice(0, profile.indexOf("p"))}p · ${profileFrameRate(profile)} i/s`;
  }

  function pickProfile(value: ShareProfile): void {
    void changeShareProfile(SHARE_PROFILES.includes(value) ? value : "720p30");
  }

  function describeLayer(layer: LayerStats): string {
    const size = layer.width !== null && layer.height !== null ? `${layer.width}×${layer.height}` : "—";
    const fps = layer.fps === null ? "—" : `${Math.round(layer.fps)} i/s`;
    const kbps = layer.kbps === null ? "—" : `${layer.kbps} kbit/s`;
    return `${layer.rid ?? "flux unique"} : ${size} · ${fps} · ${kbps}`;
  }

  function describeCapture(stats: NativeShareStats): string {
    const native = stats.native;
    const page = `copie ${stats.page.decode.mean_ms.toFixed(2)} ms`;
    if (native === null) {
      return `${Math.round(stats.page.receivedFps)} i/s reçues · ${page}`;
    }
    const ms = (value: number): string => `${value.toFixed(2)} ms`;
    return [
      `${native.backend.toUpperCase()} ${native.width}×${native.height}`,
      `${Math.round(stats.page.receivedFps)} i/s`,
      `acquisition ${ms(native.acquire.mean_ms)}`,
      `conversion ${ms(native.convert.mean_ms)}`,
      `envoi ${ms(native.send.mean_ms)}`,
      page,
    ].join(" · ");
  }

  function openPicker(): void {
    onlaunch();
    screenPicker.set(DESKTOP ? "native" : "web");
  }

  async function changeSource(): Promise<void> {
    restarting = true;
    await endScreenShare(true);
    restarting = false;
    openPicker();
  }

  function stop(): void {
    onlaunch();
    void endScreenShare(true);
  }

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
      capture = null;
      return;
    }
    const timer = setInterval(() => {
      void broadcastStats("screen").then((value) => (layers = value));
      void nativeCaptureStats().then((value) => (capture = value));
    }, 1000);
    return () => clearInterval(timer);
  });
</script>

{#if sharing || $app.cameraOn}
  <div class="previews" data-testid="share-previews">
    {#if sharing}
      <figure class="preview">
        <span class="frame">
          <video bind:this={screenVideo} data-testid="local-screen" autoplay muted playsinline></video>
          <span class="ui-badge live">EN DIRECT</span>
        </span>
        <figcaption data-testid="local-screen-audio" data-audio={$app.screenAudio}>
          Votre écran{$app.screenAudio ? " · avec le son" : ""}
        </figcaption>
      </figure>
    {/if}
    {#if $app.cameraOn}
      <figure class="preview">
        <span class="frame">
          <video bind:this={cameraVideo} data-testid="local-camera" autoplay muted playsinline></video>
        </span>
        <figcaption>Votre caméra</figcaption>
      </figure>
    {/if}
  </div>
{/if}

{#if sharing}
  <div class="share" data-testid="share-panel">
    <RcordSwitch
      label="Autoriser les clips de mon partage"
      hint={clipsHeld
        ? "En attente : votre écran entier montre une caméra ou un partage dont l'auteur n'a pas donné son accord."
        : "Les personnes qui regardent peuvent garder un extrait de ce partage. Vous pouvez retirer cet accord à tout moment."}
      checked={allowClips}
      testid="share-allow-clips"
      onchange={allow}
    />
    {#if singleLayer}
      <p class="hint" data-testid="share-single-layer">{SINGLE_LAYER_HINT}</p>
    {/if}
    <label class="profile">
      <span>Qualité d'envoi</span>
      <RcordSelect
        testid="share-profile"
        value={$app.shareProfile}
        options={SHARE_PROFILES.map((profile) => ({
          value: profile,
          label: singleLayer ? captureLabel(profile) : profileLabel(profile),
        }))}
        onchange={pickProfile}
      />
    </label>
    {#if capture !== null}
      <p class="row">
        <span class="key">Capture native</span>
        <span
          class="value"
          data-testid="native-capture-stats"
          data-backend={capture.native?.backend ?? ""}
          data-fps={capture.page.receivedFps.toFixed(1)}
          data-written={capture.page.written}
          data-skipped={capture.page.skipped}
          data-sent={capture.native?.sent ?? 0}
          data-acquire-ms={capture.native?.acquire.mean_ms.toFixed(3) ?? ""}
          data-convert-ms={capture.native?.convert.mean_ms.toFixed(3) ?? ""}
          data-send-ms={capture.native?.send.mean_ms.toFixed(3) ?? ""}
          data-copy-ms={capture.page.decode.mean_ms.toFixed(3)}
          data-interval-ms={capture.native?.interval.mean_ms.toFixed(3) ?? ""}
        >
          {describeCapture(capture)}
        </span>
      </p>
    {/if}
    {#if layers.length > 0}
      <ul class="layers" data-testid="share-layers">
        {#each layers as layer (layer.rid ?? "unique")}
          <li data-rid={layer.rid ?? ""} class:idle={!layer.active}>{describeLayer(layer)}</li>
        {/each}
      </ul>
    {/if}
  </div>
  <div class="actions">
    <button
      type="button"
      class="button-secondary"
      data-testid="share-change"
      disabled={restarting || $screenPicker !== null}
      onclick={() => void changeSource()}
    >
      <Icon name="refresh" size={16} />
      <span>Changer de source</span>
    </button>
    <button type="button" class="button-danger" data-testid="share-stop" onclick={stop}>
      <Icon name="screen-off" size={16} />
      <span>Arrêter le partage</span>
    </button>
  </div>
{:else}
  {#if blocker !== null}
    <p class="hint" data-testid="share-forbidden">{blocker}</p>
  {/if}
  <button
    type="button"
    class="button-primary"
    data-testid="share-open-picker"
    disabled={blocker !== null || $screenPicker !== null}
    onclick={openPicker}
  >
    <Icon name="screen-share" size={16} />
    <span>Partager l'écran</span>
  </button>
{/if}

<style>
  .previews {
    display: flex;
    gap: 8px;
  }
  .preview {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    margin: 0;
  }
  .frame {
    position: relative;
    display: block;
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-media-bg);
    aspect-ratio: 16 / 9;
  }
  .frame video {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .frame .ui-badge {
    position: absolute;
    top: 4px;
    left: 4px;
  }
  figcaption,
  .key {
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  .share {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .profile {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--rcord-text-muted);
    font-weight: 600;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
  }
  .value {
    color: var(--rcord-text-normal);
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-faint);
  }
  .layers {
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--rcord-text-faint);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-2xs);
  }
  .layers .idle {
    text-decoration: line-through;
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .actions button {
    justify-content: flex-start;
    min-width: 0;
  }
  .actions span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
