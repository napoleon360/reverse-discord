<script lang="ts">
  import type { BioSegment } from "../lib/profileView";

  type Props = { segments: readonly BioSegment[] };

  let { segments }: Props = $props();
</script>

{#each segments as segment, index (index)}
  {#if segment.kind === "break"}
    <br />
  {:else if segment.kind === "bold"}
    <strong>{segment.text}</strong>
  {:else if segment.kind === "italic"}
    <em>{segment.text}</em>
  {:else if segment.kind === "underline"}
    <u>{segment.text}</u>
  {:else if segment.kind === "strike"}
    <s>{segment.text}</s>
  {:else if segment.kind === "code"}
    <code>{segment.text}</code>
  {:else if segment.kind === "link"}
    <a href={segment.href} target="_blank" rel="noopener noreferrer">{segment.text}</a>
  {:else}
    {segment.text}
  {/if}
{/each}

<style>
  code {
    padding: 0 4px;
    border-radius: 4px;
    background-color: var(--bg-secondary, rgb(0 0 0 / 30%));
    font-size: 0.875em;
  }
  a {
    color: var(--text-link, var(--text-accent));
  }
</style>
