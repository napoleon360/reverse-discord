<script lang="ts">
  import type { Id } from "../lib/api";
  import { scheduledPanel } from "../lib/scheduledState";
  import Icon from "./Icon.svelte";
  import SchedulePicker from "./SchedulePicker.svelte";

  type Props = {
    place: { id: Id; label: string };
    count: number;
    picking: boolean;
    excerpt: string;
    onpick: (sendAt: number) => Promise<string | null>;
    onclose: () => void;
  };

  let { place, count, picking, excerpt, onpick, onclose }: Props = $props();
</script>

{#if count > 0}
  <button
    type="button"
    class="scheduled-chip"
    data-testid="scheduled-indicator"
    onclick={() => scheduledPanel.set({ placeId: place.id })}
  >
    <Icon name="clock" size={12} />
    {count === 1 ? "1 message programmé" : `${count} messages programmés`} ici · Gérer
  </button>
{/if}
{#if picking}
  <SchedulePicker place={place.label} {excerpt} {onpick} {onclose} />
{/if}

<style>
  .scheduled-chip {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    align-self: flex-start;
    padding: 2px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: var(--surface-raised);
    color: var(--text-muted);
    font: inherit;
    font-size: 0.75rem;
    cursor: pointer;
  }
  .scheduled-chip:hover {
    border-color: var(--accent);
    color: var(--text-strong);
  }
  @media (max-width: 767px) {
    .scheduled-chip {
      min-height: 32px;
    }
  }
</style>
