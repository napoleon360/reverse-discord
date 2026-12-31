<script lang="ts">
  import { shownKeys } from "../lib/modKeys";
  import { inboxPanel, toggleInbox } from "../lib/panels";
  import { badgeLabel } from "../lib/signature";
  import { scheduledMessages } from "../lib/scheduledState";
  import { app, inboxBadge } from "../lib/store";
  import Icon from "./StartIcon.svelte";

  const count = $derived(inboxBadge($app) + $scheduledMessages.filter((entry) => entry.status === "failed").length);
</script>

<button
  type="button"
  class="icon-button header-button inbox-button"
  title={`Boîte de réception (${shownKeys("Ctrl + I")})`}
  aria-label={count > 0 ? `Boîte de réception, ${count} éléments` : "Boîte de réception"}
  aria-pressed={$inboxPanel !== null}
  aria-keyshortcuts="Control+I"
  data-testid="inbox-button"
  onclick={() => toggleInbox()}
>
  <Icon name="inbox" size={18} />
  {#if count > 0}
    <span class="count" data-testid="inbox-count">{badgeLabel(count)}</span>
  {/if}
</button>

<style>
  .inbox-button {
    position: relative;
    flex: none;
  }
  @media (max-width: 767px) {
    .inbox-button {
      width: 44px;
      height: 44px;
    }
  }
  .inbox-button[aria-pressed="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .count {
    position: absolute;
    top: 1px;
    right: 0;
    min-width: 1rem;
    padding: 0 4px;
    border-radius: var(--radius-pill);
    background-color: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.625rem;
    font-weight: 700;
    line-height: 1rem;
    text-align: center;
    pointer-events: none;
  }
</style>
