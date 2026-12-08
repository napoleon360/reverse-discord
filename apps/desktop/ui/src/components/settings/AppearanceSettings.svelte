<script lang="ts">
  import { hexOf, parseHex } from "../../lib/accent";
  import { THEMES, THEME_LABELS, appearance } from "../../lib/appearance";
  import type { Theme } from "../../lib/appearance";
  import { display, effectiveFontPx } from "../../lib/displayPrefs";
  import { chooseAppearance } from "../../lib/accountActions";

  type Props = { ongo: (section: "accessibility" | "custom-css") => void };

  let { ongo }: Props = $props();

  const THEME_CHOICES: ReadonlyArray<{ id: Theme; label: string }> = THEMES.map((id) => ({
    id,
    label: THEME_LABELS[id],
  }));
  const ACCENT_PRESETS: readonly string[] = [
    "#6366f1",
    "#8b5cf6",
    "#ec4899",
    "#f43f5e",
    "#f97316",
    "#eab308",
    "#10b981",
    "#06b6d4",
  ];

  let accentDraft = $state<string | null>(null);

  const accentValue = $derived(
    accentDraft ?? ($appearance.accent === null ? "#6366f1" : hexOf($appearance.accent)),
  );
  const fontPx = $derived(effectiveFontPx($display.accessibility, $appearance.fontScale));

  function pickAccent(raw: string): void {
    const value = parseHex(raw);
    accentDraft = null;
    if (value !== null) {
      chooseAppearance({ accent: value });
    }
  }

  function resetAccent(): void {
    accentDraft = null;
    chooseAppearance({ accent: null });
  }
</script>

<div class="pane" data-testid="settings-panel-appearance">
  <fieldset class="ui-section first" id="settings-anchor-theme">
    <legend>Thème</legend>
    <div class="themes" role="radiogroup" aria-label="Thème">
      {#each THEME_CHOICES as choice (choice.id)}
        <label class="theme-card" class:chosen={$appearance.theme === choice.id}>
          <input
            class="sr-only"
            type="radio"
            name="appearance-theme"
            value={choice.id}
            checked={$appearance.theme === choice.id}
            data-testid={`theme-${choice.id}`}
            onchange={() => chooseAppearance({ theme: choice.id })}
          />
          <span class="preview {choice.id}" aria-hidden="true">
            <span class="rail"></span>
            <span class="lines"><span></span><span></span><span class="mark"></span></span>
          </span>
          <span class="theme-name">{choice.label}</span>
        </label>
      {/each}
    </div>
  </fieldset>
  <fieldset class="ui-section" id="settings-anchor-accent">
    <legend>Couleur d'accentuation</legend>
    <div class="choices">
      {#each ACCENT_PRESETS as preset (preset)}
        <button
          type="button"
          class="accent-swatch"
          class:chosen={$appearance.accent !== null && hexOf($appearance.accent) === preset}
          style:background-color={preset}
          aria-label={`Accent ${preset}`}
          aria-pressed={$appearance.accent !== null && hexOf($appearance.accent) === preset}
          onclick={() => pickAccent(preset)}
        ></button>
      {/each}
      <label class="custom-accent">
        <input
          class="accent-input"
          type="color"
          value={accentValue}
          data-testid="accent-color"
          oninput={(event) => (accentDraft = (event.currentTarget as HTMLInputElement).value)}
          onchange={(event) => pickAccent((event.currentTarget as HTMLInputElement).value)}
        />
        Personnalisée
      </label>
      <button
        type="button"
        class="button-ghost"
        disabled={$appearance.accent === null}
        data-testid="accent-reset"
        onclick={resetAccent}
      >
        Couleur du thème
      </button>
    </div>
    <p class="ui-hint">
      Les textes et boutons accentués gardent un contraste d'au moins 4,5:1 : la teinte est éclaircie ou
      foncée au besoin. Thème et accent sont enregistrés sur le serveur pour toutes vos sessions.
    </p>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Aller plus loin</legend>
    <div class="links">
      <button type="button" class="link-card" data-testid="appearance-go-accessibility" onclick={() => ongo("accessibility")}>
        <strong>Taille du texte : {fontPx} px</strong>
        <span>Contraste, animations, saturation et taille de police, dans Accessibilité.</span>
      </button>
      <button type="button" class="link-card" data-testid="appearance-go-custom-css" onclick={() => ongo("custom-css")}>
        <strong>Personnalisation CSS & Modding local</strong>
        <span>Couleurs de fond, police, rayons, image de fond et thèmes CSS, gardés sur cet appareil.</span>
      </button>
    </div>
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: var(--rcord-space-3);
  }
  .theme-card {
    display: flex;
    flex-direction: column;
    gap: var(--rcord-space-2);
    padding: var(--rcord-space-2);
    border: 2px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-inset);
    cursor: pointer;
    transition: border-color var(--rcord-transition);
  }
  .theme-card:hover {
    border-color: var(--rcord-border-strong);
  }
  .theme-card.chosen {
    border-color: var(--rcord-brand);
  }
  .theme-card:focus-within {
    box-shadow: 0 0 0 3px var(--rcord-state-focus-glow);
  }
  .theme-name {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .preview {
    display: flex;
    gap: 6px;
    height: 56px;
    padding: 6px;
    border-radius: var(--rcord-radius-md);
    box-sizing: border-box;
  }
  .preview .rail {
    width: 14px;
    border-radius: var(--rcord-radius-sm);
    background-color: rgba(127, 127, 127, 0.28);
  }
  .lines {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: center;
    gap: 5px;
  }
  .lines span {
    height: 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: rgba(127, 127, 127, 0.4);
  }
  .lines span:nth-child(2) {
    width: 70%;
  }
  .lines .mark {
    width: 40%;
    background-color: var(--rcord-brand);
  }
  .preview.dark {
    background-color: var(--rcord-swatch-dark);
  }
  .preview.light {
    background-color: var(--rcord-swatch-light);
  }
  .preview.midnight_obsidian {
    background-color: var(--rcord-swatch-midnight-obsidian);
  }
  .preview.midnight_obsidian .mark {
    background-color: var(--rcord-swatch-midnight-obsidian-mark);
  }
  .preview.abyssal_cyan {
    background-color: var(--rcord-swatch-abyssal-cyan);
  }
  .preview.abyssal_cyan .mark {
    background-color: var(--rcord-swatch-abyssal-cyan-mark);
  }
  .preview.crimson_eclipse {
    background-color: var(--rcord-swatch-crimson-eclipse);
  }
  .preview.crimson_eclipse .mark {
    background-color: var(--rcord-swatch-crimson-eclipse-mark);
  }
  .preview.emerald_forest {
    background-color: var(--rcord-swatch-emerald-forest);
  }
  .preview.emerald_forest .mark {
    background-color: var(--rcord-swatch-emerald-forest-mark);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .accent-swatch {
    width: 2rem;
    height: 2rem;
    padding: 0;
    border: 2px solid var(--rcord-border-muted);
    border-radius: 50%;
    cursor: pointer;
  }
  .accent-swatch.chosen {
    border-color: var(--rcord-text-strong);
    box-shadow: 0 0 0 2px var(--rcord-focus-ring);
  }
  .custom-accent {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .accent-input {
    width: 2.5rem;
    height: 2rem;
    padding: 0;
    border: 0;
    background: transparent;
  }
  .links {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--rcord-space-3);
  }
  .link-card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: var(--rcord-space-3);
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    text-align: left;
    cursor: pointer;
  }
  .link-card strong {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
  }
  .link-card:hover {
    border-color: var(--rcord-brand);
  }
</style>
