<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    PTT_RELEASE_MAX,
    PTT_RELEASE_STEP,
    VAD_THRESHOLD_MAX,
    VAD_THRESHOLD_STEP,
    isPttKey,
  } from "../lib/preferences";
  import { keyLabel, suspendPushToTalk } from "../lib/pushToTalk";
  import { app, updateSettings } from "../lib/store";

  let capturing = $state(false);
  let captureError = $state<string | null>(null);
  let releaseDraft = $state<number | null>(null);
  let thresholdDraft = $state<number | null>(null);

  const ui = $derived($app.settings.ui);
  const release = $derived(releaseDraft ?? ui.ptt_release_ms);
  const threshold = $derived(thresholdDraft ?? ui.vad_threshold);
  const thresholdPercent = $derived(
    `${(threshold * 100).toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} %`,
  );

  function pickMode(enabled: boolean): void {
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

  onDestroy(stopCapture);
</script>

<fieldset>
  <legend>Mode d'entrée</legend>
  <div class="choices">
    <label class="choice">
      <input
        type="radio"
        name="voice-input-mode"
        value="vad"
        checked={!ui.ptt_enabled}
        data-testid="voice-mode-vad"
        onchange={() => pickMode(false)}
      />
      Détection de la voix
    </label>
    <label class="choice">
      <input
        type="radio"
        name="voice-input-mode"
        value="ptt"
        checked={ui.ptt_enabled}
        data-testid="voice-mode-ptt"
        onchange={() => pickMode(true)}
      />
      Appuyer pour parler
    </label>
  </div>
  <p class="hint">
    En mode « Appuyer pour parler », le micro n'émet que pendant l'appui sur la touche choisie,
    quand la fenêtre de rcord est au premier plan.
  </p>
</fieldset>

<fieldset>
  <legend>Appuyer pour parler</legend>
  <p class="value">
    Touche : <strong data-testid="ptt-key-label">{keyLabel(ui.ptt_key)}</strong>
    <span class="code">({ui.ptt_key})</span>
  </p>
  <div class="actions">
    <button
      type="button"
      class:capturing
      aria-pressed={capturing}
      data-testid="ptt-key-capture"
      onclick={startCapture}
    >
      {capturing ? "Appuyez sur une touche… (Échap pour annuler)" : "Changer la touche"}
    </button>
  </div>
  {#if captureError}
    <p class="error" role="alert">{captureError}</p>
  {/if}
  <label class="range">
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
</fieldset>

<fieldset>
  <legend>Détection de la voix</legend>
  <label class="range">
    <span>Seuil de détection : <output data-testid="vad-threshold-value">{thresholdPercent}</output></span>
    <input
      type="range"
      min="0"
      max={VAD_THRESHOLD_MAX}
      step={VAD_THRESHOLD_STEP}
      value={threshold}
      data-testid="vad-threshold"
      oninput={previewThreshold}
      onchange={commitThreshold}
    />
  </label>
  <p class="hint">
    Niveau du micro au-delà duquel vous êtes signalé comme en train de parler.
  </p>
</fieldset>

<style>
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
  }
  legend {
    padding: 0 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 20px;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.875rem;
    cursor: pointer;
  }
  .choice input {
    margin: 0;
    accent-color: var(--accent);
  }
  .value {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  .code {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  button {
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  button.capturing {
    background: var(--accent);
  }
  .range {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  .range input {
    width: 100%;
    accent-color: var(--accent);
  }
  output {
    font-weight: 600;
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .error {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
</style>
