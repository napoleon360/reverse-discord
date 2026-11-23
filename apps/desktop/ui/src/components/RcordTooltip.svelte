<script lang="ts">
  import type { Snippet } from "svelte";
  import { tooltip } from "../lib/tooltip";

  type Props = { text: string; children: Snippet };

  let { text, children }: Props = $props();
</script>

<span class="rcord-tooltip-anchor" use:tooltip={text}>
  {@render children()}
</span>

<style>
  .rcord-tooltip-anchor {
    display: inline-flex;
    min-width: 0;
  }
</style>
