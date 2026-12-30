<script lang="ts">
  import { hexOf, parseHex } from "../../lib/accent";
  import { THEMES, appearance } from "../../lib/appearance";
  import type { Theme } from "../../lib/appearance";
  import { display } from "../../lib/displayPrefs";
  import { effectiveFontPx } from "../../lib/displayPrefsEdit";
  import { chooseAppearance } from "../../lib/accountActions";
  import { APP_ICON_ITEMS, TYPING_ITEMS } from "../../lib/cosmetics";
  import { appIcon, iconHref, typingStyle } from "../../lib/identityPrefs";
  import type { AppIconChoice, TypingStyle } from "../../lib/identityPrefs";
  import { updateSettings } from "../../lib/store";

  type Props = { ongo: (section: "accessibility" | "custom-css") => void };

  let { ongo }: Props = $props();

  const loadErase = () => import("./LookErase.svelte");

  const THEME_LABELS: Readonly<Record<Theme, string>> = {
    dark: "Sombre",
    light: "Clair",
    midnight_obsidian: "Midnight Obsidian",
    abyssal_cyan: "Abyssal Cyan",
    crimson_eclipse: "Crimson Eclipse",
    emerald_forest: "Emerald Forest",
  };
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

  function pickIcon(id: string): void {
    updateSettings({ ui: { app_icon: id as AppIconChoice } });
  }

  function pickTyping(id: string): void {
    updateSettings({ ui: { typing_indicator: id as TypingStyle } });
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
  <fieldset class="ui-section" id="settings-anchor-app-icon">
    <legend>Icône de l'application</legend>
    <div class="icons" role="radiogroup" aria-label="Icône de l'application">
      {#each APP_ICON_ITEMS as item (item.id)}
        <label class="icon-card" class:chosen={$appIcon === item.id}>
          <input
            class="sr-only"
            type="radio"
            name="appearance-app-icon"
            value={item.id}
            checked={$appIcon === item.id}
            data-testid={`app-icon-${item.id}`}
            onchange={() => pickIcon(item.id)}
          />
          <img src={iconHref(item.id as AppIconChoice)} alt="" width="40" height="40" />
          <span class="theme-name">{item.label}</span>
        </label>
      {/each}
    </div>
    <p class="ui-hint">
      Change l'icône de l'onglet et, dans l'application de bureau, celle de la fenêtre et de la zone de notification. Le choix
      vous suit sur toutes vos sessions.
    </p>
  </fieldset>
  <fieldset class="ui-section" id="settings-anchor-typing">
    <legend>Indicateur de saisie</legend>
    <div class="typing-choices" role="radiogroup" aria-label="Indicateur de saisie">
      {#each TYPING_ITEMS as item (item.id)}
        <label class="typing-card" class:chosen={$typingStyle === item.id}>
          <input
            class="sr-only"
            type="radio"
            name="appearance-typing"
            value={item.id}
            checked={$typingStyle === item.id}
            data-testid={`typing-style-${item.id}`}
            onchange={() => pickTyping(item.id)}
          />
          <span class="typing-sample" data-style={item.id} aria-hidden="true">
            {#if item.id === "bar"}
              <span></span>
            {:else}
              <span></span><span></span><span></span>{#if item.id === "keyboard"}<span></span>{/if}
            {/if}
          </span>
          <span class="theme-name">{item.label}</span>
        </label>
      {/each}
    </div>
    <p class="ui-hint">L'animation s'arrête si vous avez réduit les animations dans Accessibilité.</p>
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
        <span>Couleurs de fond, police, rayons, image de fond et thèmes CSS, gardés sur cet appareil pour ce compte seulement.</span>
      </button>
    </div>
  </fieldset>
  <fieldset class="ui-section" id="settings-anchor-look-erase">
    <legend>Effacer ma personnalisation de cet appareil</legend>
    {#await loadErase()}
      <p class="ui-hint" role="status">Chargement…</p>
    {:then loaded}
      <loaded.default />
    {:catch}
      <p class="ui-alert danger" role="alert">
        Cette partie n'a pas pu être chargée. Vérifiez votre connexion, puis rechargez la page.
      </p>
    {/await}
  </fieldset>
</div>

<style>
  .icons,
  .typing-choices {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 8px;
  }
  .icon-card,
  .typing-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 10px 6px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 8px;
    background-color: var(--rcord-bg-secondary);
    color: var(--rcord-text-strong);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .icon-card:hover,
  .typing-card:hover {
    border-color: var(--rcord-border-strong);
  }
  .icon-card.chosen,
  .typing-card.chosen {
    border-color: var(--rcord-focus-ring);
    box-shadow: 0 0 0 1px var(--rcord-focus-ring);
  }
  .icon-card:has(:focus-visible),
  .typing-card:has(:focus-visible) {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .icon-card img {
    border-radius: 10px;
  }
  .typing-sample {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 20px;
  }
  .typing-sample span {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background-color: var(--rcord-text-strong);
  }
  .typing-sample[data-style="wave"] span:nth-child(2) {
    transform: translateY(-3px);
  }
  .typing-sample[data-style="bar"] span {
    width: 26px;
    height: 4px;
    border-radius: 2px;
  }
  .typing-sample[data-style="keyboard"] {
    padding: 2px;
    border: 1px solid var(--rcord-text-muted);
    border-radius: 3px;
  }
  .typing-sample[data-style="keyboard"] span {
    width: 5px;
    height: 4px;
    border-radius: 1px;
  }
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
