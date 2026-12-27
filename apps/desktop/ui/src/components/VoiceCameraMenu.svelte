<script lang="ts">
  import type { CameraEffect } from "../lib/audioPrefs";
  import { EFFECT_GROUPS } from "../lib/cameraBackdrops";
  import { EFFECT_LABELS } from "../lib/cameraMask";
  import { setAudioPrefs } from "../lib/lateActions";
  import { app } from "../lib/store";
  import { cameraRefusal } from "../lib/cameraStatus";
  import { restartCamera, startCamera } from "../lib/voiceSession";
  import CameraStatusLine from "./CameraStatusLine.svelte";

  type Props = { onvoicesettings?: () => void };

  let { onvoicesettings }: Props = $props();

  let applying = $state(false);
  let failed = $state(false);

  const chosen = $derived($app.audio.cameraEffect);

  async function pick(effect: CameraEffect): Promise<void> {
    if (effect === chosen || applying) {
      return;
    }
    failed = false;
    setAudioPrefs({ cameraEffect: effect });
    applying = true;
    failed = !(await restartCamera());
    applying = false;
  }
</script>

{#each EFFECT_GROUPS as group (group.label)}
  <fieldset class="effects" data-testid="camera-menu" disabled={applying}>
    <legend>{group.label}</legend>
    {#each group.effects as entry (entry)}
      <label class="effect" class:chosen={chosen === entry}>
        <input
          type="radio"
          name="dock-camera-effect"
          value={entry}
          checked={chosen === entry}
          data-testid={`camera-menu-${entry}`}
          onchange={() => void pick(entry)}
        />
        <span>{EFFECT_LABELS[entry]}</span>
      </label>
    {/each}
  </fieldset>
{/each}

{#if applying}
  <p class="hint" role="status">Application de l'arrière-plan…</p>
{:else if failed && $cameraRefusal === null}
  <p class="ui-alert danger" role="alert" data-testid="camera-menu-error">
    La caméra n'a pas pu redémarrer avec cet arrière-plan : réactivez-la depuis le bouton Caméra.
  </p>
{/if}
{#if $cameraRefusal !== null && !applying}
  <p class="ui-alert danger" role="alert" data-testid="camera-menu-refusal">{$cameraRefusal}</p>
  <div class="ui-actions">
    <button type="button" class="button-primary ui-compact" data-testid="camera-menu-retry" onclick={() => void startCamera()}>
      Réessayer
    </button>
    <button type="button" class="button-secondary ui-compact" data-testid="camera-menu-bare" onclick={() => void startCamera(true)}>
      Activer sans arrière-plan
    </button>
  </div>
{/if}
{#if $app.cameraOn && chosen !== "none"}
  <CameraStatusLine testid="camera-menu-status" />
{/if}
{#if chosen === "image" || chosen === "color"}
  <p class="hint">L'image personnelle et la couleur se choisissent dans les paramètres de voix et vidéo.</p>
{/if}

{#if onvoicesettings}
  <button type="button" class="link" data-testid="camera-menu-settings" onclick={() => onvoicesettings?.()}>
    Paramètres de la caméra
  </button>
{/if}

<style>
  .effects {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .effects + .effects {
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  legend {
    float: left;
    width: 100%;
    margin-bottom: 4px;
    padding: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: 600;
  }
  .effect {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 28px;
    padding: 2px 6px;
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .effect:hover {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .effect.chosen {
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .effect input {
    margin: 0;
    accent-color: var(--rcord-accent);
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-faint);
  }
  .link {
    justify-self: start;
    padding: 0;
    border: 0;
    background: none;
    color: var(--rcord-text-link);
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .ui-alert {
    margin: 0;
  }
</style>
