<script lang="ts">
  import type { Message } from "../lib/api";
  import { app, removeMessage, reviseMessage } from "../lib/store";

  let editingId = $state<string | null>(null);
  let draft = $state("");
  let viewport = $state<HTMLDivElement | undefined>(undefined);

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );

  function authorName(authorId: string): string {
    const member = $app.members.find((entry) => entry.id === authorId);
    return member?.display_name ?? member?.username ?? `Utilisateur ${authorId}`;
  }

  function startEdit(message: Message): void {
    editingId = message.id;
    draft = message.content;
  }

  function cancelEdit(): void {
    editingId = null;
    draft = "";
  }

  async function saveEdit(event: SubmitEvent, messageId: string): Promise<void> {
    event.preventDefault();
    if (await reviseMessage(messageId, draft)) {
      cancelEdit();
    }
  }

  $effect(() => {
    const count = $app.messages.length;
    if (viewport && count > 0) {
      viewport.scrollTop = viewport.scrollHeight;
    }
  });
</script>

<div class="messages" bind:this={viewport}>
  {#if channel}
    <h2># {channel.name}</h2>
    {#each $app.messages as message (message.id)}
      <article class="message">
        <header>
          <strong>{authorName(message.author_id)}</strong>
          {#if message.edited}
            <span class="edited">(modifié)</span>
          {/if}
        </header>
        {#if editingId === message.id}
          <form onsubmit={(event) => void saveEdit(event, message.id)}>
            <input type="text" bind:value={draft} maxlength="4000" aria-label="Modifier le message" />
            <button type="submit" disabled={draft.trim() === ""}>Enregistrer</button>
            <button type="button" class="secondary" onclick={cancelEdit}>Annuler</button>
          </form>
        {:else}
          <p>{message.content}</p>
          {#if $app.user && message.author_id === $app.user.id}
            <div class="actions">
              <button type="button" class="link" onclick={() => startEdit(message)}>Modifier</button>
              <button type="button" class="link" onclick={() => void removeMessage(message.id)}>
                Supprimer
              </button>
            </div>
          {/if}
        {/if}
      </article>
    {:else}
      <p class="empty">Aucun message pour l'instant.</p>
    {/each}
  {:else}
    <p class="empty">Sélectionnez un salon textuel.</p>
  {/if}
</div>

<style>
  .messages {
    flex: 1;
    padding: 16px;
    overflow-y: auto;
  }
  h2 {
    margin: 0 0 12px;
    font-size: 16px;
  }
  .message {
    padding: 6px 0;
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .edited {
    color: #949ba4;
    font-size: 11px;
  }
  p {
    margin: 2px 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .empty {
    color: #949ba4;
  }
  .actions {
    display: flex;
    gap: 12px;
  }
  form {
    display: flex;
    gap: 6px;
    margin-top: 4px;
  }
  input {
    flex: 1;
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #383a40;
    color: inherit;
  }
  button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.secondary {
    background: #4e5058;
  }
  button.link {
    padding: 0;
    background: transparent;
    color: #949ba4;
    font-size: 12px;
  }
  button.link:hover {
    color: #fff;
    text-decoration: underline;
  }
</style>
