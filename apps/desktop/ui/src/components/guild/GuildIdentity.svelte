<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, idSegment, request } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { tagBadgeUrl } from "../../lib/cosmeticIds";
  import { TAG_BADGE_ITEMS } from "../../lib/cosmetics";
  import { colorFromHex, hexOf } from "../../lib/identityDraft";
  import TagPill from "../TagPill.svelte";

  type Props = { guildId: Id; canManage: boolean };
  type StoredTag = { text: string; badge: string; color: number };

  const TEXT = /^[A-Za-z0-9]{2,4}$/;
  const PRESETS: readonly string[] = ["#6366f1", "#0ea5e9", "#10b981", "#f59e0b", "#ef4444", "#ec4899"];

  let { guildId, canManage }: Props = $props();

  const uid = $props.id();
  let loaded = $state(false);
  let stored = $state<StoredTag | null>(null);
  let text = $state("");
  let badge = $state("shield");
  let color = $state("#6366f1");
  let busy = $state(false);
  let confirming = $state(false);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);

  const textValid = $derived(TEXT.test(text));
  const colorValue = $derived(colorFromHex(color));
  const preview = $derived(
    textValid && colorValue !== null ? { guild_id: guildId, text, badge, color: colorValue } : null,
  );
  const dirty = $derived(
    stored === null || stored.text !== text || stored.badge !== badge || stored.color !== colorValue,
  );

  onMount(() => {
    void request<StoredTag | null>("GET", `/guilds/${idSegment(guildId)}/tag`)
      .then((tag) => {
        adopt(tag);
        loaded = true;
      })
      .catch(() => {
        failure = "Le tag du serveur n'a pas pu être chargé.";
      });
  });

  function adopt(tag: StoredTag | null): void {
    stored = tag;
    if (tag !== null) {
      text = tag.text;
      badge = tag.badge;
      color = hexOf(tag.color);
    }
  }

  function explain(error: unknown, fallback: string): string {
    if (error instanceof ApiError && error.status === 429) {
      return "Trop de modifications du tag : réessayez dans quelques minutes.";
    }
    if (error instanceof ApiError && error.status === 403) {
      return "Il vous faut la permission « Gérer le serveur » pour modifier le tag.";
    }
    return fallback;
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || !textValid || colorValue === null) {
      return;
    }
    busy = true;
    notice = null;
    failure = null;
    try {
      adopt(await request<StoredTag>("PUT", `/guilds/${idSegment(guildId)}/tag`, { text, badge, color }));
      notice = "Tag du serveur enregistré : les membres peuvent l'afficher dans Profils.";
    } catch (error) {
      failure = explain(error, "Le tag n'a pas pu être enregistré : vérifiez le texte, puis réessayez.");
    } finally {
      busy = false;
    }
  }

  async function remove(): Promise<void> {
    if (!confirming) {
      confirming = true;
      return;
    }
    busy = true;
    notice = null;
    failure = null;
    try {
      await request<unknown>("DELETE", `/guilds/${idSegment(guildId)}/tag`);
      stored = null;
      text = "";
      notice = "Tag supprimé : il a été retiré de tous les profils qui l'affichaient.";
    } catch (error) {
      failure = explain(error, "Le tag n'a pas pu être supprimé. Réessayez dans un instant.");
    } finally {
      busy = false;
      confirming = false;
    }
  }
</script>

<form class="identity" onsubmit={save} data-testid="guild-identity">
  <fieldset class="ui-section first" disabled={!canManage || busy || !loaded}>
    <legend>Tag du serveur</legend>
    <p class="ui-hint">
      Les membres peuvent afficher ce tag à côté de leur nom, partout dans rcord. Deux à quatre lettres ou chiffres, sans
      accent.
    </p>
    <label class="ui-form-label">
      Texte du tag ({text.length}/4)
      <input
        class="ui-field tag-text"
        type="text"
        maxlength="4"
        autocomplete="off"
        spellcheck="false"
        bind:value={text}
        aria-invalid={text !== "" && !textValid}
        aria-describedby={`${uid}-rule`}
        data-testid="guild-tag-text"
      />
    </label>
    <p class="ui-hint" id={`${uid}-rule`} class:invalid={text !== "" && !textValid}>
      {text !== "" && !textValid ? "Utilisez 2 à 4 caractères parmi A–Z, a–z et 0–9." : "Exemple : RCD, GG, 42."}
    </p>
    <span class="ui-form-label" id={`${uid}-badges`}>Badge</span>
    <div class="badges" role="radiogroup" aria-labelledby={`${uid}-badges`}>
      {#each TAG_BADGE_ITEMS as item (item.id)}
        {@const art = tagBadgeUrl(item.id)}
        <button
          type="button"
          class="badge"
          role="radio"
          aria-checked={badge === item.id}
          aria-label={item.label}
          title={item.label}
          data-testid={`guild-tag-badge-${item.id}`}
          onclick={() => (badge = item.id)}
        >
          {#if art !== null}<span class="glyph" aria-hidden="true" style:--glyph={`url("${art}")`}></span>{/if}
        </button>
      {/each}
    </div>
    <div class="colors">
      <span class="ui-form-label">Couleur du badge</span>
      <div class="swatches">
        {#each PRESETS as preset (preset)}
          <button
            type="button"
            class="swatch"
            style:background-color={preset}
            aria-label={`Couleur ${preset}`}
            aria-pressed={color === preset}
            onclick={() => (color = preset)}
          ></button>
        {/each}
        <label class="custom">
          <input type="color" bind:value={color} data-testid="guild-tag-color" />
          Personnalisée
        </label>
      </div>
    </div>
    <div class="preview" aria-live="polite">
      <span class="ui-form-label">Aperçu</span>
      {#if preview !== null}
        <span class="sample" data-testid="guild-tag-preview"><strong>Votre nom</strong> <TagPill tag={preview} inert /></span>
      {:else}
        <span class="ui-hint">Saisissez un texte valide pour voir le tag.</span>
      {/if}
    </div>
    {#if failure}
      <p class="ui-alert danger" role="alert">{failure}</p>
    {/if}
    {#if notice}
      <p class="ui-alert success" role="status" data-testid="guild-tag-saved">{notice}</p>
    {/if}
    <div class="ui-actions">
      <button type="submit" class="button-primary" disabled={!textValid || !dirty} data-testid="guild-tag-save">
        {busy ? "Enregistrement…" : "Enregistrer le tag"}
      </button>
      {#if stored !== null}
        <button type="button" class="button-danger" data-testid="guild-tag-delete" onclick={() => void remove()}>
          {confirming ? "Confirmer la suppression" : "Supprimer le tag"}
        </button>
        {#if confirming}
          <button type="button" class="button-secondary" onclick={() => (confirming = false)}>Annuler</button>
        {/if}
      {/if}
    </div>
    {#if !canManage}
      <p class="ui-hint">Seuls les membres ayant la permission « Gérer le serveur » peuvent modifier le tag.</p>
    {/if}
  </fieldset>
</form>

<style>
  .identity {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .tag-text {
    max-width: 160px;
    font-weight: 700;
    letter-spacing: 0.06em;
  }
  .invalid {
    color: var(--rcord-text-danger);
  }
  .badges {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(40px, 1fr));
    gap: 6px;
    max-width: 420px;
  }
  .badge {
    display: grid;
    place-items: center;
    height: 40px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 6px;
    background-color: var(--rcord-bg-secondary);
    cursor: pointer;
  }
  .badge:hover {
    border-color: var(--rcord-border-strong);
  }
  .badge[aria-checked="true"] {
    border-color: var(--rcord-focus-ring);
    box-shadow: 0 0 0 1px var(--rcord-focus-ring);
  }
  .badge:focus-visible,
  .swatch:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .glyph {
    width: 20px;
    height: 20px;
    background-color: var(--rcord-text-strong);
    mask: var(--glyph) center / contain no-repeat;
  }
  .colors {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .swatch {
    width: 28px;
    height: 28px;
    border: 2px solid var(--rcord-border-muted);
    border-radius: 50%;
    cursor: pointer;
  }
  .swatch[aria-pressed="true"] {
    border-color: var(--rcord-text-strong);
  }
  .custom {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sample {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: fit-content;
    padding: 6px 10px;
    border-radius: 6px;
    background-color: var(--rcord-bg-primary);
    color: var(--rcord-text-strong);
  }
  @media (max-width: 767px) {
    .badge,
    .swatch {
      min-width: 44px;
      min-height: 44px;
    }
  }
  @media (forced-colors: active) {
    .glyph {
      background-color: ButtonText;
    }
  }
</style>
