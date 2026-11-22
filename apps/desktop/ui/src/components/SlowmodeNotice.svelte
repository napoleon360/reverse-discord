<script lang="ts">
  import type { Id } from "../lib/api";
  import { formatCountdown, formatSlowmode, slowmodeLeft } from "../lib/channelSettings";
  import { slowmodeUntil } from "../lib/slowmode";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id; seconds: number; exempt: boolean };

  let { channelId, seconds, exempt }: Props = $props();

  const TICK_MS = 250;

  let now = $state(Date.now());

  const until = $derived($slowmodeUntil[channelId]);
  const left = $derived(exempt ? 0 : slowmodeLeft(until, now));
  const waiting = $derived(!exempt && until !== undefined && until > now);

  $effect(() => {
    if (!waiting) {
      return;
    }
    const timer = setInterval(() => (now = Date.now()), TICK_MS);
    return () => clearInterval(timer);
  });

  $effect(() => {
    void until;
    now = Date.now();
  });
</script>

<p class="slowmode" class:waiting={left > 0} role="status" data-testid="slowmode-notice">
  <Icon name="clock" size={14} />
  {#if left > 0}
    <span>
      Mode lent : prochain message dans
      <strong data-testid="slowmode-countdown">{formatCountdown(left)}</strong>
    </span>
  {:else if exempt}
    <span>Mode lent activé ({formatSlowmode(seconds)}) : vous n'y êtes pas soumis.</span>
  {:else}
    <span>Mode lent activé : un message toutes les {formatSlowmode(seconds)}.</span>
  {/if}
</p>

<style>
  .slowmode {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 16px 6px;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .slowmode.waiting {
    color: var(--text-accent);
  }
  strong {
    font-variant-numeric: tabular-nums;
  }
  @media (max-width: 767px) {
    .slowmode {
      margin-right: 8px;
      margin-left: 8px;
    }
  }
</style>
