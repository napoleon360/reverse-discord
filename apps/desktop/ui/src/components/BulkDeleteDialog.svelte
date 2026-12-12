<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { bulkDeleteMessages } from "../lib/lateActions";
  import Icon from "./Icon.svelte";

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

<div class="ui-overlay top">
  <button
    type="button"
    class="ui-backdrop"
    tabindex="-1"
    aria-label="Annuler la suppression"
    onclick={cancel}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="bulk-delete-title"
    aria-describedby="bulk-delete-text"
    data-testid="bulk-delete-dialog"
    use:focusTrap={{ initial: () => cancelButton }}
  >
    <div class="content">
      <span class="ui-dialog-mark danger" aria-hidden="true"><Icon name="trash" size={20} /></span>
      <div class="ui-stack">
        <h2 class="ui-dialog-title" id="bulk-delete-title">Supprimer {count} messages ?</h2>
        <p class="text" id="bulk-delete-text">
          Les {count} messages sélectionnés dans #{channelName} et leurs fichiers joints seront supprimés
          pour tous les membres. Cette action est définitive.
        </p>
        {#if error}
          <p class="ui-alert danger" role="alert" data-testid="bulk-delete-error">{error}</p>
        {/if}
      </div>
    </div>
    <div class="ui-dialog-foot">
      <button
        type="button"
        class="button-quiet"
        data-testid="bulk-delete-cancel"
        disabled={busy}
        bind:this={cancelButton}
        onclick={cancel}
      >
        Annuler
      </button>
      <button
        type="button"
        class="button-danger"
        data-testid="bulk-delete-confirm"
        disabled={busy}
        onclick={() => void confirm()}
      >
        <Icon name="trash" size={16} />
        {busy ? "Suppression…" : `Supprimer ${count} messages`}
      </button>
    </div>
  </div>
</div>

<style>
  .top {
    z-index: calc(var(--z-modal) + 20);
  }
  .panel {
    width: min(460px, 100%);
  }
  .content {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 20px 20px 16px;
  }
  .ui-dialog-title {
    white-space: normal;
  }
  .text {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
</style>
