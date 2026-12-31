<script lang="ts">
  import type { Id } from "../lib/api";
  import { INPUT_PROFILES } from "../lib/audioPrefs";
  import type { InputProfile } from "../lib/audioPrefs";
  import { keepDetection } from "../lib/noiseSuppression";
  import { keyLabel } from "../lib/pushToTalk";
  import { replayWanted } from "../lib/replayPrefs";
  import { app, voiceInput } from "../lib/store";
  import { setAudioPrefs } from "../lib/lateActions";
  import { replayPrefs, setReplayPrefs } from "../lib/voiceExtras";
  import { noisePatch } from "../lib/voicePopover";
  import { togglePrioritySpeaking } from "../lib/prioritySpeaker";
  import GateNotice from "./GateNotice.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = {
    channelId: Id | null;
    mayPrioritize: boolean;
    prioritized: boolean;
    onvoicesettings?: () => void;
  };

  const PROFILE_LABELS: Record<InputProfile, string> = {
    isolation: "Isolement de la voix",
    studio: "Studio",
    custom: "Personnalisés",
  };
  const PROFILE_HINTS: Record<InputProfile, string> = {
    isolation: "Annulation d'écho, suppression de bruit, gain automatique et détection de la voix.",
    studio: "Audio pur, sans aucun traitement.",
    custom: "Vos propres réglages de traitement et de sensibilité.",
  };

  let { channelId, mayPrioritize, prioritized, onvoicesettings }: Props = $props();

  const input = $derived(voiceInput($app));
  const noise = $derived(input.processing.noiseSuppression || input.processing.advancedNoise || input.processing.aiNoise);
  const pttKey = $derived(keyLabel($app.settings.ui.ptt_key));
  const pttHeld = $derived($app.voice.pttHeld);
  const sending = $derived($app.voice.sending);
  const blocked = $derived($app.voice.muted || $app.voice.deafened || $app.voice.serverMuted);
  const replay = $derived(replayWanted($replayPrefs, channelId));
  const noiseHint = $derived(
    input.profile === "custom"
      ? $app.audio.noiseEngine === "advanced"
        ? "Filtre avancé exécuté sur cet appareil : souffle, ventilateur et clavier."
        : "Filtre les bruits de fond de votre micro."
      : `Passe au profil Personnalisés (actuellement : ${PROFILE_LABELS[input.profile].toLowerCase()}).`,
  );

  async function retryGate(): Promise<boolean> {
    return (await import("../lib/accountActions")).retryVoiceGate();
  }

  function pickProfile(next: InputProfile): void {
    if (next !== input.profile || $app.audio.inputProfile === null) {
      setAudioPrefs({ inputProfile: next });
    }
  }
</script>

{#if $app.voice.serverMuted && $app.voice.suppressed === true}
  <p class="alert" data-testid="self-speak-denied">Vous n'avez pas la permission de parler dans ce salon</p>
{:else if $app.voice.serverMuted}
  <p class="alert" data-testid="self-server-mute">Rendu muet par un modérateur</p>
{/if}
{#if $app.voice.serverDeafened}
  <p class="alert" data-testid="self-server-deaf">Mis en sourdine par un modérateur</p>
{/if}
{#if !$app.voice.microphone}
  <p class="hint" data-testid="voice-no-mic">Aucun microphone disponible : écoute seule.</p>
{:else if $app.voice.ungated}
  <GateNotice retry={retryGate} testid="voice-ungated" />
{/if}

<div class="switches">
  <RcordSwitch
    label="Suppression du bruit"
    hint={noiseHint}
    checked={noise}
    testid="dock-noise"
    onchange={(on) => setAudioPrefs(keepDetection(noisePatch(input.profile, on), $app.audio))}
  />
  {#if mayPrioritize}
    <RcordSwitch
      label="Voix prioritaire"
      hint="Baisse le volume des autres quand vous parlez."
      checked={prioritized}
      testid="dock-priority"
      onchange={() => void togglePrioritySpeaking()}
    />
  {/if}
  <RcordSwitch
    label="Replay des 30 dernières secondes"
    hint="Tampon local, aussi utilisé par les clips vidéo (60 secondes au plus), seulement avec les voix des participants qui l'ont aussi activé."
    checked={replay}
    testid="dock-replay"
    disabled={channelId === null}
    onchange={(on) => {
      if (channelId !== null) {
        setReplayPrefs({ channel: { id: channelId, wanted: on } });
      }
    }}
  />
</div>

<fieldset class="profiles">
  <legend>Profil d'entrée</legend>
  {#each INPUT_PROFILES as entry (entry)}
    <label class="profile" class:chosen={input.profile === entry} title={PROFILE_HINTS[entry]}>
      <input
        type="radio"
        name="dock-input-profile"
        value={entry}
        checked={input.profile === entry}
        data-testid={`dock-profile-${entry}`}
        onchange={() => pickProfile(entry)}
      />
      <span>{PROFILE_LABELS[entry]}</span>
    </label>
  {/each}
</fieldset>

{#if $app.voice.microphone && input.pushToTalk}
  <p class="live" class:held={pttHeld && !blocked} data-testid="ptt-indicator" data-held={pttHeld}>
    <span class="dot" aria-hidden="true"></span>
    <span>
      {#if blocked}
        Appuyer pour parler : micro coupé
      {:else if pttHeld}
        Micro ouvert : vous pouvez parler
      {:else}
        Appuyez sur {pttKey} pour parler
      {/if}
    </span>
  </p>
{/if}
{#if $app.voice.microphone && input.gate}
  <p
    class="live"
    class:held={sending && !blocked}
    data-testid="vad-indicator"
    data-sending={sending}
    title="Détection de la voix : le micro n'émet que lorsque vous parlez"
  >
    <span class="dot" aria-hidden="true"></span>
    <span>
      {#if blocked}
        Détection de la voix : micro coupé
      {:else if sending}
        Voix détectée : émission en cours
      {:else}
        Détection de la voix : en attente
      {/if}
    </span>
  </p>
{/if}

<button type="button" class="link" data-testid="open-voice-settings" onclick={() => onvoicesettings?.()}>
  Paramètres de voix
</button>

<style>
  .alert {
    margin: 0;
    padding: 6px 8px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-bg-danger-soft);
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-faint);
  }
  .switches {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .profiles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 8px 0 0;
    border: 0;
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
  .profile {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 6px;
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .profile:hover {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .profile.chosen {
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .profile input {
    margin: 0;
    accent-color: var(--rcord-accent);
  }
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 4px 8px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-muted);
    transition:
      border-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .live.held {
    border-color: var(--rcord-emerald);
    color: var(--rcord-text-strong);
  }
  .dot {
    flex: none;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background-color: var(--rcord-status-offline);
  }
  .live.held .dot {
    background-color: var(--rcord-emerald);
    box-shadow: 0 0 0 3px var(--rcord-glow-emerald);
  }
  .link {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background-color: transparent;
    color: var(--rcord-text-link);
    font-size: var(--rcord-font-size-sm);
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
