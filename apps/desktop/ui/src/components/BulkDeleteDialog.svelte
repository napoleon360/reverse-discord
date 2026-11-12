<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { bulkDeleteMessages } from "../lib/store";

  type Props = {
    channelId: Id;
    channelName: string;
    messageIds: Id[];
    ondone: (deleted: number) => void;
    oncancel: () => void;
  };

  let { channelId, channelName, messageIds, ondone, oncancel }: Props = $props();

  let busy = $state(false);
  let error = $state<string | null>(null);
  let cancelButton = $state<HTMLButtonElement | null>(null);

  const count = $derived(messageIds.length);

  function cancel(): void {
    if (!busy) {
      oncancel();
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      cancel();
    }
  }

  async function confirm(): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = null;
    const outcome = await bulkDeleteMessages(channelId, messageIds);
    busy = false;
    if (outcome.ok) {
      ondone(outcome.value);
    } else {
      error = outcome.error;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="overlay">
  <button
    type="button"
    class="backdrop"
    tabindex="-1"
    aria-label="Annuler la suppression"
    onclick={cancel}
  ></button>
  <div
    class="panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="bulk-delete-title"
    aria-describedby="bulk-delete-text"
    data-testid="bulk-delete-dialog"
    use:focusTrap={{ initial: () => cancelButton }}
  >
    <h2 id="bulk-delete-title">Supprimer {count} messages ?</h2>
    <p class="text" id="bulk-delete-text">
      Les {count} messages sélectionnés dans #{channelName} et leurs fichiers joints seront supprimés
      pour tous les membres. Cette action est définitive.
    </p>
    {#if error}
      <p class="error" role="alert" data-testid="bulk-delete-error">{error}</p>
    {/if}
    <div class="actions">
      <button
        type="button"
        class="danger"
        data-testid="bulk-delete-confirm"
        disabled={busy}
        onclick={() => void confirm()}
      >
        {busy ? "Suppression…" : `Supprimer ${count} messages`}
      </button>
      <button
        type="button"
        class="secondary"
        data-testid="bulk-delete-cancel"
        disabled={busy}
        bind:this={cancelButton}
        onclick={cancel}
      >
        Annuler
      </button>
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: var(--overlay);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(440px, calc(100vw - 32px));
    padding: 18px;
    border-radius: 10px;
    background: var(--bg-primary);
    box-shadow: 0 16px 48px var(--shadow-high);
  }
  h2 {
    margin: 0;
    font-size: 1.0625rem;
  }
  .text {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    overflow-wrap: anywhere;
  }
  .error {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .actions button {
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .actions button.danger {
    background: var(--danger);
  }
  .actions button.secondary {
    background: var(--button-secondary-bg);
  }
  .actions button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
