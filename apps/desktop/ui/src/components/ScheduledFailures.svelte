<script lang="ts">
  import type { Id } from "../lib/api";
  import { whenLabel } from "../lib/reminderTimes";
  import { dropScheduled, scheduledExcerpt, scheduledPlace } from "../lib/scheduled";
  import { failureLabel } from "../lib/scheduleTimes";
  import type { ScheduledMessage } from "../lib/scheduledState";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { failures: ScheduledMessage[]; onopen: () => void };

  let { failures, onopen }: Props = $props();

  let busy = $state<Id | null>(null);
  let errors = $state<Record<Id, string>>({});

  async function dismiss(entry: ScheduledMessage): Promise<void> {
    busy = entry.id;
    const refused = await dropScheduled(entry);
    busy = null;
    const { [entry.id]: _dropped, ...rest } = errors;
    errors = refused === null ? rest : { ...rest, [entry.id]: refused };
  }
</script>

<section class="failures" aria-labelledby="scheduled-failures-title" data-testid="inbox-scheduled-failures">
  <h3 class="section" id="scheduled-failures-title">
    <Icon name="alert" size={14} />Envois programmés en échec
  </h3>
  <ul>
    {#each failures as entry (entry.id)}
      <li class="item" data-testid="inbox-scheduled-failure">
        <div class="row">
          <span class="place">{scheduledPlace($app, entry)}</span>
          <span class="when">prévu {whenLabel(entry.send_at, Date.now())}</span>
        </div>
        <p class="what">{scheduledExcerpt($app, entry, 100)}</p>
        <p class="reason">{failureLabel(entry.failure)}</p>
        {#if errors[entry.id] !== undefined}
          <p class="ui-alert danger" role="alert">{errors[entry.id]}</p>
        {/if}
        <div class="actions">
          <button type="button" class="button-quiet small" data-testid="inbox-scheduled-open" onclick={onopen}>
            Voir les messages programmés
          </button>
          <button
            type="button"
            class="button-quiet small"
            disabled={busy === entry.id}
            data-testid="inbox-scheduled-dismiss"
            onclick={() => void dismiss(entry)}
          >
            Retirer
          </button>
        </div>
      </li>
    {/each}
  </ul>
</section>

<style>
  .failures {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 10px;
  }
  .section {
    display: flex;
    gap: 6px;
    align-items: center;
    margin: 4px 4px 0;
    color: var(--text-danger);
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: baseline;
  }
  .place {
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .when {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .what,
  .reason {
    margin: 0;
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  .what {
    color: var(--text-normal);
  }
  .reason {
    color: var(--text-danger);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  @media (max-width: 767px) {
    .actions button {
      min-height: 44px;
    }
  }
</style>
