<script lang="ts">
  import { providerInfo } from "../lib/connections";
  import type { ConnectionProvider } from "../lib/connections";

  type Props = { provider: ConnectionProvider; size?: number };

  let { provider, size = 20 }: Props = $props();

  const info = $derived(providerInfo(provider));
  const tile = $derived(`${Math.round(size * 1.8)}px`);
</script>

<span
  class="mark"
  class:adaptive={info.color === null}
  style:background-color={info.color ?? undefined}
  style:width={tile}
  style:height={tile}
  aria-hidden="true"
  data-mark={provider}
>
  <svg
    viewBox="0 0 24 24"
    width={size}
    height={size}
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
  >
    {#each info.paths as path (path)}
      <path d={path} />
    {/each}
  </svg>
</span>

<style>
  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    border-radius: var(--rcord-radius-md, 8px);
    color: #fff;
  }
  .mark.adaptive {
    background-color: var(--rcord-text-strong);
    color: var(--rcord-bg-primary);
  }
</style>
