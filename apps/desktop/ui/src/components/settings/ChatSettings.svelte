<script lang="ts">
  import { display } from "../../lib/displayPrefs";
  import { setDisplay } from "../../lib/displayPrefsEdit";
  import type { ChatDensity, ClockFormat, SpoilerMode, TimestampMode } from "../../lib/displayPrefs";
  import { formatTime } from "../../lib/format";
  import { app, updateSettings } from "../../lib/store";
  import { setShowEmbeds } from "../../lib/accountActions";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  const DENSITIES: ReadonlyArray<{ value: ChatDensity; label: string; hint: string }> = [
    { value: "cozy", label: "Confort", hint: "Avatar et nom au-dessus de chaque groupe de messages." },
    { value: "compact", label: "Compact", hint: "Nom et message sur la même ligne, petit avatar, plus de messages à l'écran." },
  ];

  const chat = $derived($display.chat);
  const example = $derived(formatTime($app.user?.id ?? "0", chat.clock, $display.locale));
</script>

<div class="pane" data-testid="settings-panel-chat">
  <fieldset class="ui-section first">
    <legend>Affichage des messages</legend>
    <div class="densities" role="radiogroup" aria-label="Mode d'affichage">
      {#each DENSITIES as density (density.value)}
        <label class="density" class:chosen={chat.density === density.value}>
          <input
            class="sr-only"
            type="radio"
            name="chat-density"
            value={density.value}
            checked={chat.density === density.value}
            data-testid={`chat-density-${density.value}`}
            onchange={() => setDisplay({ chat: { density: density.value } })}
          />
          <strong>{density.label}</strong>
          <span>{density.hint}</span>
        </label>
      {/each}
    </div>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Horodatage</legend>
    <label class="ui-form-label">
      Afficher l'heure des messages
      <RcordSelect
        testid="chat-timestamps"
        value={chat.timestamps}
        options={[
          { value: "always" as TimestampMode, label: "Toujours" },
          { value: "hover" as TimestampMode, label: "Au survol du message" },
        ]}
        onchange={(value) => setDisplay({ chat: { timestamps: value } })}
      />
    </label>
    <label class="ui-form-label">
      Format de l'heure
      <RcordSelect
        testid="chat-clock"
        value={chat.clock}
        options={[
          { value: "24h" as ClockFormat, label: "24 heures" },
          { value: "12h" as ClockFormat, label: "12 heures (AM/PM)" },
        ]}
        onchange={(value) => setDisplay({ chat: { clock: value } })}
      />
    </label>
    <p class="ui-hint" data-testid="chat-clock-example">Exemple : {example}</p>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Spoilers</legend>
    <label class="ui-form-label">
      Afficher les spoilers
      <RcordSelect
        testid="chat-spoilers"
        value={chat.spoilers}
        options={[
          { value: "click" as SpoilerMode, label: "Au clic" },
          { value: "hover" as SpoilerMode, label: "Au survol" },
          { value: "never" as SpoilerMode, label: "Jamais" },
          { value: "always" as SpoilerMode, label: "Toujours" },
        ]}
        onchange={(value) => setDisplay({ chat: { spoilers: value } })}
      />
    </label>
    <p class="ui-hint">
      S'applique au texte entre <code>||barres||</code> et aux images ou fichiers marqués comme spoiler. « Jamais »
      garde tout masqué, même au clic.
    </p>
  </fieldset>
  <fieldset class="ui-section" id="settings-anchor-embeds">
    <legend>Aperçus</legend>
    <RcordSwitch
      label="Afficher les aperçus de liens et lecteurs intégrés"
      hint="Les aperçus viennent de votre serveur rcord : aucun site tiers n'est contacté tant que vous ne lancez pas une lecture."
      checked={$app.showEmbeds}
      testid="embeds-toggle"
      onchange={(on) => setShowEmbeds(on)}
    />
  </fieldset>
  <fieldset class="ui-section" id="settings-anchor-data-saver">
    <legend>Données</legend>
    <RcordSwitch
      label="Mode économie de données"
      hint="Les images lourdes, GIF, vidéos et aperçus de liens attendent un clic avant de se charger, et la vidéo envoyée en appel passe à un débit réduit. Réglage enregistré sur votre compte."
      checked={$app.settings.ui.data_saver_mode === true}
      testid="data-saver-toggle"
      onchange={(on) => updateSettings({ ui: { data_saver_mode: on } })}
    />
  </fieldset>
  <fieldset class="ui-section">
    <legend>Emojis et réactions</legend>
    <RcordSwitch
      label="Agrandir les emojis envoyés seuls"
      checked={chat.jumboEmoji}
      testid="chat-jumbo"
      onchange={(on) => setDisplay({ chat: { jumboEmoji: on } })}
    />
    <RcordSwitch
      label="Afficher les réactions sous les messages"
      checked={chat.reactions}
      testid="chat-reactions"
      onchange={(on) => setDisplay({ chat: { reactions: on } })}
    />
  </fieldset>
  <fieldset class="ui-section">
    <legend>Blocs de code</legend>
    <RcordSwitch
      label="Retour à la ligne automatique"
      hint="Les longues lignes passent à la ligne au lieu de défiler horizontalement."
      checked={chat.codeWrap}
      testid="chat-code-wrap"
      onchange={(on) => setDisplay({ chat: { codeWrap: on } })}
    />
  </fieldset>
  <p class="ui-hint">
    Ces réglages s'appliquent aussitôt et restent sur cet appareil, pour ce compte seulement. Deux exceptions : les aperçus
    valent pour tous les comptes de cet appareil, et l'économie de données est enregistrée sur votre compte.
  </p>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .densities {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--rcord-space-3);
  }
  .density {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: var(--rcord-space-3);
    border: 2px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    cursor: pointer;
  }
  .density strong {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-base);
  }
  .density.chosen {
    border-color: var(--rcord-brand);
  }
  .density:focus-within {
    box-shadow: 0 0 0 3px var(--rcord-state-focus-glow);
  }
</style>
