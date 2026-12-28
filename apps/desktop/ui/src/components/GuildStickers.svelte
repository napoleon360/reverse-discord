<script lang="ts">
  import { onMount } from "svelte";
  import { absoluteUrl } from "../lib/api";
  import type { Id } from "../lib/api";
  import { deleteSticker, editSticker, guildStickers, loadStickers, uploadSticker } from "../lib/chatActions";
  import type { Sticker } from "../lib/chatActions";
  import { displayName, formatBytes } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import Icon from "./Icon.svelte";
  import SlotCount from "./guild/SlotCount.svelte";

  type Props = { guildId: Id; canManage: boolean };

  const STICKER_TYPES = "image/png,image/apng,image/webp,image/gif";
  const STICKER_MAX_BYTES = 512 * 1024;
  const NAME_PATTERN = /^[\p{L}\p{N} _-]{2,30}$/u;

  let { guildId, canManage }: Props = $props();

  let stickers = $state<Sticker[] | null>(null);
  let name = $state("");
  let tags = $state("");
  let file = $state<File | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let input = $state<HTMLInputElement | undefined>(undefined);
  let editing = $state<{ id: Id; name: string; tags: string } | null>(null);

  const validName = $derived(NAME_PATTERN.test(name.trim()));
  const ownId = $derived($app.user?.id ?? null);

  async function refresh(): Promise<void> {
    try {
      stickers = await guildStickers(guildId);
    } catch {
      stickers = [];
      error = "Les autocollants n'ont pas pu être chargés.";
    }
    void loadStickers(true).catch(() => undefined);
  }

  onMount(() => {
    void refresh();
  });

  function pick(event: Event): void {
    const target = event.currentTarget as HTMLInputElement;
    file = target.files?.[0] ?? null;
    error = null;
    if (file !== null && file.size > STICKER_MAX_BYTES) {
      error = "Image trop lourde : 512 Ko au maximum.";
    }
    if (file !== null && name.trim() === "") {
      name = file.name.replace(/\.[^.]+$/, "").replace(/[^\p{L}\p{N} _-]+/gu, " ").trim().slice(0, 30);
    }
  }

  async function upload(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || file === null || !validName || file.size > STICKER_MAX_BYTES) {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    const issue = await uploadSticker(guildId, name.trim(), tags.trim(), file);
    busy = false;
    if (issue === null) {
      notice = `Autocollant « ${name.trim()} » ajouté.`;
      name = "";
      tags = "";
      file = null;
      if (input !== undefined) {
        input.value = "";
      }
      await refresh();
    } else {
      error = issue;
    }
  }

  async function save(): Promise<void> {
    if (editing === null || busy) {
      return;
    }
    busy = true;
    const issue = await editSticker(guildId, editing.id, editing.name.trim(), editing.tags.trim());
    busy = false;
    if (issue === null) {
      editing = null;
      await refresh();
    } else {
      error = issue;
    }
  }

  async function remove(sticker: Sticker): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    const issue = await deleteSticker(guildId, sticker.id);
    busy = false;
    if (issue === null) {
      await refresh();
    } else {
      error = issue;
    }
  }

  function canDelete(sticker: Sticker): boolean {
    return canManage || (sticker.creator_id ?? null) === ownId;
  }
</script>

<div class="guild-stickers" data-testid="guild-stickers">
  <p class="ui-hint">
    Les autocollants de ce serveur s'envoient depuis le bouton GIF du compositeur, partout où ses membres écrivent
    (autres serveurs et messages privés compris). <SlotCount {guildId} kind="stickers" count={stickers?.length ?? 0} />
  </p>

  {#if canManage}
    <form class="ui-section upload" onsubmit={upload}>
      <fieldset disabled={busy}>
        <legend>Ajouter un autocollant</legend>
        <label class="ui-form-label">
          Image (PNG, APNG, WebP ou GIF, {formatBytes(STICKER_MAX_BYTES)} au plus, 1024 × 1024 au plus)
          <input
            bind:this={input}
            class="ui-field"
            type="file"
            accept={STICKER_TYPES}
            onchange={pick}
            data-testid="sticker-file"
          />
        </label>
        <label class="ui-form-label">
          Nom (2 à 30 caractères)
          <input class="ui-field" type="text" bind:value={name} maxlength="30" data-testid="sticker-name" />
        </label>
        <label class="ui-form-label">
          Mots-clés (séparés par des virgules)
          <input class="ui-field" type="text" bind:value={tags} maxlength="200" data-testid="sticker-tags" />
        </label>
        <div class="ui-actions">
          <button
            class="button-primary"
            type="submit"
            disabled={file === null || !validName}
            data-testid="sticker-upload"
          >
            <Icon name="upload" size={16} />
            {busy ? "Envoi…" : "Ajouter"}
          </button>
        </div>
      </fieldset>
    </form>
  {/if}

  {#if error}
    <p class="ui-alert danger" role="alert" data-testid="sticker-error">{error}</p>
  {/if}
  {#if notice}
    <p class="ui-alert success" role="status">{notice}</p>
  {/if}

  <ul class="list" aria-label="Autocollants du serveur">
    {#each stickers ?? [] as sticker (sticker.id)}
      <li data-testid="guild-sticker">
        <img src={absoluteUrl(sticker.url) ?? ""} alt="" loading="lazy" />
        {#if editing?.id === sticker.id}
          <span class="text">
            <input class="ui-field" type="text" bind:value={editing.name} maxlength="30" aria-label="Nom" />
            <input class="ui-field" type="text" bind:value={editing.tags} maxlength="200" aria-label="Mots-clés" />
            <span class="row">
              <button type="button" class="button-primary" disabled={busy} onclick={() => void save()}>Enregistrer</button>
              <button type="button" class="button-quiet" onclick={() => (editing = null)}>Annuler</button>
            </span>
          </span>
        {:else}
          <span class="text">
            <strong>{sticker.name}</strong>
            <small>
              {sticker.format.toUpperCase()} · {formatBytes(sticker.size_bytes)}{sticker.tags === "" ? "" : ` · ${sticker.tags}`}
              {#if sticker.creator_id}
                · ajouté par {displayName(findUser($app, sticker.creator_id), sticker.creator_id)}
              {/if}
            </small>
          </span>
          {#if canManage}
            <button
              type="button"
              class="icon-button"
              title="Modifier"
              aria-label={`Modifier l'autocollant ${sticker.name}`}
              disabled={busy}
              onclick={() => (editing = { id: sticker.id, name: sticker.name, tags: sticker.tags })}
            >
              <Icon name="pencil" size={16} />
            </button>
          {/if}
          {#if canDelete(sticker)}
            <button
              type="button"
              class="icon-button"
              title="Supprimer"
              aria-label={`Supprimer l'autocollant ${sticker.name}`}
              disabled={busy}
              onclick={() => void remove(sticker)}
            >
              <Icon name="trash" size={16} />
            </button>
          {/if}
        {/if}
      </li>
    {:else}
      <li class="ui-empty">{stickers === null ? "Chargement…" : "Aucun autocollant pour l'instant."}</li>
    {/each}
  </ul>
</div>

<style>
  .guild-stickers {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .upload fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .upload legend {
    margin-bottom: 4px;
    color: var(--text-strong);
    font-weight: 700;
  }
  .list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary);
  }
  .list img {
    flex: none;
    width: 64px;
    height: 64px;
    object-fit: contain;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .text strong {
    overflow: hidden;
    color: var(--text-strong);
    text-overflow: ellipsis;
  }
  .text small {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .row {
    display: flex;
    gap: 6px;
  }
</style>
