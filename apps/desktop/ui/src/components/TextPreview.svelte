<script lang="ts">
  import { onMount, tick } from "svelte";
  import { previewExcerpt } from "../lib/chatV2";
  import CodeBlock from "./CodeBlock.svelte";

  type Props = { url: string; filename: string; language: string | null; onrefresh?: () => Promise<boolean> };

  let { url, filename, language, onrefresh }: Props = $props();

  let text = $state<string | null>(null);
  let failed = $state(false);
  let expanded = $state(false);

  const excerpt = $derived(text === null ? null : previewExcerpt(text));

  async function read(from: string): Promise<string | null> {
    try {
      const response = await fetch(from, { credentials: "omit" });
      return response.ok ? await response.text() : null;
    } catch {
      return null;
    }
  }

  async function load(): Promise<void> {
    const first = url;
    let body = await read(first);
    if (body === null && onrefresh !== undefined && (await onrefresh())) {
      await tick();
      body = url === first ? null : await read(url);
    }
    text = body;
    failed = body === null;
  }

  onMount(() => {
    void load();
  });
</script>

{#if failed}
  <p class="preview-note">Aperçu indisponible pour {filename}.</p>
{:else if text === null || excerpt === null}
  <p class="preview-note">Chargement de l'aperçu…</p>
{:else}
  <div class="text-preview" data-testid="text-preview" data-expanded={expanded}>
    <CodeBlock {language} text={expanded ? text : excerpt.shown} />
    {#if excerpt.hidden > 0}
      <button
        type="button"
        class="toggle"
        aria-expanded={expanded}
        data-testid="text-preview-toggle"
        onclick={() => (expanded = !expanded)}
      >
        {expanded ? "Replier" : `Déplier (${excerpt.hidden} ligne${excerpt.hidden > 1 ? "s" : ""} de plus)`}
      </button>
    {/if}
  </div>
{/if}

<style>
  .text-preview {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: min(560px, 100%);
    min-width: 0;
  }
  .text-preview :global(pre) {
    max-height: 480px;
  }
  .toggle {
    align-self: flex-start;
    padding: 2px 8px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-accent);
    font: inherit;
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }
  .toggle:hover {
    text-decoration: underline;
  }
  .preview-note {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
</style>
