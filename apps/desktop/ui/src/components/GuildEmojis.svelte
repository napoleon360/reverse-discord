<script lang="ts">
  import { EMOJI_MAX_BYTES, emojiUrl } from "../lib/apiAll";
  import type { CustomEmoji, Id } from "../lib/apiAll";
  import { displayName, formatBytes } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import { addGuildEmoji, removeGuildEmoji } from "../lib/guildActions";
  import Icon from "./Icon.svelte";
  import SlotCount from "./guild/SlotCount.svelte";
  import GuildSuperReactions from "./GuildSuperReactions.svelte";

  type Props = { guildId: Id; canManage: boolean };

  const NAME_PATTERN = /^[A-Za-z0-9_]{2,32}$/;
  const EMOJI_TYPES = "image/png,image/webp,image/gif";

  let { guildId, canManage }: Props = $props();

  let name = $state("");
  let file = $state<File | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let input = $state<HTMLInputElement | undefined>(undefined);

  const emojis = $derived($app.emojis[guildId] ?? []);
  const validName = $derived(NAME_PATTERN.test(name.trim()));
  const ownId = $derived($app.user?.id ?? null);

  function suggestName(picked: File): string {
    const base = picked.name.replace(/\.[^.]+$/, "").replace(/[^A-Za-z0-9_]+/g, "_");
    return base.slice(0, 32).replace(/^_+|_+$/g, "");
  }

  function pick(event: Event): void {
    const target = event.currentTarget as HTMLInputElement;
    file = target.files?.[0] ?? null;
    error = null;
    if (file !== null && name.trim() === "") {
      name = suggestName(file);
    }
  }

  async function upload(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || file === null || !validName) {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    const outcome = await addGuildEmoji(guildId, name.trim(), file);
    busy = false;
    if (outcome.ok) {
      notice = `Emoji :${outcome.value.name}: ajouté.`;
      name = "";
      file = null;
      if (input !== undefined) {
        input.value = "";
      }
    } else {
      error = outcome.error;
    }
  }

  async function remove(emoji: CustomEmoji): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    const outcome = await removeGuildEmoji(guildId, emoji.id);
    busy = false;
    if (!outcome.ok) {
      error = outcome.error;
    }
  }

  function canDelete(emoji: CustomEmoji): boolean {
    return canManage || emoji.creator_id === ownId;
  }
</script>

<div class="guild-emojis" data-testid="guild-emojis">
  <p class="ui-hint">
    Les emojis de ce serveur sont utilisables par ses membres partout : dans les autres serveurs,
    les messages privés et les réactions. <SlotCount {guildId} kind="emojis" count={emojis.length} />
  </p>

  {#if canManage}
    <form class="ui-section upload" onsubmit={upload}>
      <fieldset disabled={busy}>
        <legend>Ajouter un emoji</legend>
        <label class="ui-form-label">
          Image (PNG, WebP ou GIF animé, {formatBytes(EMOJI_MAX_BYTES)} au plus)
          <input
            bind:this={input}
            class="ui-field"
            type="file"
            accept={EMOJI_TYPES}
            onchange={pick}
            data-testid="emoji-file"
          />
        </label>
        <label class="ui-form-label">
          Nom (2 à 32 lettres, chiffres ou « _ »)
          <input
            class="ui-field"
            type="text"
            bind:value={name}
            maxlength="32"
            pattern={"[A-Za-z0-9_]{2,32}"}
            data-testid="emoji-name"
          />
        </label>
        <div class="ui-actions">
          <button
            class="button-primary"
            type="submit"
            disabled={file === null || !validName}
            data-testid="emoji-upload"
          >
            <Icon name="upload" size={16} />
            {busy ? "Envoi…" : "Ajouter"}
          </button>
        </div>
      </fieldset>
    </form>
  {/if}

  {#if error}
    <p class="ui-alert danger" role="alert" data-testid="emoji-error">{error}</p>
  {/if}
  {#if notice}
    <p class="ui-alert success" role="status">{notice}</p>
  {/if}

  <GuildSuperReactions {guildId} {canManage} />

  <ul class="list" aria-label="Emojis du serveur">
    {#each emojis as emoji (emoji.id)}
      <li data-testid={`guild-emoji-${emoji.name}`}>
        <img src={emojiUrl(emoji.id, emoji.animated)} alt="" loading="lazy" />
        <span class="text">
          <code>:{emoji.name}:</code>
          <small>
            {emoji.animated ? "Animé · " : ""}ajouté par {displayName(findUser($app, emoji.creator_id), emoji.creator_id)}
          </small>
        </span>
        {#if canDelete(emoji)}
          <button
            type="button"
            class="icon-button"
            title="Supprimer"
            aria-label={`Supprimer l'emoji ${emoji.name}`}
            disabled={busy}
            onclick={() => void remove(emoji)}
          >
            <Icon name="trash" size={16} />
          </button>
        {/if}
      </li>
    {:else}
      <li class="ui-empty">Aucun emoji personnalisé pour l'instant.</li>
    {/each}
  </ul>
</div>

<style>
  .guild-emojis {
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
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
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
    width: 36px;
    height: 36px;
    object-fit: contain;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .text code {
    overflow: hidden;
    color: var(--text-strong);
    text-overflow: ellipsis;
  }
  .text small {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
</style>
