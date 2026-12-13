<script lang="ts">
  import type { IconName } from "../../../lib/icons";
  import Icon from "../../Icon.svelte";

  type Props = {
    label: string;
    icon?: IconName;
    disabled?: boolean;
    testid: string;
    describedby?: string;
    onclick: () => void;
  };

  let { label, icon = "play", disabled = false, testid, describedby, onclick }: Props = $props();
</script>

<button type="button" class="button-primary start" {disabled} aria-describedby={describedby} data-testid={testid} {onclick}>
  <span class="glyph" aria-hidden="true"><Icon name={icon} size={16} /></span>
  {label}
</button>

<style>
  .start {
    position: relative;
    gap: 8px;
    min-height: 40px;
    padding: 8px 20px;
    font-weight: var(--rcord-font-weight-bold);
    box-shadow: var(--rcord-glow-brand);
    transition:
      transform var(--rcord-motion-fast) var(--rcord-ease),
      box-shadow var(--rcord-motion-fast) var(--rcord-ease),
      filter var(--rcord-motion-fast) var(--rcord-ease);
  }
  .start:hover:not(:disabled) {
    transform: translateY(-1px);
    filter: brightness(1.06);
  }
  .start:active:not(:disabled) {
    transform: translateY(0) scale(0.97);
    box-shadow: none;
  }
  .start:disabled {
    box-shadow: none;
  }
  .glyph {
    display: inline-flex;
    transition: transform var(--rcord-motion-fast) var(--rcord-ease);
  }
  .start:hover:not(:disabled) .glyph {
    transform: translateX(2px);
  }
  @media (max-width: 767px) {
    .start {
      flex: 1 1 auto;
      justify-content: center;
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .start,
    .glyph {
      transition: none;
    }
    .start:hover:not(:disabled),
    .start:active:not(:disabled),
    .start:hover:not(:disabled) .glyph {
      transform: none;
    }
  }
</style>
