<script lang="ts">
  import type { IconName } from "../lib/icons";
  import { SLASH, START_ICONS } from "../lib/startIcons";
  import type { StartIconName } from "../lib/startIcons";

  type Drawing = { name: StartIconName; drawing?: undefined } | { name: IconName; drawing: readonly string[] };
  type Props = Drawing & { size?: number; filled?: boolean; duo?: boolean };

  let { name, drawing, size = 20, filled = false, duo = false }: Props = $props();

  const uid = $props.id();
  const gap = `${uid}-cut`;
  const extent = $derived(`${size / 16}rem`);
  const outlines = $derived<readonly string[]>(drawing ?? START_ICONS[name as StartIconName]);
  const cut = $derived(outlines[outlines.length - 1] === SLASH);
  const body = $derived(cut ? outlines.slice(0, -1) : outlines);
</script>

<svg
  class="icon"
  class:duo={duo && !filled}
  viewBox="0 0 24 24"
  width={extent}
  height={extent}
  fill={filled ? "currentColor" : "none"}
  stroke="currentColor"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
  data-icon={name}
>
  {#if cut}
    <defs>
      <mask id={gap} maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">
        <rect class="keep" width="24" height="24" />
        <path class="gap" d={SLASH} />
      </mask>
    </defs>
    <g mask={`url(#${gap})`}>
      {#each body as outline, index (index)}
        <path class:closed={outline.trimEnd().endsWith("z")} d={outline} />
      {/each}
    </g>
    <path d={SLASH} />
  {:else}
    {#each body as outline, index (index)}
      <path class:closed={outline.trimEnd().endsWith("z")} d={outline} />
    {/each}
  {/if}
</svg>

<style>
  .icon {
    display: block;
    flex: none;
    stroke-width: var(--rcord-icon-stroke);
    pointer-events: none;
  }
  .duo .closed {
    fill: currentColor;
    fill-opacity: 0.28;
  }
  .keep {
    fill: white;
    stroke: none;
  }
  .gap {
    fill: none;
    stroke: black;
    stroke-width: calc(var(--rcord-icon-stroke) * 2.7);
  }
</style>
