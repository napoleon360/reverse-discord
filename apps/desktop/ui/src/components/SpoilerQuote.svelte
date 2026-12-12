<script lang="ts">
  import { display, spoilerHidden } from "../lib/displayPrefs";
  import Icon from "./Icon.svelte";

  type Props = { content: string; veiled: boolean; testid: string; revealed?: boolean };

  let { content, veiled, testid, revealed = $bindable(false) }: Props = $props();

  const hidden = $derived(spoilerHidden(veiled, revealed, $display.chat.spoilers));
</script>

{#if hidden}
  <button
    type="button"
    class="veil"
    data-testid={`${testid}-veil`}
    disabled={$display.chat.spoilers === "never"}
    onclick={() => (revealed = true)}
    onpointerenter={() => (revealed = $display.chat.spoilers === "hover")}
  >
    <Icon name="eye-off" size={14} />{$display.chat.spoilers === "never" ? "Spoiler masqué par vos réglages" : "Spoiler : afficher le message"}
  </button>
{:else if content !== ""}
  <blockquote data-testid={testid}>{content}</blockquote>
{/if}

<style>
  .veil {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    align-self: flex-start;
    min-height: 32px;
    padding: 4px 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: var(--bg-spoiler);
    color: var(--text-normal);
    font: inherit;
    font-size: 0.875rem;
    cursor: pointer;
  }
  .veil:disabled {
    cursor: not-allowed;
  }
  @media (max-width: 767px) {
    .veil {
      min-height: 44px;
    }
  }
</style>
