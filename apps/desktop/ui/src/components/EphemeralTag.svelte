<script lang="ts">
  import { onDestroy } from "svelte";
  import { remainingLabel, remainingTitle } from "../lib/signature";
  import Icon from "./Icon.svelte";

  type Props = { expiresAt: number };

  let { expiresAt }: Props = $props();

  const TICK_MS = 10_000;

  let now = $state(Math.floor(Date.now() / 1000));
  const timer = setInterval(() => {
    now = Math.floor(Date.now() / 1000);
  }, TICK_MS);
  onDestroy(() => clearInterval(timer));
</script>

<span class="ephemeral" title={remainingTitle(expiresAt, now)} data-testid="ephemeral-badge">
  <Icon name="hourglass" size={12} />
  <span class="left">{remainingLabel(expiresAt, now)}</span>
</span>

<style>
  .ephemeral {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--text-warning);
    font-size: 0.6875rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
</style>
