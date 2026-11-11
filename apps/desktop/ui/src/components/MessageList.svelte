<script lang="ts">
  import { app, loadOlderMessages } from "../lib/store";
  import GuildMessage from "./GuildMessage.svelte";

  let viewport = $state<HTMLDivElement | undefined>(undefined);
  let loadingOlder = $state(false);
  let lastMessageId: string | null = null;
  let lastHighlight: string | null = null;

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );

  async function loadOlder(): Promise<void> {
    if (loadingOlder || viewport === undefined) {
      return;
    }
    loadingOlder = true;
    const previousHeight = viewport.scrollHeight;
    await loadOlderMessages();
    loadingOlder = false;
    requestAnimationFrame(() => {
      if (viewport) {
        viewport.scrollTop += viewport.scrollHeight - previousHeight;
      }
    });
  }

  $effect(() => {
    const newest = $app.messages[$app.messages.length - 1]?.id ?? null;
    const highlight = $app.highlightedMessageId;
    if (viewport === undefined) {
      return;
    }
    if (highlight !== null && highlight !== lastHighlight) {
      lastHighlight = highlight;
      lastMessageId = newest;
      document.getElementById(`message-${highlight}`)?.scrollIntoView({ block: "center" });
      return;
    }
    if (highlight === null) {
      lastHighlight = null;
    }
    if (newest !== lastMessageId) {
      lastMessageId = newest;
      viewport.scrollTop = viewport.scrollHeight;
    }
  });
</script>

<div class="messages" bind:this={viewport}>
  {#if channel}
    {#if $app.messages.length > 0 && !$app.historyComplete}
      <button type="button" class="older" disabled={loadingOlder} onclick={() => void loadOlder()}>
        {loadingOlder ? "Chargement…" : "Charger les messages précédents"}
      </button>
    {:else if $app.messages.length > 0}
      <p class="start">Début du salon #{channel.name}</p>
    {/if}
    {#each $app.messages as message (message.id)}
      <GuildMessage {message} highlighted={message.id === $app.highlightedMessageId} />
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
    min-height: 0;
    padding: 16px 0;
    overflow-y: auto;
  }
  .empty,
  .start {
    margin: 0;
    padding: 8px 16px;
    color: #949ba4;
  }
  .start {
    font-size: 12px;
    text-align: center;
  }
  .older {
    display: block;
    margin: 0 auto 8px;
    padding: 6px 12px;
    border: 0;
    border-radius: 6px;
    background: #4e5058;
    color: #fff;
    cursor: pointer;
  }
  .older:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
