<script lang="ts">
  import { ICONS } from "../lib/icons";
  import type { IconName } from "../lib/icons";

  type Props = { name: IconName; size?: number; filled?: boolean };

  let { name, size = 20, filled = false }: Props = $props();

  const extent = $derived(`${size / 16}rem`);
</script>

<svg
  class="icon"
  viewBox="0 0 24 24"
  width={extent}
  height={extent}
  fill={filled ? "currentColor" : "none"}
  stroke="currentColor"
  stroke-width="1.75"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {#each ICONS[name] as outline, index (index)}
    <path d={outline} />
  {/each}
</svg>

<style>
  .icon {
    display: block;
    flex: none;
    stroke-width: var(--rcord-icon-stroke, 1.75);
    pointer-events: none;
  }
</style>
