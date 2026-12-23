<script lang="ts">
  import type { Id } from "../lib/api";
  import { sameConversation } from "../lib/outbox";
  import type { OutboxItem } from "../lib/outbox";
  import { app, cancelOutboxItem, retryOutboxItem } from "../lib/store";
  import Icon from "./StartIcon.svelte";

  type Props = { kind: "channel" | "dm"; conversationId: Id };

  let { kind, conversationId }: Props = $props();

  const items = $derived($app.outbox.filter((item) => sameConversation(item, kind, conversationId)));

  function stateLabel(item: OutboxItem): string {
    if (item.status === "sending") {
      return "Envoi…";
    }
    if (item.status === "failed") {
      return `Envoi refusé : ${item.error ?? "erreur du serveur"}`;
    }
    return "En attente de réseau…";
  }

  function attachmentsLabel(item: OutboxItem): string {
    const count = item.attachmentIds.length;
    return count === 0 ? "" : `${count} pièce${count > 1 ? "s" : ""} jointe${count > 1 ? "s" : ""}`;
  }
</script>

{#if items.length > 0}
  <ul class="pending" aria-label="Messages en attente d'envoi" data-testid="outbox">
    {#each items as item (item.key)}
      <li
        class="item"
        class:failed={item.status === "failed"}
        data-testid="outbox-item"
        data-outbox-key={item.key}
        data-status={item.status}
      >
        <p class="text">{item.text}</p>
        {#if item.attachmentIds.length > 0}
          <p class="detail">{attachmentsLabel(item)}</p>
        {/if}
        <div class="footer">
          <p class="state">
            <Icon name={item.status === "failed" ? "alert" : "clock"} size={14} />
            <span data-testid="outbox-state">{stateLabel(item)}</span>
          </p>
          <div class="actions">
            <button
              type="button"
              class="button-primary"
              data-testid="outbox-retry"
              disabled={item.status === "sending"}
              onclick={() => retryOutboxItem(item.key)}
            >
              Réessayer
            </button>
            <button
              type="button"
              class="button-quiet"
              data-testid="outbox-cancel"
              disabled={item.status === "sending"}
              onclick={() => cancelOutboxItem(item.key)}
            >
              Annuler
            </button>
          </div>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .pending {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 8px 20px 0;
    padding: 0;
    list-style: none;
  }
  .item {
    padding: 10px 12px;
    border: 1px dashed var(--border-neutral);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
  }
  .item.failed {
    border-color: var(--danger-line);
    background-color: var(--bg-danger-soft);
  }
  .text {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.9375rem;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .detail {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 6px;
  }
  .state {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .failed .state {
    color: var(--text-strong);
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .actions button {
    min-height: 1.875rem;
    padding: 0.25rem 0.75rem;
    font-size: 0.75rem;
  }
  @media (max-width: 767px) {
    .pending {
      margin: 8px 12px 0;
    }
    .actions button {
      min-height: 44px;
    }
  }
</style>
