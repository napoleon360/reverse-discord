<script lang="ts">
  import { ApiError } from "../lib/api";
  import { importLibraryGif } from "../lib/chatActions";
  import type { GifResult } from "../lib/chatActions";
  import { GIF_LIBRARY_TYPES, importIssue, parseGifTags } from "../lib/gifTags";
  import Icon from "./Icon.svelte";

  type Props = { onimported: (result: GifResult) => void; oncancel: () => void };

  const REFUSALS: Readonly<Record<number, string>> = {
    40098: "Animation trop lourde : réduisez le nombre d'images ou la taille.",
    40099: "Image trop grande pour la bibliothèque.",
    40100: "Fichier illisible : envoyez un GIF ou un WebP animé valide.",
    40104: "La bibliothèque de l'instance n'accepte pas d'import de votre compte.",
    40063: "Quota de stockage atteint.",
  };

  let { onimported, oncancel }: Props = $props();

  let file = $state<File | null>(null);
  let title = $state("");
  let tagsText = $state("");
  let busy = $state(false);
  let failure = $state<string | null>(null);

  const tags = $derived(parseGifTags(tagsText));
  const issue = $derived(file === null ? null : importIssue(file));

  function pick(event: Event): void {
    file = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
    if (file !== null && title.trim() === "") {
      title = file.name.replace(/\.[^.]+$/, "").slice(0, 100);
    }
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const blocking = importIssue(file) ?? tags.error;
    if (blocking !== null || file === null || busy) {
      failure = blocking;
      return;
    }
    busy = true;
    failure = null;
    try {
      onimported(await importLibraryGif(file, title.trim(), tags.tags));
    } catch (error) {
      failure =
        error instanceof ApiError
          ? (REFUSALS[error.code ?? 0] ?? (error.status === 413 ? "Un GIF de la bibliothèque pèse au plus 8 Mio." : error.message))
          : "Import impossible.";
    } finally {
      busy = false;
    }
  }
</script>

<form class="import" aria-label="Importer un GIF dans la bibliothèque" data-testid="gif-import-form" onsubmit={(event) => void submit(event)}>
  <label class="field">
    <span>Fichier (GIF ou WebP animé, 8 Mio au plus)</span>
    <input type="file" accept={GIF_LIBRARY_TYPES} data-testid="gif-import-file" onchange={pick} />
  </label>
  <label class="field">
    <span>Titre</span>
    <input type="text" bind:value={title} maxlength="100" data-testid="gif-import-title" />
  </label>
  <label class="field">
    <span>Tags (séparés par des virgules)</span>
    <input type="text" bind:value={tagsText} placeholder="chat, danse" data-testid="gif-import-tags" />
  </label>
  {#if issue !== null || tags.error !== null || failure !== null}
    <p class="error" role="alert">{failure ?? issue ?? tags.error}</p>
  {/if}
  <div class="actions">
    <button type="button" class="button-quiet ui-compact" onclick={oncancel}>Annuler</button>
    <button type="submit" class="button-primary ui-compact" disabled={busy || file === null} data-testid="gif-import-submit">
      <Icon name="upload" size={14} />
      <span>{busy ? "Import…" : "Ajouter à la bibliothèque"}</span>
    </button>
  </div>
</form>

<style>
  .import {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .field input {
    min-width: 0;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
  .error {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.75rem;
  }
</style>
