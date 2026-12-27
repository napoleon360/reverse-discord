<script lang="ts">
  import { fly } from "svelte/transition";
  import { toasts } from "../lib/panels";
  import type { Toast, ToastAction } from "../lib/panels";
  import { liveTransfers } from "../lib/store";
  import { dismissToast } from "../lib/toasts";
  import Icon from "./StartIcon.svelte";

  function act(toast: Toast, action: ToastAction): void {
    dismissToast(toast.id);
    action.run();
  }
</script>

<section class="toasts" class:lifted={$liveTransfers > 0} aria-label="Notifications" aria-live="polite">
  {#each $toasts as toast (toast.id)}
    <article
      class="toast ui-glass"
      class:event={toast.tone === "event"}
      data-testid={toast.tone === "event" ? "event-reminder-toast" : "info-toast"}
      transition:fly={{ y: 16, duration: 160 }}
    >
      <span class="mark" aria-hidden="true">
        <Icon name={toast.tone === "event" ? "bell" : toast.tone === "warning" ? "alert" : "check"} size={16} />
      </span>
      <div class="text">
        <strong>{toast.title}</strong>
        {#if toast.plugin !== undefined}
          <span class="source" data-testid="toast-plugin">
            <bdi class="plugin-text" data-testid="toast-plugin-name">{toast.plugin.name}</bdi>
            <code class="plugin-id">{toast.plugin.id}</code>
          </span>
        {/if}
        <p>{toast.body}</p>
        {#if toast.action !== null}
          {@const action = toast.action}
          {@const other = toast.other}
          <div class="ui-actions">
            <button type="button" class="button-primary ui-compact" data-testid={action.testid} onclick={() => act(toast, action)}>
              {action.label}
            </button>
            {#if other !== undefined}
              <button type="button" class="button-secondary ui-compact" data-testid={other.testid} onclick={() => act(toast, other)}>
                {other.label}
              </button>
            {/if}
          </div>
        {/if}
      </div>
      <button
        type="button"
        class="icon-button close"
        aria-label="Fermer la notification"
        onclick={() => dismissToast(toast.id)}
      >
        <Icon name="close" size={14} />
      </button>
    </article>
  {/each}
</section>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 88px;
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(340px, calc(100vw - 32px));
    pointer-events: none;
  }
  .toast {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
    pointer-events: auto;
  }
  .toast.event {
    border-color: var(--brand);
  }
  .mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    border-radius: var(--radius-md);
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    min-width: 0;
  }
  strong {
    color: var(--text-strong);
    font-size: 0.875rem;
  }
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  .source {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    font-size: 0.8125rem;
  }
  .plugin-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .plugin-id {
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .close {
    flex: none;
    width: 1.5rem;
    height: 1.5rem;
  }
  @media (max-width: 767px) {
    .toasts {
      right: 8px;
      bottom: 72px;
      left: 8px;
      width: auto;
    }
    .toasts.lifted {
      bottom: 140px;
    }
  }
</style>
