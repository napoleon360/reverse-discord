<script lang="ts">
  import { GAME_ICONS } from "../lib/gameIcons";
  import type { GameIconName } from "../lib/gameIcons";

  type Props = { name: GameIconName; size?: number };

  let { name, size = 20 }: Props = $props();

  const extent = $derived(`${size / 16}rem`);
</script>

<svg
  class="icon"
  viewBox="0 0 24 24"
  width={extent}
  height={extent}
  fill="none"
  stroke="currentColor"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
  data-game-icon={name}
>
  {#each GAME_ICONS[name] as outline, index (index)}
    <path d={outline} />
  {/each}
</svg>

<style>
  .icon {
    display: block;
    flex: none;
    stroke-width: var(--rcord-icon-stroke);
    pointer-events: none;
  }
</style>
