<script lang="ts">
  import { onMount } from "svelte";
  import { formatDate } from "../lib/format";
  import Icon from "./Icon.svelte";

  type Props = { until: number };

  let { until }: Props = $props();

  let now = $state(Date.now());

  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  const remaining = $derived(Math.max(0, until - Math.floor(now / 1000)));
  const countdown = $derived(
    `${remaining >= 3600 ? `${Math.floor(remaining / 3600)} h ` : ""}${String(Math.floor((remaining % 3600) / 60)).padStart(2, "0")}:${String(remaining % 60).padStart(2, "0")}`,
  );
</script>

<p class="timeout" role="status" data-testid="timeout-notice">
  <Icon name="clock" size={16} />
  <span>
    Exclusion temporaire : encore <strong data-testid="timeout-countdown">{countdown}</strong>, jusqu'au
    {formatDate(until)}. Vous ne pouvez ni écrire, ni réagir, ni publier, ni rejoindre un salon vocal.
  </span>
</p>

<style>
  .timeout {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 0 16px 8px;
    padding: 10px 12px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-lg);
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
    line-height: 1.4;
  }
  @media (max-width: 767px) {
    .timeout {
      margin-right: 8px;
      margin-left: 8px;
    }
  }
</style>
