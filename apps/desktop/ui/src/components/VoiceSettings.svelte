<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { CAMERA_EFFECTS, SOUNDBOARD_VOLUME_MAX, chosenProfile, gainOf } from "../lib/audioPrefs";
  import type { CameraEffect, InputProfile } from "../lib/audioPrefs";
  import { EFFECT_LABELS } from "../lib/cameraMask";
  import {
    NOISE_FALLBACK,
    NOISE_HINTS,
    NOISE_LABELS,
    NOISE_MODES,
    noiseModeOf,
    noiseModePatch,
    workletSupported,
  } from "../lib/noiseSuppression";
  import type { NoiseMode } from "../lib/noiseSuppression";
  import {
    PTT_RELEASE_MAX,
    PTT_RELEASE_STEP,
    VAD_THRESHOLD_MAX,
    VAD_THRESHOLD_STEP,
    isPttKey,
  } from "../lib/preferences";
  import { keyLabel, suspendPushToTalk } from "../lib/pushToTalk";
  import { PROFILE_LABELS, SOUNDFX_VOLUME_MAX, SOUND_EVENTS, SOUND_LABELS, SOUND_PROFILES } from "../lib/soundfx";
  import type { SoundEvent, SoundProfile } from "../lib/soundfx";
  import {
    app,
    changeShareProfile,
    previewSoundFx,
    setAudioPrefs,
    setSoundFx,
    testMicrophone,
    updateSettings,
    voiceInput,
  } from "../lib/store";
  import { SHARE_PROFILES } from "../lib/shareProfile";
  import { captureCamera, listCameras, profileFrameRate, stopStream } from "../lib/webrtc";
  import type { AudioDevice, MicrophoneTest, ShareProfile } from "../lib/webrtc";
  import AudioDevices from "./AudioDevices.svelte";
  import Icon from "./Icon.svelte";
  import LevelMeter from "./LevelMeter.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import RcordSlider from "./RcordSlider.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";
  import { normalizePrefs, setNormalizeAll } from "../lib/voiceExtras";

  type ProfileChoice = { id: InputProfile; label: string; hint: string };

  const PROFILES: readonly ProfileChoice[] = [
    {
      id: "isolation",
      label: "Isolement de la voix",
      hint: "Annulation d'écho, suppression de bruit, gain automatique et détection de la voix.",
    },
    {
      id: "studio",
      label: "Studio",
      hint: "Audio pur, sans aucun traitement : le micro reste ouvert tant qu'il n'est pas coupé.",
    },
    {
      id: "custom",
      label: "Personnalisés",
      hint: "Réglez vous-même la sensibilité, l'appuyer-pour-parler et chaque traitement.",
    },
  ];

  let capturing = $state(false);
  let captureError = $state<string | null>(null);
  let releaseDraft = $state<number | null>(null);
  let thresholdDraft = $state<number | null>(null);
  let meter = $state<MicrophoneTest | null>(null);
  let meterKey = $state<string | null>(null);
  let level = $state(0);
  let rawLevel = $state(0);
  let testing = $state(false);
  let loopback = $state(false);
  let cameras = $state<AudioDevice[]>([]);
  let preview = $state<MediaStream | null>(null);
  let previewBusy = $state(false);
  let previewError = $state<string | null>(null);
  let previewVideo = $state<HTMLVideoElement | undefined>(undefined);
  let previewEffect = $state<CameraEffect>("none");
  let backdropIssue = $state<string | null>(null);
  let meterEpoch = 0;
  const localNoise = workletSupported();

  const ui = $derived($app.settings.ui);
  const audio = $derived($app.audio);
  const soundfx = $derived($app.soundfx);
  const profile = $derived(chosenProfile(audio, ui));
  const input = $derived(voiceInput($app));
  const noiseMode = $derived(noiseModeOf(input.processing));
  const release = $derived(releaseDraft ?? ui.ptt_release_ms);
  const threshold = $derived(thresholdDraft ?? ui.vad_threshold);
  const thresholdPercent = $derived(
    `${(threshold * 100).toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} %`,
  );
  const manual = $derived(profile === "custom" && !ui.ptt_enabled && !audio.autoSensitivity);
  const wantedKey = $derived(
    testing || manual
      ? `${$app.audioInputId ?? ""}|${Number(input.processing.echoCancellation)}${Number(input.processing.noiseSuppression)}${Number(input.processing.autoGainControl)}${Number(input.processing.advancedNoise)}`
      : null,
  );

  function dropMeter(): void {
    meterEpoch += 1;
    meter?.stop();
    meter = null;
    meterKey = null;
    level = 0;
    rawLevel = 0;
  }

  async function raiseMeter(key: string): Promise<void> {
    dropMeter();
    meterKey = key;
    const epoch = meterEpoch;
    const started = await testMicrophone(
      (shown, raw) => {
        if (epoch === meterEpoch) {
          level = shown;
          rawLevel = raw;
        }
      },
      testing && loopback,
      !testing,
    );
    if (started === null) {
      if (epoch === meterEpoch) {
        testing = false;
      }
      return;
    }
    if (epoch !== meterEpoch) {
      started.stop();
      return;
    }
    meter = started;
  }

  $effect(() => {
    const key = wantedKey;
    if (key === meterKey) {
      return;
    }
    if (key === null) {
      dropMeter();
    } else {
      void raiseMeter(key);
    }
  });

  $effect(() => {
    meter?.setLoopback(testing && loopback);
  });

  $effect(() => {
    meter?.setGain(gainOf(audio.inputVolume));
  });

  $effect(() => {
    if (previewVideo && previewVideo.srcObject !== preview) {
      previewVideo.srcObject = preview;
    }
  });

  function pickProfile(next: InputProfile): void {
    if (next !== profile || audio.inputProfile === null) {
      setAudioPrefs({ inputProfile: next });
    }
  }

  function pickNoise(mode: NoiseMode): void {
    const patch = noiseModePatch(profile, input.processing.noiseSuppression || input.processing.advancedNoise, mode);
    if (Object.keys(patch).length > 0) {
      setAudioPrefs(patch);
    }
  }

  function togglePushToTalk(enabled: boolean): void {
    if (enabled !== ui.ptt_enabled) {
      updateSettings({ ui: { ptt_enabled: enabled } });
    }
  }

  function onCapture(event: KeyboardEvent): void {
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.repeat) {
      return;
    }
    if (event.key === "Escape") {
      stopCapture();
      return;
    }
    if (!isPttKey(event.code)) {
      captureError = "Cette touche ne peut pas servir à parler : choisissez-en une autre.";
      return;
    }
    stopCapture();
    if (event.code !== ui.ptt_key) {
      updateSettings({ ui: { ptt_key: event.code } });
    }
  }

  function swallowKeyUp(event: KeyboardEvent): void {
    event.stopImmediatePropagation();
  }

  function startCapture(): void {
    if (capturing) {
      stopCapture();
      return;
    }
    captureError = null;
    capturing = true;
    suspendPushToTalk(true);
    window.addEventListener("keydown", onCapture, true);
    window.addEventListener("keyup", swallowKeyUp, true);
    window.addEventListener("blur", stopCapture);
  }

  function stopCapture(): void {
    if (!capturing) {
      return;
    }
    capturing = false;
    window.removeEventListener("keydown", onCapture, true);
    window.removeEventListener("keyup", swallowKeyUp, true);
    window.removeEventListener("blur", stopCapture);
    setTimeout(() => suspendPushToTalk(false), 0);
  }

  function previewRelease(event: Event): void {
    releaseDraft = Number((event.currentTarget as HTMLInputElement).value);
  }

  function commitRelease(event: Event): void {
    const value = Math.min(
      PTT_RELEASE_MAX,
      Math.max(0, Math.round(Number((event.currentTarget as HTMLInputElement).value))),
    );
    releaseDraft = null;
    if (value !== ui.ptt_release_ms) {
      updateSettings({ ui: { ptt_release_ms: value } });
    }
  }

  function previewThreshold(event: Event): void {
    thresholdDraft = Number((event.currentTarget as HTMLInputElement).value);
  }

  function commitThreshold(event: Event): void {
    const value = Math.min(1, Math.max(0, Number((event.currentTarget as HTMLInputElement).value)));
    thresholdDraft = null;
    if (Math.abs(value - ui.vad_threshold) > 1e-9) {
      updateSettings({ ui: { vad_threshold: Math.round(value * 1000) / 1000 } });
    }
  }

  function toggleSound(event: SoundEvent, enabled: boolean): void {
    setSoundFx({ enabled: { [event]: enabled } });
  }

  function pickSoundProfile(chosen: SoundProfile): void {
    setSoundFx({ profile: chosen });
    void previewSoundFx("voice_join");
  }

  function pickCamera(value: string): void {
    setAudioPrefs({ cameraId: value === "" ? null : value });
    if (preview !== null) {
      void startPreview();
    }
  }

  function pickEffect(value: string): void {
    const chosen = CAMERA_EFFECTS.find((entry) => entry === value);
    if (chosen === undefined) {
      return;
    }
    setAudioPrefs({ cameraEffect: chosen });
    if (preview !== null) {
      void startPreview();
    }
  }

  function pickColor(event: Event): void {
    setAudioPrefs({ cameraColor: (event.currentTarget as HTMLInputElement).value });
    if (preview !== null && audio.cameraEffect === "color") {
      void startPreview();
    }
  }

  async function pickBackdrop(event: Event): Promise<void> {
    const field = event.currentTarget as HTMLInputElement;
    const file = field.files?.[0];
    field.value = "";
    if (file === undefined) {
      return;
    }
    const effects = await import("../lib/cameraEffects");
    const encoded = await effects.backdropFromFile(file);
    if (encoded === null || !effects.saveBackdrop(encoded)) {
      backdropIssue = "Cette image n'a pas pu être utilisée : choisissez un JPEG, PNG ou WebP plus léger.";
      return;
    }
    backdropIssue = null;
    if (audio.cameraEffect !== "image") {
      setAudioPrefs({ cameraEffect: "image" });
    }
    if (preview !== null) {
      void startPreview();
    }
  }

  function stopPreview(): void {
    stopStream(preview);
    preview = null;
  }

  async function startPreview(): Promise<void> {
    if (previewBusy) {
      return;
    }
    previewBusy = true;
    previewError = null;
    stopPreview();
    try {
      const raw = await captureCamera($app.audio.cameraId);
      const wanted = $app.audio.cameraEffect;
      preview = wanted === "none" ? raw : await (await import("../lib/cameraEffects")).decorate(raw, $app.audio);
      previewEffect = wanted;
      cameras = await listCameras();
    } catch {
      previewError = "La caméra n'a pas pu être ouverte : vérifiez qu'elle est branchée et autorisée.";
    }
    previewBusy = false;
  }

  function pickShareProfile(value: string): void {
    const chosen = SHARE_PROFILES.find((entry) => entry === value);
    if (chosen !== undefined) {
      setAudioPrefs({ shareProfile: chosen });
      void changeShareProfile(chosen);
    }
  }

  function shareLabel(entry: ShareProfile): string {
    return `${entry.slice(0, entry.indexOf("p"))}p · ${profileFrameRate(entry)} i/s`;
  }

  onMount(() => {
    void listCameras().then((listed) => (cameras = listed));
  });

  onDestroy(() => {
    stopCapture();
    dropMeter();
    stopPreview();
  });
</script>

{#snippet toggle(label: string, value: boolean, testid: string, onchange: (enabled: boolean) => void, disabled: boolean)}
  <div class="switch" data-setting={label}>
    <RcordSwitch {label} checked={value} {disabled} {testid} {onchange} />
  </div>
{/snippet}

<section class="block" id="settings-anchor-voice" aria-labelledby="voice-heading-voice" data-testid="voice-section-voice">
  <h3 id="voice-heading-voice">Voix</h3>
  <AudioDevices variant="settings" />

  <div class="test">
    <button
      type="button"
      class="button-primary"
      aria-pressed={testing}
      data-testid="mic-test"
      onclick={() => (testing = !testing)}
    >
      <Icon name={testing ? "stop" : "mic"} size={16} />
      <span>{testing ? "Arrêter le test" : "Test du micro"}</span>
    </button>
    <LevelMeter value={testing ? level : 0} label="Niveau du microphone" testid="mic-level" />
  </div>
  <div class="switch">
    <RcordSwitch label="M'entendre pendant le test" checked={loopback} testid="mic-loopback" onchange={(on) => (loopback = on)} />
  </div>
  <div class="switch" data-setting="Normaliser automatiquement le volume des participants">
    <RcordSwitch
      label="Normaliser automatiquement le volume des participants"
      hint="Remonte doucement les micros trop faibles et retient ceux qui saturent, avec un limiteur léger, sans délai audible. Se règle aussi par personne au clic droit."
      checked={$normalizePrefs.all}
      testid="normalize-all"
      onchange={setNormalizeAll}
    />
  </div>

  <fieldset class="profiles">
    <legend>Profil d'entrée audio</legend>
    {#each PROFILES as entry (entry.id)}
      <label class="profile" class:chosen={profile === entry.id}>
        <input
          type="radio"
          name="voice-input-profile"
          value={entry.id}
          checked={profile === entry.id}
          data-testid={`input-profile-${entry.id}`}
          onchange={() => pickProfile(entry.id)}
        />
        <span class="profile-text">
          <strong>{entry.label}</strong>
          <span>{entry.hint}</span>
        </span>
      </label>
    {/each}
  </fieldset>

  <fieldset class="profiles" data-testid="noise-modes">
    <legend>Suppression de bruit</legend>
    {#each NOISE_MODES as entry (entry)}
      <label class="profile" class:chosen={noiseMode === entry}>
        <input
          type="radio"
          name="voice-noise-mode"
          value={entry}
          checked={noiseMode === entry}
          data-testid={`noise-mode-${entry}`}
          onchange={() => pickNoise(entry)}
        />
        <span class="profile-text">
          <strong>{NOISE_LABELS[entry]}</strong>
          <span>{NOISE_HINTS[entry]}</span>
        </span>
      </label>
    {/each}
  </fieldset>
  {#if noiseMode === "advanced" && !localNoise}
    <p class="ui-alert" role="status" data-testid="noise-fallback">{NOISE_FALLBACK}</p>
  {/if}

  {#if profile === "custom"}
    <div class="custom" data-testid="input-custom">
      {@render toggle(
        "Détection automatique de la sensibilité",
        audio.autoSensitivity,
        "auto-sensitivity",
        (on) => setAudioPrefs({ autoSensitivity: on }),
        ui.ptt_enabled,
      )}
      <label class="range" class:idle={!manual}>
        <span>Sensibilité manuelle : <output data-testid="vad-threshold-value">{thresholdPercent}</output></span>
        <input
          type="range"
          min="0"
          max={VAD_THRESHOLD_MAX}
          step={VAD_THRESHOLD_STEP}
          value={threshold}
          disabled={!manual}
          data-testid="vad-threshold"
          oninput={previewThreshold}
          onchange={commitThreshold}
        />
        <LevelMeter
          value={manual ? rawLevel / VAD_THRESHOLD_MAX : 0}
          marker={threshold / VAD_THRESHOLD_MAX}
          label="Niveau du micro face au seuil de détection"
          testid="sensitivity-level"
        />
      </label>
      {@render toggle("Appuyer-pour-parler", ui.ptt_enabled, "voice-mode-ptt", togglePushToTalk, false)}
      <div class="key" class:idle={!ui.ptt_enabled}>
        <p class="value">
          Touche : <strong data-testid="ptt-key-label">{keyLabel(ui.ptt_key)}</strong>
          <span class="code">({ui.ptt_key})</span>
        </p>
        <button
          type="button"
          class="button-quiet"
          class:capturing
          aria-pressed={capturing}
          data-testid="ptt-key-capture"
          onclick={startCapture}
        >
          {capturing ? "Appuyez sur une touche… (Échap pour annuler)" : "Changer la touche"}
        </button>
      </div>
      {#if captureError}
        <p class="ui-alert danger" role="alert">{captureError}</p>
      {/if}
      <label class="range" class:idle={!ui.ptt_enabled}>
        <span>Délai de relâchement : <output data-testid="ptt-release-value">{release} ms</output></span>
        <input
          type="range"
          min="0"
          max={PTT_RELEASE_MAX}
          step={PTT_RELEASE_STEP}
          value={release}
          data-testid="ptt-release"
          oninput={previewRelease}
          onchange={commitRelease}
        />
      </label>
      {@render toggle(
        "Annulation d'écho",
        audio.echoCancellation,
        "echo-cancellation",
        (on) => setAudioPrefs({ echoCancellation: on }),
        false,
      )}
      {@render toggle(
        "Contrôle automatique du gain",
        audio.autoGainControl,
        "auto-gain",
        (on) => setAudioPrefs({ autoGainControl: on }),
        false,
      )}
      <p class="ui-hint">
        L'appuyer-pour-parler n'émet que pendant l'appui sur la touche choisie ; sans lui, le micro
        n'émet qu'au-dessus du seuil de sensibilité.
      </p>
    </div>
  {/if}
</section>

<section class="block" id="settings-anchor-camera" aria-labelledby="voice-heading-camera" data-testid="voice-section-camera">
  <h3 id="voice-heading-camera">Caméra</h3>
  <div class="camera">
    <span class="camera-frame" class:live={preview !== null}>
      {#if preview !== null}
        <video
          bind:this={previewVideo}
          data-testid="camera-preview"
          data-effect={previewEffect}
          autoplay
          muted
          playsinline
        ></video>
      {:else}
        <Icon name="camera-off" size={28} />
      {/if}
    </span>
    <div class="camera-side">
      <label class="ui-form-label">
        Caméra
        <RcordSelect
          testid="camera-select"
          value={audio.cameraId ?? ""}
          options={[
            { value: "", label: "Caméra par défaut" },
            ...cameras.map((device) => ({ value: device.id, label: device.label })),
          ]}
          onchange={pickCamera}
        />
      </label>
      <label class="ui-form-label">
        Arrière-plan
        <RcordSelect
          testid="camera-effect"
          value={audio.cameraEffect}
          options={CAMERA_EFFECTS.map((entry) => ({ value: entry, label: EFFECT_LABELS[entry] }))}
          onchange={pickEffect}
        />
      </label>
      {#if audio.cameraEffect === "color"}
        <label class="ui-form-label color">
          Couleur de fond
          <input type="color" value={audio.cameraColor} data-testid="camera-color" onchange={pickColor} />
        </label>
      {:else if audio.cameraEffect === "image"}
        <label class="button-secondary ui-compact backdrop">
          Choisir une image
          <input
            type="file"
            class="sr-only"
            accept="image/jpeg,image/png,image/webp"
            data-testid="camera-backdrop"
            onchange={(event) => void pickBackdrop(event)}
          />
        </label>
      {/if}
      {#if backdropIssue}
        <p class="ui-alert danger" role="alert">{backdropIssue}</p>
      {/if}
      {#if audio.cameraEffect !== "none"}
        <p class="ui-hint" data-testid="camera-effect-hint">
          Calculé sur cet appareil avant l'envoi : un masque centré sur le visage, élargi aux zones qui bougent. Sans
          modèle de détection, un fond qui bouge peut rester net et une personne immobile hors du centre peut être floutée.
        </p>
      {/if}
      <div class="ui-actions">
        {#if preview === null}
          <button
            type="button"
            class="button-primary"
            disabled={previewBusy}
            data-testid="camera-test"
            onclick={() => void startPreview()}
          >
            {previewBusy ? "Ouverture…" : "Tester la vidéo"}
          </button>
        {:else}
          <button type="button" class="button-quiet" data-testid="camera-test" onclick={stopPreview}>
            Arrêter l'aperçu
          </button>
        {/if}
      </div>
      {#if previewError}
        <p class="ui-alert danger" role="alert">{previewError}</p>
      {/if}
    </div>
  </div>
</section>

<section
  class="block"
  id="settings-anchor-streaming"
  aria-labelledby="voice-heading-streaming"
  data-testid="voice-section-streaming"
>
  <h3 id="voice-heading-streaming">Streaming</h3>
  <label class="ui-form-label">
    Qualité de partage par défaut
    <RcordSelect
      testid="stream-profile-default"
      value={$app.shareProfile as string}
      options={SHARE_PROFILES.map((entry) => ({ value: entry as string, label: shareLabel(entry) }))}
      onchange={pickShareProfile}
    />
  </label>
  {@render toggle(
    "Partager le son du système par défaut",
    audio.shareAudio,
    "stream-audio-default",
    (on) => setAudioPrefs({ shareAudio: on }),
    false,
  )}
  <p class="ui-hint">
    Le navigateur propose le son de l'onglet ou de l'écran au moment du partage ; décoché, rcord ne
    le demande pas.
  </p>
</section>

<section class="block" id="settings-anchor-sounds" aria-labelledby="voice-heading-sounds" data-testid="voice-section-sounds">
  <h3 id="voice-heading-sounds">Sons</h3>
  <RcordSlider
    label="Volume du soundboard"
    testid="soundboard-volume"
    min={0}
    max={SOUNDBOARD_VOLUME_MAX}
    value={audio.soundboardVolume}
    format={(value) => `${value} %`}
    oninput={(value) => setAudioPrefs({ soundboardVolume: value })}
  />
  <fieldset class="profiles" data-testid="soundfx-profiles">
    <legend>Profil sonore</legend>
    {#each SOUND_PROFILES as entry (entry)}
      <label class="profile" class:chosen={soundfx.profile === entry}>
        <input
          type="radio"
          name="soundfx-profile"
          value={entry}
          checked={soundfx.profile === entry}
          data-testid={`soundfx-profile-${entry}`}
          onchange={() => pickSoundProfile(entry)}
        />
        <span class="profile-text">
          <strong>{PROFILE_LABELS[entry].label}</strong>
          <span>{PROFILE_LABELS[entry].help}</span>
        </span>
      </label>
    {/each}
  </fieldset>
  <div data-setting="Volume global des effets sonores">
    <RcordSlider
      label="Volume global des effets sonores"
      testid="soundfx-volume"
      min={0}
      max={SOUNDFX_VOLUME_MAX}
      value={soundfx.volume}
      format={(value) => `${value} %`}
      oninput={(value) => setSoundFx({ volume: value })}
    />
  </div>
  <p class="group-title">Effets sonores</p>
  <ul class="sounds" data-testid="soundfx-list">
    {#each SOUND_EVENTS as event (event)}
      <li class="sound" data-sound={event}>
        <div class="switch" data-setting={SOUND_LABELS[event]}>
          <RcordSwitch
            label={SOUND_LABELS[event]}
            checked={soundfx.enabled[event]}
            testid={`soundfx-toggle-${event}`}
            onchange={(on) => toggleSound(event, on)}
          />
        </div>
        <button
          type="button"
          class="button-quiet ui-compact"
          aria-label={`Écouter : ${SOUND_LABELS[event]}`}
          data-testid={`soundfx-preview-${event}`}
          onclick={() => void previewSoundFx(event)}
        >
          <Icon name="volume" size={14} />
          Écouter
        </button>
      </li>
    {/each}
  </ul>
  <p class="ui-hint">
    En « Ne pas déranger », tous ces sons se taisent, sauf l'alerte et la sonnerie d'un ami proche
    quand l'exception est active (Paramètres utilisateur → Notifications). « Écouter » joue toujours.
  </p>
</section>

<style>
  .block {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
    padding-bottom: 24px;
    border-bottom: 1px solid var(--border-subtle);
    scroll-margin-top: 16px;
  }
  .block:last-of-type {
    border-bottom: 0;
  }
  h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.125rem;
    font-weight: 700;
  }
  .test {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }
  .test .button-primary {
    flex: none;
  }
  .switch {
    min-width: 0;
  }
  .sounds {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .sound {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .sound .switch {
    flex: 1;
    min-width: 0;
  }
  .sound button {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .profiles {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .profiles legend,
  .group-title {
    margin: 0 0 6px;
    padding: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .group-title {
    margin: 0;
  }
  .profile {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    cursor: pointer;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  .profile:hover {
    border-color: var(--border-strong);
  }
  .profile.chosen {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
  }
  .profile input {
    flex: none;
    margin: 3px 0 0;
    accent-color: var(--accent);
  }
  .profile-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .profile-text strong {
    color: var(--text-strong);
    font-size: 0.875rem;
  }
  .custom {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
  }
  .range {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .range.idle,
  .key.idle {
    opacity: 0.55;
  }
  .range output {
    color: var(--text-strong);
    font-variant-numeric: tabular-nums;
  }
  .range input {
    width: 100%;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  .key {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .value {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.875rem;
  }
  .value strong {
    padding: 2px 8px;
    border: 1px solid var(--border-muted);
    border-bottom-width: 2px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-hover);
    color: var(--text-strong);
    font-size: 0.8125rem;
  }
  .code {
    color: var(--text-faint);
    font-family: var(--font-mono);
    font-size: 0.75rem;
  }
  .capturing {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
    box-shadow: 0 0 0 3px var(--glow-brand);
  }
  .camera {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .camera-frame {
    display: flex;
    flex: 1 1 280px;
    align-items: center;
    justify-content: center;
    max-width: 360px;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--media-bg);
    color: var(--text-faint);
    aspect-ratio: 16 / 9;
  }
  .camera-frame video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transform: scaleX(-1);
  }
  .camera-side {
    display: flex;
    flex: 1 1 220px;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .color input {
    width: 64px;
    height: 32px;
    padding: 2px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: transparent;
  }
  .backdrop {
    align-self: flex-start;
    cursor: pointer;
  }
  @media (max-width: 767px) {
    .test {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
