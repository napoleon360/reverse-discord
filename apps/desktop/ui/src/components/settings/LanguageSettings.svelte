<script lang="ts">
  import { display } from "../../lib/displayPrefs";
  import { setDisplay } from "../../lib/displayPrefsEdit";
  import type { Locale } from "../../lib/displayPrefs";
  import RcordSelect from "../RcordSelect.svelte";

  const LANGUAGES: ReadonlyArray<{ value: Locale; label: string; hint: string }> = [
    { value: "fr", label: "Français", hint: "Langue complète de l'interface" },
    { value: "en", label: "English", hint: "Menus des paramètres, dates et lecture vocale" },
  ];
</script>

<div class="pane" data-testid="settings-panel-language">
  <fieldset class="ui-section first">
    <legend>Langue de l'interface</legend>
    <RcordSelect
      testid="language-select"
      label="Langue"
      value={$display.locale}
      options={LANGUAGES}
      onchange={(value) => setDisplay({ locale: value })}
    />
    <p class="ui-hint">
      {#if $display.locale === "en"}
        English already applies to the settings menu, dates, times and text-to-speech. The rest of the interface
        is still in French while the translation is being prepared.
      {:else}
        Le français s'applique partout. L'anglais traduit déjà le menu des paramètres, les dates, les heures et la
        lecture vocale ; le reste de l'interface reste en français le temps de la traduction.
      {/if}
    </p>
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
</style>
