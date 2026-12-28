<script lang="ts">
  import { appearance } from "../../lib/appearance";
  import {
    FONT_PX_MAX,
    FONT_PX_MIN,
    TTS_RATE_MAX,
    TTS_RATE_MIN,
    display,
  } from "../../lib/displayPrefs";
  import { effectiveFontPx, setDisplay } from "../../lib/displayPrefsEdit";
  import type { TtsMode } from "../../lib/displayPrefs";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSlider from "../RcordSlider.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import { profileLook } from "../../lib/cosmeticIds";
  import type { ProfileLook } from "../../lib/cosmeticIds";
  import { writeOwn } from "../../lib/look";
  import { motionFollowsSystem, profileFrozen } from "../../lib/profileMotion";

  const ttsSupported = typeof window !== "undefined" && "speechSynthesis" in window;

  const prefs = $derived($display.accessibility);
  const fontPx = $derived(effectiveFontPx(prefs, $appearance.fontScale));

  function sample(): void {
    if (!ttsSupported) {
      return;
    }
    const utterance = new SpeechSynthesisUtterance("Bonjour, voici la lecture vocale de rcord.");
    utterance.rate = prefs.ttsRate;
    utterance.lang = $display.locale === "en" ? "en-US" : "fr-FR";
    window.speechSynthesis.cancel();
    window.speechSynthesis.speak(utterance);
  }

  function setProfileLook(patch: Partial<ProfileLook>): void {
    $profileLook = { ...$profileLook, ...patch };
    writeOwn("rcord.profileLook", JSON.stringify($profileLook));
  }
</script>

<div class="pane" data-testid="settings-panel-accessibility">
  <fieldset class="ui-section first">
    <legend>Lisibilité</legend>
    <RcordSwitch
      label="Contraste élevé"
      hint="Bordures plus marquées, textes secondaires plus clairs et anneau de focus plus épais."
      checked={prefs.contrast === "high"}
      testid="a11y-contrast"
      onchange={(on) => setDisplay({ accessibility: { contrast: on ? "high" : "normal" } })}
    />
    <RcordSlider
      label="Taille de police"
      testid="a11y-font-size"
      min={FONT_PX_MIN}
      max={FONT_PX_MAX}
      value={fontPx}
      marks={[12, 14, 16, 18, 20]}
      format={(value) => `${value} px`}
      onchange={(value) => setDisplay({ accessibility: { fontPx: value } })}
    />
    <div class="ui-actions">
      <button
        type="button"
        class="button-ghost"
        disabled={prefs.fontPx === null}
        data-testid="a11y-font-reset"
        onclick={() => setDisplay({ accessibility: { fontPx: null } })}
      >
        Revenir à la taille synchronisée ({Math.round((16 * $appearance.fontScale) / 100)} px)
      </button>
    </div>
    <RcordSlider
      label="Saturation des couleurs"
      testid="a11y-saturation"
      min={0}
      max={100}
      step={5}
      value={prefs.saturation}
      format={(value) => `${value} %`}
      onchange={(value) => setDisplay({ accessibility: { saturation: value } })}
    />
  </fieldset>
  <fieldset class="ui-section">
    <legend>Mouvement</legend>
    <RcordSwitch
      label="Réduire les animations"
      hint="Coupe les transitions, les fondus et les animations de l'interface, même si le système ne le demande pas."
      checked={prefs.reducedMotion}
      testid="a11y-reduced-motion"
      onchange={(on) => setDisplay({ accessibility: { reducedMotion: on } })}
    />
  </fieldset>
  <fieldset class="ui-section" data-testid="a11y-profiles">
    <legend>Profils</legend>
    <RcordSwitch
      label="Réduire les animations et décorations de profil"
      hint="Décorations d'avatar, effets de profil et avatars de la liste restent figés."
      checked={$profileFrozen}
      testid="a11y-profile-reduced"
      onchange={(on) => setProfileLook({ mode: on === $motionFollowsSystem ? "auto" : on ? "reduce" : "full" })}
    />
    <p class="ui-hint" data-testid="a11y-profile-mode">
      {#if $profileLook.mode === "auto"}
        Ce réglage suit votre système et l'option « Réduire les animations » : il s'active tout seul quand ils
        demandent moins de mouvement.
      {:else}
        Réglé à la main : il ne suit plus votre système.
        <button type="button" class="ui-link" data-testid="a11y-profile-auto" onclick={() => setProfileLook({ mode: "auto" })}>
          Suivre de nouveau le système
        </button>
      {/if}
    </p>
    <RcordSwitch
      label="Afficher les décorations d'avatar dans le chat"
      hint="Par défaut, les décorations n'apparaissent que sur les profils et dans la liste des membres."
      checked={$profileLook.chatDecorations}
      testid="a11y-chat-decorations"
      onchange={(on) => setProfileLook({ chatDecorations: on })}
    />
    <RcordSwitch
      label="Masquer les cosmétiques des autres membres"
      hint="Thèmes, décorations, effets, plaques, styles de pseudo et tags de serveur des autres ne s'affichent plus pour ce compte sur cet appareil. Les vôtres restent visibles pour vous comme pour les autres."
      checked={$profileLook.hideOthers}
      testid="a11y-hide-others"
      onchange={(on) => setProfileLook({ hideOthers: on })}
    />
  </fieldset>
  <fieldset class="ui-section">
    <legend>Lecture vocale</legend>
    {#if ttsSupported}
      <label class="ui-form-label">
        Lire les messages à voix haute
        <RcordSelect
          testid="a11y-tts"
          value={prefs.tts}
          options={[
            { value: "off" as TtsMode, label: "Jamais" },
            { value: "active" as TtsMode, label: "Nouveaux messages du salon ou de la conversation ouverte" },
          ]}
          onchange={(value) => setDisplay({ accessibility: { tts: value } })}
        />
      </label>
      <RcordSlider
        label="Débit de la voix"
        testid="a11y-tts-rate"
        min={TTS_RATE_MIN}
        max={TTS_RATE_MAX}
        step={0.1}
        value={prefs.ttsRate}
        format={(value) => `× ${value.toFixed(1)}`}
        onchange={(value) => setDisplay({ accessibility: { ttsRate: value } })}
      />
      <div class="ui-actions">
        <button type="button" class="button-secondary" data-testid="a11y-tts-sample" onclick={sample}>
          Écouter un exemple
        </button>
      </div>
      <p class="ui-hint">
        La synthèse vocale tourne sur cet appareil (voix du système) : aucun texte n'est envoyé à un service
        extérieur. Vos propres messages et les messages silencieux ne sont jamais lus.
      </p>
    {:else}
      <p class="ui-hint">Ce navigateur ne propose pas de synthèse vocale.</p>
    {/if}
  </fieldset>
  <p class="ui-hint">Ces réglages sont gardés sur cet appareil, pour ce compte seulement.</p>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
</style>
