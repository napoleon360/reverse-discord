<script lang="ts">
  import { onDestroy, tick } from "svelte";

  type Props = {
    label: string;
    confirmLabel: string;
    testid: string;
    disabled?: boolean;
    danger?: boolean;
    onconfirm: () => void;
  };

  const ARMED_MS = 5_000;

  let { label, confirmLabel, testid, disabled = false, danger = true, onconfirm }: Props = $props();

  let armed = $state(false);
  let confirmButton = $state<HTMLButtonElement | null>(null);
  let first = $state<HTMLButtonElement | null>(null);
  let timer: ReturnType<typeof setTimeout> | null = null;

  function disarm(restore: boolean): void {
    armed = false;
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    if (restore) {
      void tick().then(() => first?.focus());
    }
  }

  async function arm(): Promise<void> {
    armed = true;
    timer = setTimeout(() => disarm(false), ARMED_MS);
    await tick();
    confirmButton?.focus();
  }

  function confirm(): void {
    disarm(false);
    onconfirm();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      disarm(true);
    }
  }

  $effect(() => {
    if (disabled && armed) {
      disarm(false);
    }
  });

  onDestroy(() => {
    if (timer !== null) {
      clearTimeout(timer);
    }
  });
</script>

{#if armed}
  <span class="armed" role="group" aria-label={confirmLabel}>
    <button
      type="button"
      class={danger ? "button-danger ui-compact" : "button-primary ui-compact"}
      bind:this={confirmButton}
      data-testid={`${testid}-confirm`}
      onclick={confirm}
      onkeydown={onKey}
    >
      {confirmLabel}
    </button>
    <button type="button" class="button-quiet ui-compact" data-testid={`${testid}-cancel`} onclick={() => disarm(true)} onkeydown={onKey}>
      Annuler
    </button>
  </span>
{:else}
  <button type="button" class="button-quiet ui-compact" {disabled} bind:this={first} data-testid={testid} onclick={() => void arm()}>
    {label}
  </button>
{/if}

<style>
  .armed {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
