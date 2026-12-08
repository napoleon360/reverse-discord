<script lang="ts">
  import { appearance } from "../../lib/appearance";
  import { AA_BODY, formatRatio, hexOfColor, parseHex, themedPalette } from "../../lib/contrast";
  import { decorationUrl, effectUrl, nameplateUrl, plateVeilFor } from "../../lib/cosmeticIds";
  import type { CosmeticDraft, Cosmetics } from "../../lib/cosmeticIds";
  import { DECORATION_ITEMS, EFFECT_ITEMS, NAMEPLATE_ITEMS, THEME_PRESETS } from "../../lib/cosmetics";
  import { accentColor, initials } from "../../lib/format";
  import { profileFrozen } from "../../lib/profileMotion";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = {
    draft: CosmeticDraft;
    scope: "user" | "guild";
    name: string;
    username: string;
    userId: string;
    picture: string | null;
    inherited?: Cosmetics;
    disabled?: boolean;
    onchange: (next: CosmeticDraft) => void;
  };

  let { draft, scope, name, username, userId, picture, inherited, disabled = false, onchange }: Props = $props();

  const uid = $props.id();
  const noneLabel = $derived(scope === "user" ? "Aucune" : "Comme votre profil principal");
  const noneEffect = $derived(scope === "user" ? "Aucun" : "Comme votre profil principal");
  const shown = $derived({
    theme: draft.theme ?? inherited?.theme ?? null,
    avatar_decoration: draft.avatar_decoration ?? inherited?.avatar_decoration ?? null,
    profile_effect: draft.profile_effect ?? inherited?.profile_effect ?? null,
    nameplate: draft.nameplate ?? inherited?.nameplate ?? null,
  });
  const palette = $derived(draft.theme === null ? null : themedPalette(draft.theme.primary, draft.theme.accent));
  const shownPalette = $derived(shown.theme === null ? null : themedPalette(shown.theme.primary, shown.theme.accent));
  const decoration = $derived(shown.avatar_decoration === null ? null : decorationUrl(shown.avatar_decoration, $profileFrozen));
  const effect = $derived(shown.profile_effect === null ? null : effectUrl(shown.profile_effect, $profileFrozen));
  const plate = $derived(shown.nameplate === null ? null : nameplateUrl(shown.nameplate));
  const veil = $derived(shown.nameplate === null ? 0 : plateVeilFor($appearance.theme, shown.nameplate));

  function patch(change: Partial<CosmeticDraft>): void {
    onchange({ ...draft, ...change });
  }

  function toggleTheme(on: boolean): void {
    const first = THEME_PRESETS[0];
    patch({ theme: on && first !== undefined ? { primary: first.primary, accent: first.accent } : null });
  }

  function color(which: "primary" | "accent", raw: string): void {
    const value = parseHex(raw);
    if (value === null || draft.theme === null) {
      return;
    }
    patch({ theme: { ...draft.theme, [which]: value } });
  }
</script>

<div class="editor" data-testid={`cosmetics-editor-${scope}`}>
  <div class="choices">
    <div class="block">
      <RcordSwitch
        checked={draft.theme !== null}
        label={scope === "user" ? "Thème de profil bicolore" : "Thème propre à ce serveur"}
        hint="Le texte de votre carte s'adapte tout seul pour rester lisible, quelles que soient les couleurs."
        testid={`${scope}-theme-toggle`}
        {disabled}
        onchange={toggleTheme}
      />
      {#if draft.theme !== null}
        <div class="presets" role="radiogroup" aria-label="Palettes harmonieuses">
          {#each THEME_PRESETS as preset (preset.id)}
            <button
              type="button"
              class="preset"
              role="radio"
              aria-checked={draft.theme.primary === preset.primary && draft.theme.accent === preset.accent}
              aria-label={preset.label}
              title={preset.label}
              data-testid={`${scope}-theme-preset-${preset.id}`}
              {disabled}
              style:background-image={`linear-gradient(135deg, ${hexOfColor(preset.primary)} 0%, ${hexOfColor(preset.accent)} 100%)`}
              onclick={() => patch({ theme: { primary: preset.primary, accent: preset.accent } })}
            ></button>
          {/each}
        </div>
        <div class="colors">
          <label class="color">
            Couleur principale
            <input
              type="color"
              value={hexOfColor(draft.theme.primary)}
              {disabled}
              data-testid={`${scope}-theme-primary`}
              oninput={(event) => color("primary", (event.currentTarget as HTMLInputElement).value)}
            />
          </label>
          <label class="color">
            Couleur d'accentuation
            <input
              type="color"
              value={hexOfColor(draft.theme.accent)}
              {disabled}
              data-testid={`${scope}-theme-accent`}
              oninput={(event) => color("accent", (event.currentTarget as HTMLInputElement).value)}
            />
          </label>
          {#if palette !== null}
            <p class="ratio" data-testid={`${scope}-theme-contrast`}>
              Contraste du texte : <strong>{formatRatio(palette.ratio)}</strong>
              {palette.ratio >= AA_BODY ? "(conforme WCAG AA)" : ""}
            </p>
          {/if}
        </div>
      {/if}
    </div>

    <div class="block">
      <span class="ui-form-label" id={`${uid}-decorations`}>Décoration d'avatar</span>
      <div class="grid" role="radiogroup" aria-labelledby={`${uid}-decorations`}>
        <button
          type="button"
          class="tile"
          role="radio"
          aria-checked={draft.avatar_decoration === null}
          data-testid={`${scope}-decoration-none`}
          {disabled}
          onclick={() => patch({ avatar_decoration: null })}
        >
          <span class="thumb empty" aria-hidden="true"></span>
          <span class="label">{noneLabel}</span>
        </button>
        {#each DECORATION_ITEMS as item (item.id)}
          <button
            type="button"
            class="tile"
            role="radio"
            aria-checked={draft.avatar_decoration === item.id}
            data-testid={`${scope}-decoration-${item.id}`}
            {disabled}
            onclick={() => patch({ avatar_decoration: item.id })}
          >
            <span class="thumb" aria-hidden="true">
              <span class="face"></span>
              <img src={decorationUrl(item.id, true)} alt="" loading="lazy" />
            </span>
            <span class="label">{item.label}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="block">
      <span class="ui-form-label" id={`${uid}-effects`}>Effet de profil</span>
      <div class="grid" role="radiogroup" aria-labelledby={`${uid}-effects`}>
        <button
          type="button"
          class="tile"
          role="radio"
          aria-checked={draft.profile_effect === null}
          data-testid={`${scope}-effect-none`}
          {disabled}
          onclick={() => patch({ profile_effect: null })}
        >
          <span class="thumb tall empty" aria-hidden="true"></span>
          <span class="label">{noneEffect}</span>
        </button>
        {#each EFFECT_ITEMS as item (item.id)}
          <button
            type="button"
            class="tile"
            role="radio"
            aria-checked={draft.profile_effect === item.id}
            data-testid={`${scope}-effect-${item.id}`}
            {disabled}
            onclick={() => patch({ profile_effect: item.id })}
          >
            <span class="thumb tall" aria-hidden="true"><img src={effectUrl(item.id, true)} alt="" loading="lazy" /></span>
            <span class="label">{item.label}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="block">
      <span class="ui-form-label" id={`${uid}-plates`}>Plaque de nom (liste des membres)</span>
      <div class="grid wide" role="radiogroup" aria-labelledby={`${uid}-plates`}>
        <button
          type="button"
          class="tile"
          role="radio"
          aria-checked={draft.nameplate === null}
          data-testid={`${scope}-nameplate-none`}
          {disabled}
          onclick={() => patch({ nameplate: null })}
        >
          <span class="thumb plate empty" aria-hidden="true"></span>
          <span class="label">{noneLabel}</span>
        </button>
        {#each NAMEPLATE_ITEMS as item (item.id)}
          <button
            type="button"
            class="tile"
            role="radio"
            aria-checked={draft.nameplate === item.id}
            data-testid={`${scope}-nameplate-${item.id}`}
            {disabled}
            onclick={() => patch({ nameplate: item.id })}
          >
            <span class="thumb plate" aria-hidden="true"><img src={nameplateUrl(item.id)} alt="" loading="lazy" /></span>
            <span class="label">{item.label}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>

  <div class="preview" role="group" aria-label="Aperçu en direct">
    <span class="ui-form-label">Aperçu</span>
    <div
      class="mini-card"
      class:themed={shownPalette !== null}
      data-testid={`${scope}-preview-card`}
      style:background-image={shown.theme === null
        ? undefined
        : `linear-gradient(180deg, ${hexOfColor(shown.theme.primary)} 0%, ${hexOfColor(shown.theme.accent)} 100%)`}
      style:--mini-text={shownPalette?.text}
      style:--mini-muted={shownPalette?.muted}
      style:--mini-panel={shownPalette?.panel}
      style:--mini-cutout={shown.theme === null ? undefined : hexOfColor(shown.theme.primary)}
    >
      {#if effect !== null}
        <img class="mini-effect" src={effect} alt="" />
      {/if}
      <span class="mini-banner" style:background-color={shown.theme === null ? accentColor(userId) : "transparent"}></span>
      <span class="mini-avatar" style:background={picture === null ? accentColor(userId) : undefined}>
        {#if picture}<img class="mini-face" src={picture} alt="" />{:else}{initials(name)}{/if}
        {#if decoration !== null}<img class="mini-decoration" src={decoration} alt="" />{/if}
      </span>
      <span class="mini-panel">
        <strong>{name}</strong>
        <small>@{username}</small>
      </span>
    </div>
    <div class="row-preview" data-testid={`${scope}-preview-row`}>
      {#if plate !== null}
        <img class="plate-art" src={plate} alt="" />
        <span class="plate-veil" style:opacity={veil}></span>
      {/if}
      <span class="row-avatar" style:background={picture === null ? accentColor(userId) : undefined}>
        {#if picture}<img class="row-face" src={picture} alt="" />{:else}{initials(name)}{/if}
        {#if decoration !== null}<img class="row-decoration" src={decoration} alt="" />{/if}
      </span>
      <span class="row-name">{name}</span>
    </div>
  </div>
</div>

<style>
  .editor {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 248px;
    gap: 20px;
    align-items: start;
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .preset {
    width: 32px;
    height: 32px;
    padding: 0;
    border: 2px solid var(--border-subtle);
    border-radius: 50%;
    cursor: pointer;
  }
  .preset[aria-checked="true"] {
    border-color: var(--text-strong);
    box-shadow: 0 0 0 2px var(--focus-ring);
  }
  .colors {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px;
  }
  .color {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  .color input {
    width: 72px;
    height: 36px;
    padding: 2px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: transparent;
  }
  .ratio {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .ratio strong {
    color: var(--text-strong);
    font-variant-numeric: tabular-nums;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 8px;
  }
  .grid.wide {
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 8px 6px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
    color: var(--text-normal);
    font: inherit;
    font-size: 0.75rem;
    cursor: pointer;
  }
  .tile:hover:not(:disabled) {
    border-color: var(--border-strong);
  }
  .tile[aria-checked="true"] {
    border-color: var(--brand);
    box-shadow: 0 0 0 1px var(--brand);
  }
  .tile:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .thumb {
    position: relative;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
  }
  .thumb img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .thumb .face {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background-color: var(--surface-raised);
  }
  .thumb.tall {
    width: 44px;
    height: 72px;
    overflow: hidden;
    border-radius: var(--radius-md);
    background-color: var(--media-bg);
  }
  .thumb.tall img {
    object-fit: cover;
  }
  .thumb.plate {
    width: 100%;
    height: 28px;
    overflow: hidden;
    border-radius: var(--radius-sm);
    background-color: var(--surface-sidebar);
  }
  .thumb.empty {
    border: 1px dashed var(--border-muted);
    border-radius: 50%;
    box-sizing: border-box;
  }
  .thumb.tall.empty,
  .thumb.plate.empty {
    border-radius: var(--radius-md);
    background-color: transparent;
  }
  .preview {
    position: sticky;
    top: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .mini-card {
    --mini-text: var(--text-normal);
    --mini-muted: var(--text-muted);
    --mini-panel: transparent;
    --mini-cutout: var(--bg-floating);
    position: relative;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-xl);
    background-color: var(--bg-floating);
    color: var(--mini-text);
  }
  .mini-effect {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
  }
  .mini-banner {
    height: 64px;
  }
  .mini-avatar {
    position: relative;
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    margin: -32px 0 0 12px;
    border: 4px solid var(--mini-cutout);
    border-radius: 50%;
    background-color: var(--mini-cutout);
    color: var(--text-on-accent);
    font-weight: 700;
  }
  .mini-face {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .mini-decoration {
    position: absolute;
    top: -10px;
    left: -10px;
    width: 84px;
    height: 84px;
  }
  .mini-panel {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 8px;
    padding: 8px;
    border-radius: var(--radius-md);
    background-color: var(--mini-panel);
  }
  .mini-panel strong {
    color: var(--mini-text);
  }
  .mini-panel small {
    color: var(--mini-muted);
  }
  .row-preview {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 5px 8px;
    overflow: hidden;
    border-radius: var(--radius-lg);
    background-color: var(--surface-sidebar);
  }
  .plate-art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    -webkit-mask-image: linear-gradient(to left, var(--text-strong) 30%, transparent 100%);
    mask-image: linear-gradient(to left, var(--text-strong) 30%, transparent 100%);
  }
  .plate-veil {
    position: absolute;
    inset: 0;
    background-color: var(--surface-sidebar);
  }
  .row-avatar {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .row-face {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .row-decoration {
    position: absolute;
    top: -5px;
    left: -5px;
    width: 42px;
    height: 42px;
  }
  .row-name {
    position: relative;
    min-width: 0;
    overflow: hidden;
    color: var(--text-normal);
    font-size: 0.875rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @media (max-width: 900px) {
    .editor {
      grid-template-columns: minmax(0, 1fr);
    }
    .preview {
      position: static;
    }
  }
  @media (max-width: 767px) {
    .tile {
      min-height: 44px;
    }
    .preset {
      width: 44px;
      height: 44px;
    }
  }
</style>
